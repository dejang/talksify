mod common;

use std::sync::{Arc, Mutex};

use common::{MockReply, spawn_mock_server};
use rig::{
    AgentBuilder, ErrorKind, ErrorReport,
    agent::{AgentHook, DispatchAction, DispatchEvent, HookContext},
    completion::{
        CompletionRequest, Effort, Reasoning,
        message::{Message, UserContent},
    },
    effect::EffectKind,
    test_utils::{MOCK_MODEL, MockCompletionModel, MockStreamEvent},
};
use serde_json::{Value, json};
use talksify_lib::{
    assistant::{Assistant, AssistantOptions, parse_action_input},
    events::{AssistantPayload, OutcomeStatus},
    provider::{AssistantProvider, Catalog, Model, ModelProvider, ProviderSettings},
};

#[cfg(test)]
mod assistant_integration {
    use super::*;

    struct TestProvider(MockCompletionModel);

    impl ModelProvider for TestProvider {
        fn agent(&self) -> Result<AgentBuilder, String> {
            Ok(AgentBuilder::new(self.0.clone())
                .seed(42)
                .reasoning(Effort::Medium))
        }

        async fn models(&self) -> Result<Catalog, String> {
            Ok(Catalog {
                account_id: None,
                email: None,
                models: vec![Model {
                    slug: MOCK_MODEL.into(),
                    display_name: None,
                }],
            })
        }
    }

    fn local(base_url: String) -> impl ModelProvider {
        ProviderSettings {
            provider: AssistantProvider::Local,
            model: Some("test-model".into()),
            base_url: Some(base_url),
            ..ProviderSettings::default()
        }
        .configure("talksify.test.assistant")
    }

    fn build_assistant<P: ModelProvider>(
        provider: P,
        max_repair_attempts: u32,
        thinking_level: &str,
        events: Arc<Mutex<Vec<AssistantPayload>>>,
    ) -> Assistant<P> {
        Assistant::new(
            provider,
            AssistantOptions {
                parallelism: std::num::NonZeroUsize::MIN,
                max_repair_attempts,
                thinking_level: serde_json::from_value(json!(thinking_level))
                    .expect("thinking level"),
            },
            Arc::new(move |payload| {
                events.lock().expect("events lock").push(payload);
            }),
        )
        .expect("assistant construction")
    }

