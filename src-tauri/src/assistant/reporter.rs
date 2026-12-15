use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use futures::{Stream, TryStreamExt};
use rig::{
    ErrorKind, ErrorReport,
    agent::{
        AgentHook, AgentRunner, DispatchAction, DispatchEvent, HookContext, MultiTurnStreamItem,
        OutcomeAction, OutcomeEvent,
    },
    completion::PromptError,
    effect::EffectKind,
    tool::{Tool, ToolErrorKind, builtin::ThinkTool},
    wasm_compat::WasmCompatSend,
};

use crate::events::AssistantPayload;

pub(crate) struct Reporter {
    on_event: Arc<dyn Fn(AssistantPayload) + Send + Sync>,
    provider_failed: Arc<AtomicBool>,
}

impl Reporter {
    pub(crate) fn new(on_event: Arc<dyn Fn(AssistantPayload) + Send + Sync>) -> Self {
        Self {
            on_event,
            provider_failed: Arc::default(),
        }
    }

    pub(super) fn stream(
        self,
        runner: AgentRunner,
    ) -> impl Stream<Item = Result<MultiTurnStreamItem, PromptError>> {
        let failed = self.provider_failed.clone();
        runner
            .add_hook(self)
            .stream()
            .map_err(move |error| match error {
                PromptError::Cancelled { reason, .. } if failed.load(Ordering::Relaxed) => {
                    PromptError::Report(ErrorReport::new(ErrorKind::Provider, reason))
                }
                other => other,
            })
    }
}

impl AgentHook for Reporter {
    fn on_dispatch(
        &self,
        _ctx: &HookContext,
        event: DispatchEvent<'_>,
    ) -> impl std::future::Future<Output = DispatchAction> + WasmCompatSend {
        match event.kind {
            EffectKind::Completion { .. } => {
                (self.on_event)(AssistantPayload::Thinking);
            }
            EffectKind::ToolCall { name, .. } => {
                let payload = if name == ThinkTool::NAME {
                    AssistantPayload::Thinking
                } else {
                    AssistantPayload::ToolCall(name.clone())
                };
                (self.on_event)(payload);
            }
            _ => {}
        }
        std::future::ready(DispatchAction::Proceed)
    }

    fn on_outcome(
        &self,
        _ctx: &HookContext,
        event: OutcomeEvent<'_>,
    ) -> impl std::future::Future<Output = OutcomeAction> + WasmCompatSend {
        if let Some(result) = event.tool_result()
            && let Some(error) = result.error()
        {
            log::error!("{}", error.message());
            if error.kind() == ToolErrorKind::Provider {
                self.provider_failed.store(true, Ordering::Relaxed);
                return std::future::ready(OutcomeAction::stop(error.message()));
            }
        }
        std::future::ready(OutcomeAction::proceed())
    }
}
