use openidconnect::core::{CoreClient, CoreProviderMetadata};
use openidconnect::http::Request;
use openidconnect::reqwest::{self, StatusCode};
use openidconnect::{
    AccessToken, AsyncHttpClient, AuthUrl, ClientId, HttpRequest, HttpResponse, IssuerUrl, Nonce,
    RefreshToken, RevocationUrl, TokenResponse, TokenUrl,
};
use serde::Deserialize;
use std::{io, time::Duration};
use token::{Registration, Tokens, credentials, error_code, refresh_error, verify_identity};
use url::Url;

use super::{OAuthConfig, Protocol};

mod authorization;
pub(super) mod token;

pub(super) struct Provider<'a, Http = reqwest::Client> {
    config: &'a OAuthConfig,
    issuer: IssuerUrl,
    http: Http,
}

struct Endpoints {
    authorization: AuthUrl,
    token: TokenUrl,
    metadata: Option<CoreProviderMetadata>,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum AuthError {
    #[error("Couldn’t load sign-in settings. Try again later.")]
    Discovery,
    #[error("The service didn’t recognize this registration. Check your account settings.")]
    Client,
    #[error("Couldn’t verify the account. Try signing in again.")]
    Identity,
    #[error("The service returned an invalid session. Try signing in again.")]
    InvalidSession,
    #[error(
        "Signed out on this Mac. The service didn’t confirm revocation. Disconnect Talksify in your account settings."
    )]
    Revocation,
    #[error("Talksify couldn’t start the local sign-in listener.")]
    Listener,
}
impl From<AuthError> for String {
    fn from(error: AuthError) -> Self {
        error.to_string()
    }
}

#[derive(Debug)]
pub(super) enum RefreshError {
    Expired,
    Temporary(String),
}

