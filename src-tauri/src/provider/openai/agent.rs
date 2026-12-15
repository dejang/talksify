use std::sync::{Arc, OnceLock};

use rig::{
    AgentBuilder, ErrorKind, ErrorReport, Model,
    effect::{Answered, EffectId, EffectKind, HandlerDescriptor, family},
    handlers::Handlers,
    http_client::{self, HeaderMap, HeaderValue, HttpMiddleware, ReqwestClient, StatusCode},
    providers::{
        chatgpt,
        openai::{
            OpenAIConfig,
            responses_api::{ResponsesToolDefinition, wire::Responses},
        },
    },
    rig_reqwest::reqwest,
    serve::{AfterServe, Dispatch, ErasedHandler, Intercept, Reply, Serve, adapters::ModelAdapter},
    wasm_compat::WasmBoxedFuture,
    wire::Secret,
};
use serde_json::json;

use super::errors;
use crate::authentication::{Authenticate, Subscription};

pub(super) struct PlanModel(Arc<Model<Responses>>);

impl PlanModel {
    pub(super) fn new(endpoint: &str, id: &str) -> Result<Self, &'static str> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| "Couldn’t initialize the OpenAI connection.")?;
        let model = OpenAIConfig::with_key(&chatgpt::DIALECT, "")
            .with_base_url(endpoint)
            .connect(ReqwestClient::from(http))
            .responses(id);
        Ok(Self(Arc::new(model)))
    }

    pub(super) fn with_id(&self, id: &str) -> Self {
        let mut model = self.0.clone();
        if model.wire.model != id {
            Arc::make_mut(&mut model).wire.model = id.into();
        }
        Self(model)
    }

    pub(super) fn builder<A: Authenticate + 'static>(
        &self,
        subscription: Subscription<A>,
    ) -> Result<AgentBuilder, String> {
        let handler = ErasedHandler::new(ChatGpt {
            subscription,
            model: self.0.clone(),
        });
        let key = handler.key().clone();
        let handlers = Handlers::default();
        handlers
            .register_erased(key.clone(), handler)
            .map_err(|error| error.message)?;
        Ok(AgentBuilder::over_handlers(handlers, "talksify", key))
    }
}

struct ChatGpt<A> {
    subscription: Subscription<A>,
    model: Arc<Model<Responses>>,
}

impl<A: Authenticate + 'static> Serve for ChatGpt<A> {
    type Family = family::Completion;

    fn descriptor(&self) -> HandlerDescriptor {
        ModelAdapter::new("default", self.model.as_ref().clone()).descriptor()
    }

    async fn serve(&self, mut kind: EffectKind, dispatch: Dispatch) -> Reply {
        let token = match self.subscription.access_token().await {
            Ok(token) => token,
            Err(message) => {
                errors::log("session.access", &message, None, None, None);
                return Reply::Outcome(Err(ErrorReport::new(ErrorKind::Provider, message)));
            }
        };
        let mut model = self.model.as_ref().clone();
        model.wire.provider.api_key = token.clone();
        if let EffectKind::Completion { request, .. } = &mut kind
            && !request.tools.is_empty()
        {
            let tools = std::mem::take(&mut Arc::make_mut(request).tools)
                .into_iter()
                .map(Arc::unwrap_or_clone)
                .map(ResponsesToolDefinition::from)
                .collect::<Vec<_>>();
            let mut namespace =
                ResponsesToolDefinition::hosted("namespace").with_config("tools", json!(tools));
            namespace.name = "talksify".into();
            namespace.description = "Tools available in the Talksify assistant.".into();
            model.wire.tools.push(namespace);
        }
        let http = PlanHeaders::default();
        model.transport = model.transport.with_middleware(http.clone());
        ErasedHandler::new(ModelAdapter::new("default", model))
            .layered(PlanErrors {
                subscription: self.subscription.clone(),
                token,
                http,
            })
            .handle(kind, dispatch)
            .await
    }
}

