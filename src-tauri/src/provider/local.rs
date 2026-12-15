use rig::{
    AgentBuilder, DynModel,
    operation::Completion,
    providers::openai::{OpenAI, OpenAIConfig, wire::Auth},
    wire::Secret,
};
use url::Url;

use super::{Catalog, Model, ModelProvider};

pub(super) fn validate_endpoint(endpoint: &str) -> Result<(), &'static str> {
    if Url::parse(endpoint)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
    {
        Ok(())
    } else {
        Err("Enter an HTTP or HTTPS endpoint.")
    }
}

pub struct Local {
    endpoint: String,
    model: Result<DynModel<Completion>, &'static str>,
}

fn client(endpoint: &str) -> OpenAI {
    OpenAIConfig::new(Secret::default())
        .with_auth(Auth::OptionalBearer)
        .with_base_url(endpoint)
        .client()
}

impl Local {
    pub(super) fn new(endpoint: &str, id: Result<&str, &'static str>) -> Self {
        Self {
            endpoint: endpoint.to_owned(),
            model: id.map(|id| client(endpoint).responses(id).erase()),
        }
    }
}

impl ModelProvider for Local {
    fn agent(&self) -> Result<AgentBuilder, String> {
        Ok(AgentBuilder::new(self.model.clone()?))
    }

    async fn models(&self) -> Result<Catalog, String> {
        validate_endpoint(&self.endpoint)?;
        let list = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            client(&self.endpoint).list_models(),
        )
        .await
        .map_err(|_| "The model server timed out.")?
        .map_err(|_| "Could not load models from this endpoint.")?;
        Ok(Catalog {
            account_id: None,
            email: None,
            models: list
                .into_iter()
                .map(|model| Model {
                    slug: model.id,
                    display_name: model.name,
                })
                .collect(),
        })
    }
}
