mod agent;
mod errors;
#[cfg(target_os = "macos")]
mod integration;

use std::{sync::Arc, time::Duration};

use rig::{AgentBuilder, providers::openai::wire::OPENAI, rig_reqwest::reqwest};
use serde::Deserialize;

use super::{Catalog, Model, ModelProvider};
use crate::authentication::{
    Authenticate, OAuth, OAuthConfig, Protocol, RegistrationParams, Subscription,
};

pub struct OpenAI<A = OAuth> {
    auth: Arc<A>,
    endpoint: Arc<str>,
    subscription: Subscription<A>,
    model: Result<agent::PlanModel, &'static str>,
}

impl OpenAI {
    pub(super) fn new(app_id: &str, id: Result<&str, &'static str>) -> Self {
        Self::with_auth(authentication(app_id), OPENAI.base_url.into(), id)
    }
}

impl<A: Authenticate> OpenAI<A> {
    pub(super) fn with_auth(auth: A, endpoint: Arc<str>, id: Result<&str, &'static str>) -> Self {
        let auth = Arc::new(auth);
        let model = id.and_then(|id| agent::PlanModel::new(&endpoint, id));
        Self {
            subscription: Subscription::new(auth.clone()),
            auth,
            endpoint,
            model,
        }
    }

    pub(super) fn with_model(&self, id: Result<&str, &'static str>) -> Self {
        let model = id.and_then(|id| match &self.model {
            Ok(model) => Ok(model.with_id(id)),
            Err(_) => agent::PlanModel::new(&self.endpoint, id),
        });
        Self {
            auth: self.auth.clone(),
            endpoint: self.endpoint.clone(),
            subscription: self.subscription.clone(),
            model,
        }
    }
}

pub(crate) fn authentication(app_id: &str) -> OAuth {
    OAuth::new(oauth_config(OPENAI.base_url), app_id)
}

pub(super) fn oauth_config(resource: &'static str) -> OAuthConfig {
    OAuthConfig {
        name: "ChatGPT",
        protocol: Protocol::OpenId {
            issuer: "https://auth.openai.com".into(),
        },
        client_id: "dynamic_agent_client",
        callback_path: "/auth/callback",
        scopes: &[
            "profile",
            "email",
            "offline_access",
            "resource.invoke",
            "chatgpt.tokens.use.direct",
        ],
        required_scopes: &["resource.invoke", "chatgpt.tokens.use.direct"],
        resource: Some(resource),
        registration: Some(RegistrationParams {
            host_id_key: "ext_agent_host_id",
            name_hint: ("agent_name_hint", "Talksify"),
        }),
    }
}

impl<A: Authenticate + 'static> ModelProvider for OpenAI<A> {
    fn agent(&self) -> Result<AgentBuilder, String> {
        self.model
            .as_ref()
            .map_err(|&error| error)?
            .builder(self.subscription.clone())
    }

    fn reset_conversation(&mut self) {
        self.subscription.reset();
    }

    async fn models(&self) -> Result<Catalog, String> {
        #[derive(Deserialize)]
        struct CatalogEntry {
            slug: String,
            display_name: String,
            visibility: String,
        }

        #[derive(Deserialize)]
        struct ModelList {
            models: Vec<CatalogEntry>,
        }

        let account = self.auth.authorize(None).await?;
        let token = account.token.expose();
        let response = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| "Couldn’t initialize the OpenAI connection.")?
            .get(format!("{}/models", self.endpoint))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| {
                let (cause, message) = errors::network(&error, false);
                errors::log("models.send", cause, None, None, None);
                message
            })?;
        let status = response.status();
        let request_id = response
            .headers()
            .get("x-request-id")
            .and_then(|id| id.to_str().ok())
            .filter(|id| errors::identifier(id, token))
            .map(str::to_owned);
        let body = response.bytes().await.map_err(|error| {
            let (cause, _) = errors::network(&error, true);
            errors::log(
                "models.read",
                cause,
                Some(status.as_u16()),
                None,
                request_id.as_deref(),
            );
            "Could not read the OpenAI model list."
        })?;
        if !status.is_success() {
            let error = serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default();
            let code = error
                .pointer("/error/code")
                .and_then(|code| code.as_str())
                .filter(|code| errors::identifier(code, token));
            errors::log(
                "models.http",
                "provider_rejection",
                Some(status.as_u16()),
                code,
                request_id.as_deref(),
            );
            let code = code.unwrap_or_default();
            if errors::disconnected(code) {
                self.auth
                    .invalidate(&account.account_id, &account.token)
                    .await?;
            }
            return Err(errors::message(status.as_u16(), code).into());
        }
        let list: ModelList = serde_json::from_slice(&body).map_err(|_| {
            errors::log(
                "models.read",
                "invalid_catalog",
                Some(status.as_u16()),
                None,
                request_id.as_deref(),
            );
            "OpenAI returned an invalid model list."
        })?;
        Ok(Catalog {
            account_id: Some(account.account_id),
            email: account.email,
            models: list
                .models
                .into_iter()
                .filter(|model| model.visibility == "list")
                .map(|model| Model {
                    slug: model.slug,
                    display_name: Some(model.display_name),
                })
                .collect(),
        })
    }
}