#[derive(Clone, Default)]
struct PlanHeaders(Arc<OnceLock<(u16, Option<HeaderValue>)>>);

impl HttpMiddleware for PlanHeaders {
    fn after_response<'a>(
        &'a self,
        _: http_client::Exchange<'a>,
        status: StatusCode,
        headers: &'a HeaderMap,
    ) -> WasmBoxedFuture<'a, http_client::Result<()>> {
        self.0
            .get_or_init(|| (status.as_u16(), headers.get("x-request-id").cloned()));
        Box::pin(std::future::ready(Ok(())))
    }
}

struct PlanErrors<A> {
    subscription: Subscription<A>,
    token: Secret,
    http: PlanHeaders,
}

impl<A: Authenticate + 'static> Intercept for PlanErrors<A> {
    fn name(&self) -> String {
        "ChatGPT".into()
    }

    async fn after(
        &self,
        _: EffectId,
        _: &EffectKind,
        outcome: &Result<Answered, ErrorReport>,
    ) -> AfterServe {
        let parsed;
        let (body, kind) = match outcome {
            Ok(Answered::Completion(response))
                if response.raw["status"] == "incomplete"
                    || !response.raw["error"].is_null()
                    || response.error.is_some() =>
            {
                (&response.raw, ErrorKind::ProviderResponse)
            }
            Ok(_) => return AfterServe::Keep,
            Err(report) => {
                parsed = report
                    .provider_response_json()
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                (&parsed, report.kind)
            }
        };
        let token = self.token.expose();
        let error = body
            .pointer("/response/error")
            .or_else(|| body.get("error"))
            .unwrap_or(body);
        let identifier = |value: &str| errors::identifier(value, token);
        let code = error["code"].as_str().filter(|s| identifier(s));
        let status = self.http.0.get().map(|(status, _)| *status);
        let id = self
            .http
            .0
            .get()
            .and_then(|(_, id)| id.as_ref()?.to_str().ok())
            .filter(|s| identifier(s));
        let (cause, message) = match kind {
            ErrorKind::ProviderResponse if body["status"] == "incomplete" => (
                "incomplete",
                "OpenAI returned an incomplete response. Try again.",
            ),
            ErrorKind::ProviderResponse => (
                "provider_rejection",
                errors::message(status.unwrap_or_default(), code.unwrap_or_default()),
            ),
            ErrorKind::Http
                if outcome
                    .as_ref()
                    .is_err_and(|e| e.message.starts_with("HttpError: Invalid content type")) =>
            {
                (
                    "invalid_content_type",
                    "OpenAI returned an unexpected response type instead of an event stream.",
                )
            }
            ErrorKind::Http if status.is_none() => (
                "connect",
                "Couldn’t connect to OpenAI. Check your connection and try again.",
            ),
            ErrorKind::Response | ErrorKind::Http => (
                "truncated",
                "The OpenAI response stream was interrupted before completion. Try again.",
            ),
            ErrorKind::Timeout => ("timeout", "OpenAI stopped responding. Try again."),
            _ => (
                kind.code(),
                "OpenAI didn’t complete the response. Try again.",
            ),
        };
        let stage = match status {
            None => "responses.send",
            Some(200..=299) => "responses.stream",
            Some(_) => "responses.http",
        };
        errors::log(stage, cause, status, code, id);
        let mut message = message.to_owned();
        if let Some(param) = error["param"].as_str().filter(|s| identifier(s)) {
            message.push_str(&format!(" Parameter: {param}."));
        }
        if code.is_some_and(errors::disconnected)
            && let Err(why) = self.subscription.invalidate(&self.token).await
        {
            errors::log("session.invalidate", &why, None, None, None);
            message = why;
        }
        AfterServe::Replace(Err(ErrorReport::new(ErrorKind::Provider, message)))
    }
}
