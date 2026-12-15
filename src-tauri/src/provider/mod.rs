mod local;
pub(crate) mod openai;

pub use local::Local;
pub use openai::OpenAI;
use rig::AgentBuilder;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Catalog {
    pub account_id: Option<String>,
    pub email: Option<String>,
    pub models: Vec<Model>,
}

#[derive(Serialize)]
pub struct Model {
    pub slug: String,
    pub display_name: Option<String>,
}

pub trait ModelProvider: Send + Sync {
    fn agent(&self) -> Result<AgentBuilder, String>;

    fn models(&self) -> impl Future<Output = Result<Catalog, String>> + Send;

    fn reset_conversation(&mut self) {}
}

pub enum Provider {
    Local(Local),
    OpenAI(OpenAI),
}

impl ModelProvider for Provider {
    fn agent(&self) -> Result<AgentBuilder, String> {
        match self {
            Self::Local(provider) => provider.agent(),
            Self::OpenAI(provider) => provider.agent(),
        }
    }

    async fn models(&self) -> Result<Catalog, String> {
        match self {
            Self::Local(provider) => provider.models().await,
            Self::OpenAI(provider) => provider.models().await,
        }
    }

    fn reset_conversation(&mut self) {
        match self {
            Self::Local(provider) => provider.reset_conversation(),
            Self::OpenAI(provider) => provider.reset_conversation(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistantProvider {
    #[default]
    Local,
    OpenAI,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ProviderSettings {
    pub provider: AssistantProvider,
    pub openai_model: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
}

impl ProviderSettings {
    pub(crate) fn model_id(&self) -> Result<&str, &'static str> {
        let (model, missing) = match self.provider {
            AssistantProvider::Local => {
                local::validate_endpoint(self.base_url.as_deref().unwrap_or_default())?;
                (&self.model, "Enter a model ID.")
            }
            AssistantProvider::OpenAI => {
                (&self.openai_model, "Choose an OpenAI model in Settings.")
            }
        };
        model
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .ok_or(missing)
    }

    pub(crate) fn changes_destination(&self, next: &Self) -> bool {
        self.provider != next.provider
            || match self.provider {
                AssistantProvider::Local => self.base_url != next.base_url,
                AssistantProvider::OpenAI => false,
            }
    }

    pub fn configure(&self, app_id: &str) -> Provider {
        let model = self.model_id();
        match self.provider {
            AssistantProvider::Local => Provider::Local(Local::new(
                self.base_url.as_deref().unwrap_or_default(),
                model,
            )),
            AssistantProvider::OpenAI => Provider::OpenAI(OpenAI::new(app_id, model)),
        }
    }
}

impl Provider {
    pub(crate) fn reconfigure(&self, next: &ProviderSettings, app_id: &str) -> Self {
        match (self, next.provider) {
            (Self::OpenAI(plan), AssistantProvider::OpenAI) => {
                Self::OpenAI(plan.with_model(next.model_id()))
            }
            _ => next.configure(app_id),
        }
    }
}
