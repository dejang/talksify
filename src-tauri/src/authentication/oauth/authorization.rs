use std::borrow::Cow;
use std::net::Ipv4Addr;

use axum::Router;
use axum::extract::{Query, Request};
use axum::http::{Method, StatusCode, header};
use axum::routing::get;
use openidconnect::core::{CoreAuthPrompt, CoreAuthenticationFlow, CoreClient};
use openidconnect::{
    AuthorizationCode, ClientId, CsrfToken, EndpointSet, Nonce, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, Scope,
};
use serde::Deserialize;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::{AuthError, OAuthConfig, Registration};

pub(super) struct Grant {
    pub(super) client_id: ClientId,
    pub(super) code: AuthorizationCode,
    pub(super) verifier: PkceCodeVerifier,
    pub(super) nonce: Nonce,
    pub(super) redirect: RedirectUrl,
}

#[derive(Deserialize)]
struct Callback {
    state: CsrfToken,
    error: Option<String>,
    code: Option<AuthorizationCode>,
    client_id: Option<String>,
}

pub(super) async fn request(
    config: &OAuthConfig,
    client: &CoreClient<EndpointSet>,
    host_id: &str,
    existing: Option<&Registration>,
    open: impl FnOnce(&str) -> Result<(), String> + Send,
) -> Result<Grant, String> {
    let client_id = client.client_id().as_str();
    let issued =
        (config.registration.is_none() || client_id != config.client_id).then_some(client_id);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| AuthError::Listener)?;
    let address = listener.local_addr().map_err(|_| AuthError::Listener)?;
    let redirect = RedirectUrl::new(format!("http://{address}{}", config.callback_path))
        .map_err(|_| AuthError::Listener)?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let mut request = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .set_redirect_uri(Cow::Borrowed(&redirect))
        .set_pkce_challenge(challenge)
        .add_scopes(
            config
                .scopes
                .iter()
                .map(|&scope| Scope::new(scope.to_owned())),
        );
    if let Some(resource) = config.resource {
        request = request.add_extra_param("resource", resource);
    }
    if let Some(params) = &config.registration {
        request = request.add_extra_param(params.host_id_key, host_id);
        if issued.is_none() {
            let (key, value) = params.name_hint;
            request = request.add_extra_param(key, value);
        }
    }
    if let Some(email) = existing.and_then(|account| account.email.as_deref()) {
        request = request.add_extra_param("login_hint", email);
    }
    if let Some(tokens) = existing.and_then(|account| account.tokens.as_ref()) {
        if let Some(id_token) = &tokens.id_token {
            request = request.add_extra_param("id_token_hint", id_token.as_str());
        }
        if !config.enabled(tokens) {
            request = request.add_prompt(CoreAuthPrompt::Consent);
        }
    }
    let (url, state, nonce) = request.url();
    open(url.as_str())?;
    let callback =
        Callback::receive(config.callback_path, listener, address.to_string(), state).await?;
    let (client_id, code) = callback.validate(config, issued)?;
    Ok(Grant {
        client_id,
        code,
        verifier,
        nonce,
        redirect,
    })
}

impl Callback {
    fn validate(
        self,
        config: &OAuthConfig,
        issued: Option<&str>,
    ) -> Result<(ClientId, AuthorizationCode), String> {
        if let Some(error) = self.error {
            return Err(match error.as_str() {
                "access_denied" => "Sign-in was declined.",
                _ => "The service couldn’t authorize Talksify. Try signing in again.",
            }
            .into());
        }
        if let (Some(expected), Some(returned)) = (issued, self.client_id.as_deref())
            && expected != returned
        {
            return Err(
                "The service returned a different registration. Try signing in again.".into(),
            );
        }
        let client_id = self
            .client_id
            .or_else(|| issued.map(str::to_owned))
            .filter(|id| {
                !id.is_empty()
                    && (config.registration.is_none() || id != config.client_id)
                    && id.bytes().all(|b| b.is_ascii_graphic())
            })
            .ok_or("The service didn’t complete registration. Try signing in again.")?;
        let code = self
            .code
            .filter(|code| !code.secret().trim().is_empty())
            .ok_or("The service didn’t return a sign-in code. Try signing in again.")?;
        Ok((ClientId::new(client_id), code))
    }

    async fn receive(
        path: &str,
        listener: TcpListener,
        host: String,
        state: CsrfToken,
    ) -> Result<Self, String> {
        let (sender, mut receiver) = mpsc::channel(1);
        let handler = get(move |request: Request| async move {
            let accepted = request.method() == Method::GET
                && request
                    .headers()
                    .get(header::HOST)
                    .is_some_and(|h| h == host.as_str())
                && Query::<Callback>::try_from_uri(request.uri()).is_ok_and(|Query(callback)| {
                    callback.state == state && sender.try_send(callback).is_ok()
                });
            let (status, message) = if accepted {
                (
                    StatusCode::OK,
                    "Return to Talksify. You can close this tab.",
                )
            } else {
                (StatusCode::BAD_REQUEST, "Invalid sign-in callback.")
            };
            let headers = [
                (header::CACHE_CONTROL, "no-store"),
                (header::REFERRER_POLICY, "no-referrer"),
                (header::CONNECTION, "close"),
            ];
            (status, headers, message)
        });
        let router = Router::new().route(path, handler);
        tokio::select! {
            callback = receiver.recv() => callback.ok_or_else(|| AuthError::Listener.into()),
            _ = axum::serve(listener, router) => Err(AuthError::Listener.into()),
        }
    }
}
