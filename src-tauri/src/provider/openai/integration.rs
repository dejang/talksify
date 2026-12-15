#[path = "../../../tests/common/mod.rs"]
#[cfg(test)]
mod common;

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, mpsc};

    use super::common::{MockReply, spawn_mock_server};
    use axum::{
        Router,
        body::Bytes,
        http::{HeaderMap, StatusCode, Uri, header},
        response::{IntoResponse, Response},
    };
    use serde_json::{Value, json};
    use tokio::net::TcpListener;

    use super::super::{OpenAI, tests::test_plan};
    use crate::assistant::{Assistant, AssistantOptions};
    use crate::events::{AssistantPayload, OutcomeStatus};
    use crate::provider::{AssistantProvider, Provider, ProviderSettings};

    fn plan_assistant(plan: OpenAI) -> (Assistant, mpsc::Receiver<AssistantPayload>) {
        let (sender, events) = mpsc::channel();
        let options = AssistantOptions {
            thinking_level: serde_json::from_value(json!("high")).unwrap(),
            parallelism: std::num::NonZeroUsize::MIN,
            ..AssistantOptions::default()
        };
        let assistant = Assistant::new(
            Provider::OpenAI(plan),
            options,
            Arc::new(move |event| sender.send(event).unwrap()),
        )
        .unwrap();
        (assistant, events)
    }

    fn change_plan_settings(assistant: &mut Assistant) {
        let settings = ProviderSettings {
            provider: AssistantProvider::OpenAI,
            openai_model: Some("new-plan-model".into()),
            ..ProviderSettings::default()
        };
        let options = AssistantOptions {
            thinking_level: serde_json::from_value(json!("medium")).unwrap(),
            ..AssistantOptions::default()
        };
        assistant.reconfigure(options, |provider| {
            provider.reconfigure(&settings, "talksify.test")
        });
    }

    fn surface(id: &str) -> MockReply {
        let message = json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": id,
                "catalogId": "https://talksify.app/a2ui/v1_0/catalog.json",
                "components": [{"id": "root", "component": "Text", "text": "Order approved"}]
            }
        });
        MockReply::message(format!("{message}\n"), None)
    }

    fn assert_completed(events: &mpsc::Receiver<AssistantPayload>) {
        assert!(events.try_iter().any(|event| matches!(
            event,
            AssistantPayload::Outcome {
                status: OutcomeStatus::Completed,
                ..
            }
        )));
    }

    fn assert_failure(events: &mpsc::Receiver<AssistantPayload>, expected: &str) {
        let failures = events
            .try_iter()
            .find_map(|event| match event {
                AssistantPayload::Outcome {
                    status: OutcomeStatus::Failed,
                    failures,
                    ..
                } => Some(failures),
                _ => None,
            })
            .expect("failed outcome");
        assert!(
            failures.iter().any(|message| message.contains(expected)),
            "{failures:?}"
        );
        assert!(failures.iter().all(|message| !message.contains("private-")));
        assert!(
            failures
                .iter()
                .all(|message| !message.contains("Couldn’t reach OpenAI"))
        );
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn plan_prompt_replays_namespaced_tool_calls_and_keeps_history_across_model_changes() {
        let think = MockReply::new(json!({
            "type": "function_call", "name": "think", "namespace": "talksify",
            "call_id": "call_order", "status": "completed",
            "arguments": json!({"thought": "Check order status"}).to_string()
        }));
        let (url, requests, server) = spawn_mock_server(
            Some("Bearer private-access"),
            vec![think, surface("order"), surface("total")],
        )
        .await
        .unwrap();
        let (plan, _keychain) = test_plan(url, Some("plan-model")).await;
        let (mut assistant, events) = plan_assistant(plan);
        assistant.prompt("Review order 42").await.unwrap();
        change_plan_settings(&mut assistant);
        assistant.prompt("Show its total").await.unwrap();
        server.abort();

        let mut messages = events.try_iter().filter_map(|event| match event {
            AssistantPayload::Message(envelope) => Some(envelope),
            _ => None,
        });
        for id in ["order", "total"] {
            let envelope = messages.next().expect("assistant message");
            assert_eq!(envelope["createSurface"]["surfaceId"], id);
        }
        assert_eq!(messages.next(), None);
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        for request in &requests[..2] {
            assert_eq!(request["model"], "plan-model");
            assert_eq!(request["reasoning"]["effort"], "high");
        }
        assert_eq!(requests[2]["model"], "new-plan-model");
        assert_eq!(requests[2]["reasoning"]["effort"], "medium");
        for request in requests.iter() {
            assert_eq!(request["store"], false);
            assert_eq!(request["stream"], true);
        }
        let namespace = requests[0]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|group| {
                group["type"] == "namespace"
                    && group["tools"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|tool| tool["name"] == "think")
            })
            .expect("namespace offering think");
        let input = requests[1]["input"].as_array().unwrap();
        assert!(input.iter().any(|item| item["type"] == "function_call"
            && item["call_id"] == "call_order"
            && item["name"] == "think"
            && item["namespace"] == namespace["name"]));
        assert!(
            input
                .iter()
                .any(|item| item["type"] == "function_call_output"
                    && item["call_id"] == "call_order")
        );
        let history = requests[2]["input"].to_string();
        assert!(history.contains("Review order 42"));
        assert!(history.contains("Order approved"));
        assert!(history.contains("Show its total"));
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn switching_accounts_blocks_the_follow_up_before_sending_history() {
        let mut work = surface("work");
        work.authorization = Some("Bearer private-work-access");
        let (url, requests, server) = spawn_mock_server(
            Some("Bearer private-access"),
            vec![surface("personal"), work],
        )
        .await
        .unwrap();
        let (plan, keychain) = test_plan(url, Some("plan-model")).await;
        let (mut assistant, events) = plan_assistant(plan);
        assistant.prompt("My personal order").await.unwrap();
        assert_completed(&events);

        keychain.resume(Some("work")).await.unwrap();
        assistant.prompt("Show its total").await.unwrap();
        assert_failure(&events, "Close Chat");
        change_plan_settings(&mut assistant);
        assistant.prompt("Show its total").await.unwrap();
        assert_failure(&events, "Close Chat");
        assert_eq!(requests.lock().unwrap().len(), 1);

        assistant.reset_conversation();
        assistant.prompt("Review work expenses").await.unwrap();
        server.abort();
        assert_completed(&events);
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1]["model"], "new-plan-model");
        let input = requests[1]["input"].to_string();
        assert!(input.contains("Review work expenses"));
        assert!(!input.contains("My personal order"));
        assert!(!input.contains("Order approved"));
        assert!(!input.contains("Show its total"));
    }

    async fn failed_prompt(replies: Vec<Response>, expected: &str) -> Vec<Bytes> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (plan, _keychain) = test_plan(
            format!("http://{}", listener.local_addr().unwrap()),
            Some("plan-model"),
        )
        .await;
        let (mut assistant, events) = plan_assistant(plan);
        let (sender, requests) = mpsc::channel();
        let count = replies.len();
        let replies = Arc::new(Mutex::new(replies.into_iter()));
        let app = Router::new().fallback(
            move |uri: Uri, headers: HeaderMap, body: Bytes| async move {
                sender.send((uri, headers, body)).unwrap();
                replies
                    .lock()
                    .unwrap()
                    .next()
                    .unwrap_or_else(|| StatusCode::BAD_REQUEST.into_response())
            },
        );
        tokio::select! {
            _ = axum::serve(listener, app) => panic!("plan server stopped"),
            result = assistant.prompt("Review private-order-42") => result.unwrap(),
        }
        assert_failure(&events, expected);
        let bodies: Vec<_> = requests
            .try_iter()
            .map(|(uri, headers, body)| {
                assert_eq!(uri.path(), "/responses");
                assert_eq!(headers[header::AUTHORIZATION], "Bearer private-access");
                body
            })
            .collect();
        assert_eq!(bodies.len(), count);
        bodies
    }

    fn stream_event(event: Value) -> Response {
        Response::new(axum::body::Body::from(format!("data: {event}\n\n")))
    }

    fn usage_limit() -> Value {
        json!({
            "code": "subscription_sharing_usage_limit_exceeded",
            "message": "private-access"
        })
    }

    struct DiagnosticLog;

    impl log::Log for DiagnosticLog {
        fn enabled(&self, _: &log::Metadata<'_>) -> bool {
            true
        }

        fn log(&self, record: &log::Record<'_>) {
            eprintln!("{}", record.args());
        }

        fn flush(&self) {}
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn plan_prompt_reports_safe_diagnostics_for_html_and_streamed_limits() {
        let child = "TALKSIFY_PLAN_DIAGNOSTICS_CHILD";
        if std::env::var_os(child).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--nocapture",
                    "plan_prompt_reports_safe_diagnostics_for_html_and_streamed_limits",
                ])
                .env(child, "1")
                .output()
                .unwrap();
            let logs = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{logs}");
            assert!(
                logs.lines().any(|line| {
                    line.contains("request_id=req_html")
                        && line.contains("cause=invalid_content_type")
                        && line.contains("status=200")
                }),
                "{logs}"
            );
            assert!(
                logs.lines().any(|line| {
                    line.contains("request_id=req_limit")
                        && line.contains("code=subscription_sharing_usage_limit_exceeded")
                }),
                "{logs}"
            );
            assert!(!logs.contains("private-"), "{logs}");
            return;
        }

        log::set_logger(&DiagnosticLog).unwrap();
        log::set_max_level(log::LevelFilter::Info);
        let html = (
            [
                ("content-type", "text/html"),
                ("x-request-id", "req_html"),
                ("set-cookie", "session=private-cookie"),
            ],
            "<html>private-body</html>",
        )
            .into_response();
        failed_prompt(vec![html], "unexpected response type").await;

        let mut failed = stream_event(json!({
            "type": "response.failed",
            "response": {"status": "failed", "error": usage_limit()}
        }));
        failed
            .headers_mut()
            .insert("x-request-id", "req_limit".parse().unwrap());
        failed_prompt(vec![failed], "Manage usage").await;
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn plan_prompt_reports_a_stream_cut_short_after_a_delta() {
        let delta = stream_event(json!({
            "type": "response.output_text.delta",
            "sequence_number": 1,
            "item_id": "msg_order",
            "output_index": 0,
            "content_index": 0,
            "delta": "private-partial"
        }));
        failed_prompt(vec![delta], "stream was interrupted before completion").await;
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn incomplete_plan_response_fails_without_running_tools_or_repairing_output() {
        let incomplete = stream_event(json!({
            "type": "response.incomplete",
            "sequence_number": 12,
            "response": {
                "id": "resp_order", "object": "response", "model": "plan-model",
                "status": "incomplete", "incomplete_details": {"reason": "max_output_tokens"},
                "output": [{
                    "type": "message", "id": "msg_order", "role": "assistant", "status": "completed",
                    "content": [{"type": "output_text", "text": "Checking private-order-42", "annotations": []}]
                }, {
                    "type": "function_call", "name": "url_summarizer", "namespace": "talksify",
                    "id": "fc_summary", "call_id": "call_summary", "status": "incomplete",
                    "arguments": json!({
                        "urls": ["http://127.0.0.1:0/private-order-42"],
                        "scope": "Delivery charges"
                    }).to_string()
                }]
            }
        }));
        failed_prompt(vec![incomplete], "incomplete response").await;
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn summary_uses_the_plan_without_inheriting_effort_and_stops_on_a_limit() {
        let page = "http://127.0.0.1:0/order-fees";
        let queued = "http://127.0.0.1:0/shipping-rates";
        let call = stream_event(json!({
            "type": "response.completed",
            "response": {
                "id": "resp_order", "object": "response", "model": "plan-model", "status": "completed",
                "output": [{
                    "type": "function_call", "name": "url_summarizer", "namespace": "talksify",
                    "id": "fc_summary", "call_id": "call_summary", "status": "completed",
                    "arguments": json!({
                        "urls": [page, queued],
                        "scope": "Delivery charges"
                    }).to_string()
                }, {
                    "type": "function_call", "name": "url_summarizer", "namespace": "talksify",
                    "id": "fc_returns", "call_id": "call_returns", "status": "completed",
                    "arguments": json!({
                        "urls": ["http://127.0.0.1:0/returns"],
                        "scope": "Return policy"
                    }).to_string()
                }]
            }
        }));
        let limited = (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::CONTENT_TYPE, "application/json")],
            json!({"error": usage_limit()}).to_string(),
        )
            .into_response();
        let requests = failed_prompt(vec![call, limited], "Manage usage").await;
        let summary: Value = serde_json::from_slice(&requests[1]).unwrap();
        let input = summary["input"].to_string();
        assert!(input.contains(page));
        assert!(!input.contains(queued));
        assert_eq!(summary["model"], "plan-model");
        assert_eq!(summary["stream"], true);
        assert_eq!(summary["store"], false);
        assert_ne!(summary["reasoning"]["effort"], "high");
    }

    #[tokio::test]
    #[ignore = "requires unlocked macOS login keychain"]
    async fn plan_redirect_fails_without_forwarding_the_bearer_token() {
        let redirect = (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, "/private-destination")],
            "private-access",
        )
            .into_response();
        failed_prompt(vec![redirect], "OpenAI").await;
    }
}