fn secure_endpoint(url: &Url) -> bool {
    url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && (url.scheme() == "https"
            || url.scheme() == "http"
                && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")))
}

impl<'a, Http: for<'c> AsyncHttpClient<'c> + Clone + 'static> Provider<'a, Http> {
    pub(super) fn new(config: &'a OAuthConfig, http: Http) -> Result<Self, String> {
        let issuer = match &config.protocol {
            Protocol::OpenId { issuer } => issuer,
            Protocol::OAuth {
                authorization_url, ..
            } => authorization_url,
        };
        let issuer = IssuerUrl::new(issuer.clone()).map_err(|_| AuthError::Discovery)?;
        if !secure_endpoint(issuer.url())
            || !config.callback_path.starts_with('/')
            || config
                .callback_path
                .contains(['{', '}', ':', '*', '?', '#'])
        {
            return Err(AuthError::Discovery.into());
        }
        Ok(Self {
            config,
            issuer,
            http,
        })
    }

    fn client(&self, id: ClientId) -> CoreClient {
        let client = CoreClient::new(id, self.issuer.clone(), Default::default());
        match self.config.protocol {
            Protocol::OAuth { .. } => client.disable_openid_scope(),
            Protocol::OpenId { .. } => client,
        }
    }

    fn registered_client(&self, account: &Registration) -> Result<CoreClient, AuthError> {
        if self.config.registration.is_none() && account.client_id != self.config.client_id {
            return Err(AuthError::Client);
        }
        Ok(self.client(ClientId::new(account.client_id.clone())))
    }

    fn same_origin(&self, url: &Url) -> bool {
        let issuer = self.issuer.url();
        url.scheme() == issuer.scheme() && url.authority() == issuer.authority()
    }

    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = io::Result<HttpResponse>> + use<Http> {
        let issuer = self.issuer.url();
        let uri = request.uri();
        let wrong_origin = matches!(self.config.protocol, Protocol::OpenId { .. })
            && (uri.scheme_str() != Some(issuer.scheme())
                || uri.authority().map(|a| a.as_str()) != Some(issuer.authority()));
        let http = self.http.clone();
        async move {
            if wrong_origin {
                return Err(io::Error::other(AuthError::Discovery));
            }
            let response = http
                .call(request)
                .await
                .map_err(|_| io::Error::other(AuthError::Discovery))?;
            if response.status().is_server_error()
                || response.status().is_redirection()
                || response.status() == StatusCode::TOO_MANY_REQUESTS
            {
                return Err(io::Error::other(AuthError::Discovery));
            }
            Ok(response)
        }
    }

    async fn endpoints(&self) -> Result<Endpoints, String> {
        match &self.config.protocol {
            Protocol::OAuth {
                authorization_url,
                token_url,
                ..
            } => {
                let authorization =
                    AuthUrl::new(authorization_url.clone()).map_err(|_| AuthError::Discovery)?;
                let token = TokenUrl::new(token_url.clone()).map_err(|_| AuthError::Discovery)?;
                if !secure_endpoint(token.url()) {
                    return Err(AuthError::Discovery.into());
                }
                Ok(Endpoints {
                    authorization,
                    token,
                    metadata: None,
                })
            }
            Protocol::OpenId { .. } => {
                let metadata =
                    CoreProviderMetadata::discover_async(self.issuer.clone(), &|request| {
                        self.send(request)
                    })
                    .await
                    .map_err(|_| AuthError::Discovery)?;
                let authorization = metadata.authorization_endpoint();
                let token = metadata.token_endpoint().ok_or(AuthError::Discovery)?;
                if !self.same_origin(authorization.url()) || !self.same_origin(token.url()) {
                    return Err(AuthError::Discovery.into());
                }
                Ok(Endpoints {
                    authorization: authorization.clone(),
                    token: token.clone(),
                    metadata: Some(metadata),
                })
            }
        }
    }

    pub(super) async fn sign_in(
        &self,
        host_id: &str,
        existing: Option<&Registration>,
        open: impl Fn(&str) -> Result<(), String> + Send + Sync,
    ) -> Result<Registration, String> {
        let mut retry_id = None;
        let endpoints = self.endpoints().await?;
        let (response, client_id, nonce) = loop {
            let issued = if self.config.registration.is_some() {
                retry_id
                    .as_deref()
                    .or_else(|| existing.map(|account| account.client_id.as_str()))
            } else {
                Some(self.config.client_id)
            };
            let client = self
                .client(ClientId::new(
                    issued.unwrap_or(self.config.client_id).to_owned(),
                ))
                .set_auth_uri(endpoints.authorization.clone());
            let grant =
                authorization::request(self.config, &client, host_id, existing, &open).await?;
            let client = self
                .client(grant.client_id.clone())
                .set_token_uri(endpoints.token.clone())
                .set_redirect_uri(grant.redirect);
            let mut request = client
                .exchange_code(grant.code)
                .set_pkce_verifier(grant.verifier);
            if let Some(resource) = self.config.resource {
                request = request.add_extra_param("resource", resource);
            }
            match request.request_async(&|request| self.send(request)).await {
                Ok(response) => break (response, grant.client_id, grant.nonce),
                Err(error) => match error_code(&error) {
                    Some("invalid_grant")
                        if retry_id.is_none() && self.config.registration.is_some() =>
                    {
                        retry_id = Some(grant.client_id.as_str().to_owned());
                    }
                    Some("invalid_client") => return Err(AuthError::Client.into()),
                    _ => {
                        return Err(format!(
                            "Couldn’t complete {} sign-in. Please try again.",
                            self.config.name
                        ));
                    }
                },
            }
        };
        let (subject, email) = if let Some(metadata) = endpoints.metadata {
            let claims = verify_identity(&response, &client_id, metadata, &nonce)?;
            (
                claims.subject().as_str().to_owned(),
                claims.email().map(|email| email.as_str().to_owned()),
            )
        } else {
            (client_id.as_str().to_owned(), None)
        };
        Ok(Registration {
            client_id: client_id.as_str().to_owned(),
            subject,
            email,
            tokens: Some(credentials(self.config, &response, None, nonce)?),
        })
    }

    pub(super) async fn refresh(&self, account: &Registration) -> Result<Tokens, RefreshError> {
        let saved = account.tokens.as_ref().ok_or(RefreshError::Expired)?;
        let refresh = saved.refresh_token.as_ref().ok_or(RefreshError::Expired)?;
        let endpoints = self.endpoints().await.map_err(RefreshError::Temporary)?;
        let client = self
            .registered_client(account)
            .map_err(|error| RefreshError::Temporary(error.into()))?
            .set_token_uri(endpoints.token);
        let refresh = RefreshToken::new(refresh.clone());
        let mut request = client.exchange_refresh_token(&refresh);
        if let Some(resource) = self.config.resource {
            request = request.add_extra_param("resource", resource);
        }
        let response = request
            .request_async(&|request| self.send(request))
            .await
            .map_err(refresh_error)?;
        if let Some(metadata) = endpoints.metadata
            && response.id_token().is_some()
        {
            let check_nonce = |nonce: Option<&Nonce>| {
                if nonce.is_some_and(|value| value != &saved.nonce) {
                    return Err(AuthError::Identity.into());
                }
                Ok(())
            };
            let claims = verify_identity(&response, client.client_id(), metadata, check_nonce)
                .map_err(RefreshError::Temporary)?;
            if claims.subject().as_str() != account.subject {
                return Err(RefreshError::Temporary(AuthError::Identity.into()));
            }
        }
        credentials(self.config, &response, Some(saved), saved.nonce.clone())
            .map_err(RefreshError::Temporary)
    }

    pub(super) async fn revoke(&self, account: &Registration) -> Result<(), String> {
        let Some(tokens) = &account.tokens else {
            return Ok(());
        };
        let endpoint = match &self.config.protocol {
            Protocol::OpenId { .. } => self.revocation_endpoint().await?,
            Protocol::OAuth {
                revocation_url: Some(url),
                ..
            } => {
                let endpoint =
                    RevocationUrl::new(url.clone()).map_err(|_| AuthError::Revocation)?;
                if !secure_endpoint(endpoint.url()) {
                    return Err(AuthError::Revocation.into());
                }
                endpoint
            }
            Protocol::OAuth {
                revocation_url: None,
                ..
            } => return Ok(()),
        };
        let client = self
            .registered_client(account)?
            .set_revocation_url(endpoint);
        let token = match &tokens.refresh_token {
            Some(refresh) => RefreshToken::new(refresh.clone()).into(),
            None => AccessToken::new(tokens.access_token.clone()).into(),
        };
        client
            .revoke_token(token)
            .map_err(|_| AuthError::Revocation)?
            .request_async(&|request| self.with_backoff(request))
            .await
            .map_err(|_| AuthError::Revocation.into())
    }

    async fn revocation_endpoint(&self) -> Result<RevocationUrl, AuthError> {
        #[derive(Deserialize)]
        struct RevocationMetadata {
            issuer: IssuerUrl,
            revocation_endpoint: RevocationUrl,
        }

        let url = self
            .issuer
            .join(".well-known/openid-configuration")
            .map_err(|_| AuthError::Revocation)?;
        let request = Request::get(url.as_str())
            .body(Vec::new())
            .map_err(|_| AuthError::Revocation)?;
        let response = self
            .with_backoff(request)
            .await
            .map_err(|_| AuthError::Revocation)?;
        let config: RevocationMetadata =
            serde_json::from_slice(response.body()).map_err(|_| AuthError::Revocation)?;
        if config.issuer != self.issuer || !self.same_origin(config.revocation_endpoint.url()) {
            return Err(AuthError::Revocation);
        }
        Ok(config.revocation_endpoint)
    }

    fn with_backoff(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = io::Result<HttpResponse>> + use<Http> {
        let http = self.http.clone();
        async move {
            for delay in [0, 250, 1000] {
                if delay != 0 {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                let attempt = http.call(request.clone());
                let Ok(Ok(response)) = tokio::time::timeout(Duration::from_secs(5), attempt).await
                else {
                    continue;
                };
                if response.status().is_server_error() {
                    continue;
                }
                if response.status() == StatusCode::OK {
                    return Ok(response);
                }
                break;
            }
            Err(io::Error::other(AuthError::Revocation))
        }
    }
}

#[cfg(test)]
mod tests;