#[cfg(target_os = "macos")]
#[cfg(test)]
mod tests {
    use super::*;
    use crate::authentication::fixtures::TestKeychain;
    use axum::{Router, http::header, routing::get};
    use serde_json::{json, to_value};
    use tokio::net::TcpListener;

    pub(super) async fn test_plan(resource: String, model: Option<&str>) -> (OpenAI, TestKeychain) {
        let mut config = oauth_config("https://api.example.test");
        config.protocol = Protocol::OpenId {
            issuer: "http://127.0.0.1:0".into(),
        };
        let keychain = TestKeychain::with_plan(config).await;
        let plan = OpenAI::with_auth(
            keychain.connection(),
            resource.into(),
            model.ok_or("No model selected."),
        );
        (plan, keychain)
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn models_reports_a_connection_error_for_an_unreachable_endpoint() {
        let (plan, _keychain) = test_plan("http://127.0.0.1:0".into(), None).await;
        assert_eq!(
            plan.models().await.err().as_deref(),
            Some("Couldn’t connect to OpenAI. Check your connection and try again.")
        );
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn models_reports_provider_errors_without_losing_sign_in() {
        use axum::http::{HeaderMap, StatusCode};
        use tokio::sync::watch;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (plan, _keychain) =
            test_plan(format!("http://{}", listener.local_addr().unwrap()), None).await;
        let (reply, response) = watch::channel((StatusCode::OK, "private invalid JSON"));
        let app = Router::new().route(
            "/models",
            get(move |headers: HeaderMap| async move {
                if headers
                    .get(header::AUTHORIZATION)
                    .is_some_and(|v| v == "Bearer private-access")
                {
                    *response.borrow()
                } else {
                    (StatusCode::UNAUTHORIZED, "")
                }
            }),
        );
        let catalog = tokio::select! {
            _ = axum::serve(listener, app) => panic!("model server stopped"),
            result = async {
                assert_eq!(
                    plan.models().await.err().as_deref(),
                    Some("OpenAI returned an invalid model list.")
                );
                reply.send((
                    StatusCode::TOO_MANY_REQUESTS,
                    r#"{"error":{"code":"rate_limit_exceeded","message":"private details"}}"#,
                )).unwrap();
                assert_eq!(
                    plan.models().await.err().as_deref(),
                    Some("OpenAI is limiting requests. Check your usage or try again later.")
                );
                reply.send((StatusCode::OK, r#"{"models":[]}"#)).unwrap();
                plan.models().await
            } => result.unwrap(),
        };
        assert_eq!(to_value(catalog).unwrap()["account_id"], "personal");
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn models_returns_only_visible_choices_without_account_secrets() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (plan, _keychain) =
            test_plan(format!("http://{}", listener.local_addr().unwrap()), None).await;
        let models = json!({"models": [
            {"slug": "internal", "display_name": "Private", "visibility": "hide"},
            {"slug": "plan-model", "display_name": "Plan Model", "visibility": "list"}
        ]});
        let app = Router::new().route(
            "/models",
            get(move || async move {
                (
                    [(header::CONTENT_TYPE, "application/json")],
                    models.to_string(),
                )
            }),
        );
        let catalog = tokio::select! {
            _ = axum::serve(listener, app) => panic!("model server stopped"),
            result = plan.models() => result.unwrap(),
        };
        assert_eq!(
            to_value(catalog).unwrap(),
            json!({
                "account_id": "personal",
                "email": "shared@example.com",
                "models": [{"slug": "plan-model", "display_name": "Plan Model"}]
            })
        );
    }
}
