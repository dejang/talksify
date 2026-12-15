use super::{AuthError, OAuthConfig, Protocol, RefreshError};
use chrono::Utc;
use openidconnect::core::{
    CoreClient, CoreIdTokenClaims, CoreProviderMetadata, CoreRequestTokenError, CoreTokenResponse,
    CoreTokenType,
};
use openidconnect::{
    AccessTokenHash, ClientId, Nonce, NonceVerifier, OAuth2TokenResponse, RequestTokenError,
    TokenResponse,
};
use serde::{Deserialize, Serialize};
use std::io;

#[derive(Serialize, Deserialize)]
pub(in super::super) struct Tokens {
    pub(in super::super) access_token: String,
    pub(in super::super) refresh_token: Option<String>,
    pub(in super::super) id_token: Option<String>,
    pub(in super::super) nonce: openidconnect::Nonce,
    pub(in super::super) expires_at: i64,
    pub(in super::super) scopes: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(in super::super) struct Registration {
    pub(in super::super) client_id: String,
    pub(in super::super) subject: String,
    pub(in super::super) email: Option<String>,
    pub(in super::super) tokens: Option<Tokens>,
}

pub(super) fn verify_identity<'a>(
    response: &'a CoreTokenResponse,
    client_id: &ClientId,
    metadata: CoreProviderMetadata,
    nonce: impl NonceVerifier,
) -> Result<&'a CoreIdTokenClaims, String> {
    let id = response.id_token().ok_or(AuthError::Identity)?;
    let client = CoreClient::from_provider_metadata(metadata, client_id.clone(), None);
    let verifier = client.id_token_verifier();
    let claims = id
        .claims(&verifier, nonce)
        .map_err(|_| AuthError::Identity)?;
    if claims.subject().trim().is_empty()
        || claims
            .authorized_party()
            .is_some_and(|party| party != client_id)
    {
        return Err(AuthError::Identity.into());
    }
    if let Some(expected) = claims.access_token_hash() {
        let actual = AccessTokenHash::from_token(
            response.access_token(),
            id.signing_alg().map_err(|_| AuthError::Identity)?,
            id.signing_key(&verifier).map_err(|_| AuthError::Identity)?,
        )
        .map_err(|_| AuthError::Identity)?;
        if &actual != expected {
            return Err(AuthError::Identity.into());
        }
    }
    Ok(claims)
}

pub(super) fn credentials(
    config: &OAuthConfig,
    response: &CoreTokenResponse,
    previous: Option<&Tokens>,
    nonce: Nonce,
) -> Result<Tokens, String> {
    if response.token_type() != &CoreTokenType::Bearer
        || response.access_token().secret().trim().is_empty()
    {
        return Err(AuthError::InvalidSession.into());
    }
    let expires_at = response
        .expires_in()
        .filter(|duration| !duration.is_zero())
        .and_then(|duration| i64::try_from(duration.as_secs()).ok())
        .and_then(|seconds| Utc::now().timestamp().checked_add(seconds))
        .ok_or(AuthError::InvalidSession)?;
    let id_token = match config.protocol {
        Protocol::OpenId { .. } => Some(
            response
                .id_token()
                .map(ToString::to_string)
                .or_else(|| previous.and_then(|tokens| tokens.id_token.clone()))
                .ok_or(AuthError::Identity)?,
        ),
        Protocol::OAuth { .. } => None,
    };
    let scopes = match response.scopes() {
        Some(granted) => granted
            .iter()
            .map(|scope| scope.as_str().to_owned())
            .collect(),
        None => match previous {
            Some(tokens) => tokens.scopes.clone(),
            None if matches!(config.protocol, Protocol::OAuth { .. }) => config
                .scopes
                .iter()
                .map(|&scope| scope.to_owned())
                .collect(),
            None => Vec::new(),
        },
    };
    Ok(Tokens {
        access_token: response.access_token().secret().clone(),
        refresh_token: match response.refresh_token() {
            Some(token) if token.secret().trim().is_empty() => {
                return Err(AuthError::InvalidSession.into());
            }
            Some(token) => Some(token.secret().clone()),
            None => previous.and_then(|tokens| tokens.refresh_token.clone()),
        },
        id_token,
        nonce,
        expires_at,
        scopes,
    })
}

pub(super) fn error_code(error: &CoreRequestTokenError<io::Error>) -> Option<&str> {
    #[derive(Deserialize)]
    struct ErrorCode<'a> {
        code: &'a str,
    }

    #[derive(Deserialize)]
    struct ErrorBody<'a> {
        #[serde(borrow)]
        error: Option<ErrorCode<'a>>,
        code: Option<&'a str>,
    }

    match error {
        RequestTokenError::ServerResponse(response) => Some(response.error().as_ref()),
        RequestTokenError::Parse(_, body) => {
            let body: ErrorBody<'_> = serde_json::from_slice(body).ok()?;
            body.error.map(|error| error.code).or(body.code)
        }
        _ => None,
    }
}

pub(super) fn refresh_error(error: CoreRequestTokenError<io::Error>) -> RefreshError {
    match error_code(&error) {
        Some(
            "invalid_grant"
            | "invalid_refresh_token"
            | "token_expired"
            | "refresh_token_expired"
            | "refresh_token_invalidated"
            | "refresh_token_reused",
        ) => RefreshError::Expired,
        Some("invalid_client") => RefreshError::Temporary(AuthError::Client.into()),
        _ => RefreshError::Temporary("Couldn’t refresh the session. Try again later.".into()),
    }
}
