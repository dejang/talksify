#[cfg(all(test, target_os = "macos"))]
mod flow_tests;
mod keychain;
mod oauth;
mod session;
mod sign_in;
mod subscription;

use std::{path::PathBuf, time::Duration};

use openidconnect::reqwest;
use rig::wire::Secret;
use serde::Serialize;

pub use sign_in::SignIn;
pub use subscription::Subscription;

#[derive(Clone, Debug)]
pub enum Protocol {
    OAuth {
        authorization_url: String,
        token_url: String,
        revocation_url: Option<String>,
    },
    OpenId {
        issuer: String,
    },
}

#[derive(Clone, Debug)]
pub struct RegistrationParams {
    pub host_id_key: &'static str,
    pub name_hint: (&'static str, &'static str),
}

#[derive(Clone, Debug)]
pub struct OAuthConfig {
    pub name: &'static str,
    pub protocol: Protocol,
    pub client_id: &'static str,
    pub callback_path: &'static str,
    pub scopes: &'static [&'static str],
    pub required_scopes: &'static [&'static str],
    pub resource: Option<&'static str>,
    pub registration: Option<RegistrationParams>,
}

impl OAuthConfig {
    fn provider(&self) -> Result<oauth::Provider<'_>, String> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| oauth::AuthError::Discovery)?;
        oauth::Provider::new(self, http)
    }

    fn enabled(&self, tokens: &oauth::token::Tokens) -> bool {
        self.required_scopes
            .iter()
            .all(|scope| tokens.scopes.iter().any(|s| s == scope))
    }
}

#[derive(Serialize)]
pub struct Account {
    pub id: String,
    pub email: Option<String>,
    pub signed_in: bool,
    pub plan_enabled: bool,
}

#[derive(Serialize)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    pub active: Option<String>,
    pub welcome: bool,
    pub warning: Option<String>,
}

pub struct Access {
    pub account_id: String,
    pub email: Option<String>,
    pub token: Secret,
}

pub trait Authenticate: Send + Sync {
    fn authorize(&self, bound: Option<&str>)
    -> impl Future<Output = Result<Access, String>> + Send;
    fn invalidate(
        &self,
        id: &str,
        token: &Secret,
    ) -> impl Future<Output = Result<(), String>> + Send;
}

pub trait AccountManagement: Send + Sync {
    fn accounts(&self, id: Option<String>)
    -> impl Future<Output = Result<Accounts, String>> + Send;
    fn sign_in(
        &self,
        sign_in: &SignIn,
        id: Option<String>,
        open: impl Fn(&str) -> Result<(), String> + Send + Sync,
    ) -> impl Future<Output = Result<Accounts, String>> + Send;
    fn sign_out(&self, id: &str) -> impl Future<Output = Result<Accounts, String>> + Send;
}

pub struct OAuth {
    config: OAuthConfig,
    store: keychain::Store,
}

impl OAuth {
    pub fn new(config: OAuthConfig, app_id: &str) -> Self {
        Self::with_storage_dir(config, app_id, crate::storage_dir())
    }

    pub(crate) fn with_storage_dir(
        config: OAuthConfig,
        app_id: &str,
        directory: Option<PathBuf>,
    ) -> Self {
        let store = keychain::Store::new(app_id, config.name, directory);
        Self { config, store }
    }

    async fn open(&self) -> Result<(keychain::Keychain, session::Session), String> {
        self.store.open::<session::Session>().await
    }
}

impl Authenticate for OAuth {
    async fn authorize(&self, bound: Option<&str>) -> Result<Access, String> {
        let (store, auth) = self.open().await?;
        auth.authorize(&self.config, &store, bound).await
    }

    async fn invalidate(&self, id: &str, token: &Secret) -> Result<(), String> {
        let (store, mut auth) = self.open().await?;
        auth.invalidate(&store, id, token.expose()).await
    }
}

impl AccountManagement for OAuth {
    async fn accounts(&self, id: Option<String>) -> Result<Accounts, String> {
        let (store, auth) = self.open().await?;
        auth.resume(&self.config, &store, id).await
    }

    async fn sign_in(
        &self,
        sign_in: &SignIn,
        id: Option<String>,
        open: impl Fn(&str) -> Result<(), String> + Send + Sync,
    ) -> Result<Accounts, String> {
        sign_in.start(self, id, open).await
    }

    async fn sign_out(&self, id: &str) -> Result<Accounts, String> {
        let (store, auth) = self.open().await?;
        auth.sign_out(&self.config, &store, id).await
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    #[cfg(target_os = "macos")]
    pub(crate) use super::session::tests::TestKeychain;
    use super::*;

    pub(super) fn test_config() -> OAuthConfig {
        OAuthConfig {
            name: "Example",
            protocol: Protocol::OpenId {
                issuer: "http://127.0.0.1:0".into(),
            },
            client_id: "bootstrap",
            callback_path: "/auth/callback",
            scopes: &[
                "profile",
                "email",
                "offline_access",
                "files.read",
                "files.write",
            ],
            required_scopes: &["files.read", "files.write"],
            resource: Some("https://api.example.test"),
            registration: Some(RegistrationParams {
                host_id_key: "host_id",
                name_hint: ("app_hint", "Example"),
            }),
        }
    }
}