    fn create_surface_envelope(surface_id: &str, text: &str) -> Value {
        json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": surface_id,
                "catalogId": "https://talksify.app/a2ui/v1_0/catalog.json",
                "components": [
                    { "id": "root", "component": "Column", "children": ["status_text", "approve_btn"] },
                    { "id": "status_text", "component": "Text", "text": text },
                    { "id": "approve_btn", "component": "Button", "label": "Approve", "action": { "event": { "name": "approve_order" } } }
                ]
            }
        })
    }

    fn jsonl(envelopes: &[Value]) -> String {
        envelopes
            .iter()
            .map(|envelope| format!("{envelope}\n"))
            .collect()
    }

    fn text_turn(text: String) -> [MockStreamEvent; 2] {
        [
            MockStreamEvent::text(text),
            MockStreamEvent::final_response_with_default_usage(),
        ]
    }

    fn user_texts(request: &CompletionRequest) -> impl Iterator<Item = &str> {
        request
            .chat_history
            .iter()
            .flat_map(|message| match message.as_ref() {
                Message::User { content } => content.as_slice(),
                _ => &[],
            })
            .filter_map(UserContent::as_text)
    }

    fn messages(events: &[AssistantPayload]) -> impl Iterator<Item = &Value> {
        events.iter().filter_map(|event| match event {
            AssistantPayload::Message(envelope) => Some(envelope),
            _ => None,
        })
    }

    fn tool_call_count(events: &[AssistantPayload], name: &str) -> usize {
        events
            .iter()
            .filter(|event| matches!(event, AssistantPayload::ToolCall(tool) if tool == name))
            .count()
    }

    fn latest_outcome(events: &[AssistantPayload]) -> (OutcomeStatus, u32, u32, Vec<String>) {
        events
            .iter()
            .rev()
            .find_map(|event| match event {
                AssistantPayload::Outcome {
                    status,
                    accepted,
                    rejected,
                    failures,
                } => Some((*status, *accepted, *rejected, failures.clone())),
                _ => None,
            })
            .expect("outcome emitted")
    }

    #[tokio::test]
    async fn local_prompt_succeeds_when_the_endpoint_forbids_authorization_headers() {
        let events = Arc::default();
        let reply = jsonl(&[create_surface_envelope("local", "Ready")]);
        let (base_url, _, server) = spawn_mock_server(None, vec![MockReply::message(reply, None)])
            .await
            .expect("spawn anonymous endpoint");
        let mut assistant = build_assistant(local(base_url), 0, "default", Arc::clone(&events));
        assistant.prompt("check status").await.expect("prompt");
        server.abort();
        let (status, accepted, _, _) = latest_outcome(&events.lock().expect("events lock"));
        assert_eq!(status, OutcomeStatus::Completed);
        assert_eq!(accepted, 1);
    }

    #[tokio::test]
    async fn prompt_sends_selected_reasoning_effort_or_leaves_it_to_the_server() {
        let reply = jsonl(&[create_surface_envelope("surface-1", "Done")]);
        for (level, effort) in [
            ("default", None),
            ("off", Some("none")),
            ("minimal", Some("minimal")),
            ("low", Some("low")),
            ("medium", Some("medium")),
            ("high", Some("high")),
            ("xhigh", Some("xhigh")),
            ("max", Some("max")),
        ] {
            let (base_url, requests, server) =
                spawn_mock_server(None, vec![MockReply::message(reply.clone(), None)])
                    .await
                    .expect("spawn mock server");
            let mut assistant = build_assistant(local(base_url), 0, level, Arc::default());
            assistant.prompt("check status").await.expect("prompt");
            let requests = requests.lock().expect("requests lock");
            assert_eq!(requests.len(), 1, "{level}");
            if let Some(expected) = effort {
                assert_eq!(requests[0]["reasoning"]["effort"], expected, "{level}");
            } else {
                assert!(requests[0].get("reasoning").is_none());
            }
            server.abort();
        }
    }

    #[tokio::test]
    async fn prompt_preserves_provider_options_unless_reasoning_is_overridden() {
        let reply = jsonl(&[create_surface_envelope("surface-1", "Done")]);
        for (level, expected) in [
            ("default", Reasoning::Effort(Effort::Medium)),
            ("off", Reasoning::Off),
            ("high", Reasoning::Effort(Effort::High)),
        ] {
            let model = MockCompletionModel::from_stream_turns([text_turn(reply.clone())]);
            let mut assistant =
                build_assistant(TestProvider(model.clone()), 0, level, Arc::default());
            assistant.prompt("check status").await.expect("prompt");

            let requests = model.requests();
            let options = &requests[0].options;
            assert_eq!(options.seed, Some(42), "{level}");
            assert_eq!(options.reasoning, Some(expected), "{level}");
        }
    }

    #[tokio::test]
    async fn reset_conversation_drops_prior_turn_history() {
        let model = MockCompletionModel::from_stream_turns(
            [
                create_surface_envelope("surface-1", "first turn"),
                create_surface_envelope("surface-2", "second turn"),
            ]
            .map(|envelope| text_turn(jsonl(&[envelope]))),
        );
        let mut assistant = build_assistant(TestProvider(model.clone()), 0, "low", Arc::default());
        assistant
            .prompt("first-turn marker prompt")
            .await
            .expect("first prompt");
        assistant.reset_conversation();
        assistant
            .prompt("second-turn marker prompt")
            .await
            .expect("second prompt");
        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        assert!(user_texts(&requests[0]).any(|text| text.contains("first-turn marker prompt")));
        assert!(user_texts(&requests[1]).any(|text| text.contains("second-turn marker prompt")));
        assert!(!user_texts(&requests[1]).any(|text| text.contains("first-turn marker prompt")));
    }

    #[tokio::test]
    async fn prompt_keeps_think_private_and_emits_valid_streamed_jsonl() {
        let create = create_surface_envelope("surface-1", "approved");
        let update = json!({
            "version": "1.0",
            "updateDataModel": { "surfaceId": "surface-1", "path": "/status", "value": "done" }
        });
        let model = MockCompletionModel::from_stream_turns([
            vec![
                MockStreamEvent::tool_call(
                    "call-1",
                    "think",
                    json!({ "thought": "plan the response" }),
                ),
                MockStreamEvent::final_response_with_default_usage(),
            ],
            vec![
                MockStreamEvent::text(format!("{create}\n")),
                MockStreamEvent::text(format!("{update}\n")),
                MockStreamEvent::final_response_with_default_usage(),
            ],
        ]);
        let events = Arc::default();
        let mut assistant =
            build_assistant(TestProvider(model.clone()), 0, "low", Arc::clone(&events));
        assistant.prompt("approve order 42").await.expect("prompt");

        let requests = model.requests();
        let tools = &requests[0].tools;
        assert!(tools.iter().any(|tool| tool.name.as_str() == "think"));
        assert!(
            !tools
                .iter()
                .any(|tool| tool.name.as_str() == "a2ui_validator")
        );
        assert!(
            requests[1]
                .chat_history
                .iter()
                .flat_map(|message| message.results())
                .any(|result| result.name.as_str() == "think" && !result.is_error)
        );
        let emitted = events.lock().expect("events lock");
        assert_eq!(tool_call_count(&emitted, "think"), 0);
        assert!(messages(&emitted).eq([&create, &update]));
        assert_eq!(
            latest_outcome(&emitted),
            (OutcomeStatus::Completed, 2, 0, vec![])
        );
    }

    #[tokio::test]
    async fn prompt_returns_every_scoped_summary_when_urls_exceed_the_page_limit() {
        let urls = ["https://example.com/north", "https://example.com/south"];
        let scope = "Express delivery charges";
        let charges = ["Delivery costs $5", "Delivery is free"];
        let call = MockReply::new(json!({
            "type": "function_call", "name": "url_summarizer", "status": "completed",
            "arguments": json!({ "urls": urls, "scope": scope }).to_string()
        }));
        let reply = jsonl(&[create_surface_envelope("delivery", "Compared")]);
        let (base_url, requests, server) = spawn_mock_server(
            None,
            vec![
                call,
                MockReply::message(charges[0].into(), None),
                MockReply::message(charges[1].into(), None),
                MockReply::message(reply, None),
            ],
        )
        .await
        .expect("spawn mock server");
        let mut assistant = build_assistant(local(base_url), 0, "default", Arc::default());
        assistant
            .prompt("Compare delivery options")
            .await
            .expect("prompt");
        server.abort();

        let requests = requests.lock().expect("requests lock");
        let output = requests[3]["input"]
            .as_array()
            .expect("model input")
            .iter()
            .find(|item| item["type"] == "function_call_output")
            .expect("summary result");
        let summaries: Vec<Value> =
            serde_json::from_str(output["output"].as_str().expect("tool output"))
                .expect("summary list");
        let inputs = [&requests[1], &requests[2]].map(|request| request["input"].to_string());
        assert_eq!(summaries.len(), urls.len());
        for url in urls {
            let index = inputs
                .iter()
                .position(|input| input.contains(scope) && input.contains(url))
                .expect("scoped page request");
            assert!(
                summaries.contains(&json!({ "url": url, "summary": charges[index] })),
                "{summaries:?}"
            );
        }
    }

    #[tokio::test]
    async fn summary_provider_failure_does_not_turn_the_next_cancellation_into_a_failure() {
        struct Interrupt;
        impl AgentHook for Interrupt {
            async fn on_dispatch(&self, _: &HookContext, e: DispatchEvent<'_>) -> DispatchAction {
                let EffectKind::Completion { request, .. } = e.kind else {
                    return DispatchAction::Proceed;
                };
                match user_texts(request).last() {
                    Some("cancel") => DispatchAction::stop("cancelled"),
                    Some(text) if text.contains("example.com/fees") => DispatchAction::deny(
                        ErrorReport::new(ErrorKind::Provider, "Renew your subscription now."),
                    ),
                    _ => DispatchAction::Proceed,
                }
            }
        }

        struct Interruptible(TestProvider);
        impl ModelProvider for Interruptible {
            fn agent(&self) -> Result<AgentBuilder, String> {
                Ok(self.0.agent()?.add_hook(Interrupt))
            }

            async fn models(&self) -> Result<Catalog, String> {
                self.0.models().await
            }
        }

        let args = json!({ "urls": ["https://example.com/fees"], "scope": "Fees" });
        let model = MockCompletionModel::from_stream_turns([[
            MockStreamEvent::tool_call("call-1", "url_summarizer", args),
            MockStreamEvent::final_response_with_default_usage(),
        ]]);
        let events = Arc::default();
        let provider = Interruptible(TestProvider(model));
        let mut assistant = build_assistant(provider, 0, "low", Arc::clone(&events));
        let outcome = || latest_outcome(&events.lock().expect("events lock"));

        assistant.prompt("look up fees").await.expect("prompt");
        let (status, _, _, failures) = outcome();
        assert_eq!(status, OutcomeStatus::Failed);
        assert_eq!(failures, ["Renew your subscription now."]);

        assistant.prompt("cancel").await.expect("prompt");
        assert_eq!(outcome(), (OutcomeStatus::Cancelled, 0, 0, vec![]));
    }

    fn invalid_surface_envelope() -> Value {
        json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": "surface-bad",
                "catalogId": "https://talksify.app/a2ui/v1_0/catalog.json",
                "components": [
                    { "id": "root", "component": "Column", "children": [{ "componentId": "row", "path": "/items" }] },
                    { "id": "row", "component": "Text", "text": { "@path": "/label" } }
                ]
            }
        })
    }

    #[tokio::test]
    async fn prompt_reports_validation_failure_without_retry_when_repair_is_disabled() {
        let model = MockCompletionModel::from_stream_turns([text_turn(jsonl(&[
            invalid_surface_envelope(),
        ]))]);
        let events = Arc::default();
        let mut assistant =
            build_assistant(TestProvider(model.clone()), 0, "low", Arc::clone(&events));
        assistant.prompt("emit jsonl").await.expect("prompt");

        assert_eq!(model.request_count(), 1);
        let emitted = events.lock().expect("events lock");
        assert_eq!(messages(&emitted).next(), None);
        let (status, accepted, rejected, failures) = latest_outcome(&emitted);
        assert_eq!(status, OutcomeStatus::Failed);
        assert_eq!((accepted, rejected), (0, 1));
        assert!(
            failures
                .iter()
                .any(|f| f.contains("/components/0") && f.contains("children"))
        );
    }

    #[tokio::test]
    async fn prompt_sends_validation_details_and_preserves_valid_messages_on_repair() {
        let first = create_surface_envelope("surface-1", "first");
        let repaired = create_surface_envelope("surface-2", "repaired");
        let model = MockCompletionModel::from_stream_turns([
            text_turn(format!("{first}\n{}\n", invalid_surface_envelope())),
            text_turn(format!("{repaired}\n")),
        ]);
        let events = Arc::default();
        let mut assistant =
            build_assistant(TestProvider(model.clone()), 2, "high", Arc::clone(&events));
        assistant.prompt("emit jsonl").await.expect("prompt");

        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        assert!(
            user_texts(&requests[1])
                .any(|text| text.contains("/components/0") && text.contains("children"))
        );
        let emitted = events.lock().expect("events lock");
        assert!(messages(&emitted).eq([&first, &repaired]));
        assert_eq!(
            latest_outcome(&emitted),
            (OutcomeStatus::Completed, 2, 0, vec![])
        );
    }

    #[tokio::test]
    async fn prompt_preserves_validation_failures_when_the_repair_stream_fails() {
        let first = create_surface_envelope("surface-1", "first");
        let model = MockCompletionModel::from_stream_turns([
            Vec::from(text_turn(format!(
                "{first}\n{}\n",
                invalid_surface_envelope()
            ))),
            vec![MockStreamEvent::error("repair interrupted")],
        ]);
        let events = Arc::default();
        let mut assistant =
            build_assistant(TestProvider(model.clone()), 2, "high", Arc::clone(&events));
        assistant.prompt("emit jsonl").await.expect("prompt");

        assert_eq!(model.request_count(), 2);
        let emitted = events.lock().expect("events lock");
        assert!(messages(&emitted).eq([&first]));
        let (status, accepted, rejected, failures) = latest_outcome(&emitted);
        assert_eq!(status, OutcomeStatus::Partial);
        assert_eq!((accepted, rejected), (1, 1));
        assert!(
            failures
                .iter()
                .any(|f| f.contains("/components/0") && f.contains("children"))
        );
        assert!(failures.iter().any(|f| f.contains("repair interrupted")));
    }

    #[tokio::test]
    async fn local_prompt_preserves_reasoning_effort_on_repair() {
        let (base_url, requests, server) = spawn_mock_server(
            None,
            vec![
                MockReply::message(jsonl(&[invalid_surface_envelope()]), None),
                MockReply::message(
                    jsonl(&[create_surface_envelope("surface-bad", "fixed")]),
                    None,
                ),
            ],
        )
        .await
        .expect("spawn mock server");
        let mut assistant = build_assistant(local(base_url), 1, "high", Arc::default());
        assistant.prompt("emit jsonl").await.expect("prompt");
        server.abort();

        let requests = requests.lock().expect("requests lock");
        assert_eq!(requests.len(), 2);
        for request in requests.iter() {
            assert_eq!(request["reasoning"]["effort"], "high");
        }
    }

    #[test]
    fn assistant_payload_serializes_with_expected_wire_format() {
        let serialize =
            |payload: AssistantPayload| serde_json::to_value(payload).expect("serialize");
        let envelope = create_surface_envelope("approval", "Ready for review");
        let expected = json!({ "type": "assistant-message", "data": envelope });
        assert_eq!(serialize(AssistantPayload::Message(envelope)), expected);
        assert_eq!(
            serialize(AssistantPayload::ToolCall("search".into())),
            json!({ "type": "assistant-tool-call", "data": "search" })
        );
        assert_eq!(
            serialize(AssistantPayload::Outcome {
                status: OutcomeStatus::Partial,
                accepted: 1,
                rejected: 1,
                failures: vec!["boom".into()],
            }),
            json!({
                "type": "assistant-outcome",
                "data": { "status": "partial", "accepted": 1, "rejected": 1, "failures": ["boom"] }
            })
        );
        assert_eq!(
            serialize(AssistantPayload::Thinking)["type"],
            "assistant-thinking"
        );
        assert_eq!(serialize(AssistantPayload::Idle)["type"], "assistant-idle");
        assert_eq!(
            serialize(AssistantPayload::Busy),
            json!({ "type": "assistant-busy" })
        );
    }

    #[test]
    fn parse_action_input_handles_actions_errors_and_invalid_payloads() {
        let action_raw = json!({
            "version": "1.0",
            "action": {
                "name": "approve",
                "surfaceId": "approval",
                "sourceComponentId": "approve_btn",
                "timestamp": "2026-12-10T00:00:00Z",
                "context": { "order_id": "order-42" }
            }
        })
        .to_string();
        let parsed = parse_action_input(&action_raw)
            .expect("valid action")
            .expect("action should yield serialized input");
        let parsed_value: Value = serde_json::from_str(&parsed).expect("valid json");
        assert_eq!(parsed_value["action"]["name"], "approve");
        assert_eq!(parsed_value["action"]["surfaceId"], "approval");

        let error_raw = json!({
            "version": "1.0",
            "error": {
                "code": "VALIDATION_FAILED",
                "surfaceId": "approval",
                "path": "/root",
                "message": "bad value"
            }
        })
        .to_string();
        assert_eq!(parse_action_input(&error_raw).expect("valid error"), None);

        let renderer_error = json!({
            "version": "1.0",
            "error": {
                "code": "render_failed",
                "message": "component crashed",
                "surfaceId": "surface-1"
            }
        });
        assert_eq!(
            parse_action_input(&renderer_error.to_string()).expect("valid renderer error"),
            None
        );

        for invalid in [
            "{not json",
            r#"{ "version": "1.0" }"#,
            r#"{ "version": "1.0", "unknown": true }"#,
            r#"{ "version": "1.0", "unexpected": true, "error": { "code": "c", "message": "m", "functionCallId": "f1" } }"#,
        ] {
            assert!(parse_action_input(invalid).is_err(), "{invalid}");
        }
    }
}
