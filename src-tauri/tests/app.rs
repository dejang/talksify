mod common;
#[path = "app/harness.rs"]
mod harness;

#[cfg(test)]
mod app_integration {
    use std::{fs, path::PathBuf, sync::Arc};

    use super::{
        common::{MockReply, spawn_mock_server},
        harness::dictation::{Failure, TestHarness, legacy_settings},
    };
    use serde_json::{Value, json};
    use talksify_core::TranscriberError;
    use talksify_lib::{
        app::{AppError, Talksify},
        assistant::{AssistantOptions, ThinkingLevel},
        config::AssistantSettings,
        inject::InjectError,
        provider::{AssistantProvider, ProviderSettings},
        window_system::{AppWindow, AppWindowError},
    };
    use tokio::sync::Notify;

    fn settings_path() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "talksify-settings-{}-{:?}.toml",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::File::create_new(&path).expect("create isolated settings file");
        path
    }

    fn revised_settings(base_url: &str) -> AssistantSettings {
        AssistantSettings {
            connection: ProviderSettings {
                base_url: Some(base_url.into()),
                model: Some("new-model".into()),
                ..ProviderSettings::default()
            },
            options: AssistantOptions {
                parallelism: std::num::NonZeroUsize::new(4).unwrap(),
                max_repair_attempts: 1,
                thinking_level: ThinkingLevel::Off,
            },
        }
    }

    fn surface(surface_id: &str, root: Value) -> String {
        let envelope = json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": surface_id,
                "catalogId": "https://talksify.app/a2ui/v1_0/catalog.json",
                "components": [root]
            }
        });
        format!("{envelope}\n")
    }

    fn surface_reply(surface_id: &str, text: &str, gate: Option<Arc<Notify>>) -> MockReply {
        let root = json!({ "id": "root", "component": "Text", "text": text });
        MockReply::message(surface(surface_id, root), gate)
    }

    fn input_texts<'a>(request: &'a Value, role: &'a str) -> impl Iterator<Item = &'a str> {
        request["input"]
            .as_array()
            .expect("model input")
            .iter()
            .filter(move |message| message["role"] == role)
            .flat_map(|message| message["content"].as_array().expect("message content"))
            .filter_map(|part| part["text"].as_str())
    }

    #[tokio::test]
    async fn idle_stop_assistant_returns_error_without_side_effects() {
        let h = TestHarness::new(vec![], vec![], None).await;
        let mut app = h.app();
        assert!(!app.is_busy());
        assert!(app.stop_assistant().is_err());
        assert!(h.app_events().is_empty());
        assert!(h.assistant_events().is_empty());
        assert!(!h.is_open(&AppWindow::Dictation));
        assert!(!h.is_open(&AppWindow::Assistant));
        assert!(h.injected().is_empty());
    }

    #[tokio::test]
    async fn dictation_end_injects_text_without_opening_assistant() {
        let h = TestHarness::new(vec!["hello world"], vec![], None).await;
        {
            let mut app = h.app();
            app.start_dictation().expect("start");
            app.stop_dictation().expect("stop");
        }
        assert!(h.is_open(&AppWindow::Dictation));
        assert!(!h.is_open(&AppWindow::Assistant));
        assert!(h.assistant_events().is_empty());
        for kind in [
            "dictation-started",
            "dictation-transcribing",
            "dictation-stopped",
        ] {
            assert!(
                h.app_events().iter().any(|event| event["type"] == kind),
                "{kind}"
            );
        }
        assert_eq!(h.injected().as_slice(), ["hello world"]);
    }

    #[tokio::test]
    async fn saving_recordings_is_opt_in_for_each_app_and_capture() {
        let transcripts = [
            "private note",
            "first saved note",
            "second saved note",
            "private again",
        ];
        let h = TestHarness::new(transcripts.to_vec(), vec![], None).await;
        let dictate = |h: &TestHarness| {
            let mut app = h.app();
            app.start_dictation().expect("start dictation");
            app.stop_dictation().expect("finish dictation");
        };
        dictate(&h);
        assert!(h.recordings().is_empty());

        assert!(h.app().toggle_save_recordings());
        dictate(&h);
        assert_eq!(h.recordings().len(), 1);

        let fresh = TestHarness::new(vec!["private in a new app"], vec![], None).await;
        dictate(&fresh);
        assert!(fresh.recordings().is_empty());
        assert_eq!(fresh.injected().as_slice(), ["private in a new app"]);

        {
            let mut app = h.app();
            app.start_dictation()
                .expect("start before disabling saving");
            assert!(!app.toggle_save_recordings());
            app.stop_dictation().expect("finish in-progress recording");
        }
        let folder = dirs::config_dir()
            .expect("configuration directory")
            .join("talksify")
            .join("recordings");
        {
            let recordings = h.recordings();
            assert_eq!(recordings.len(), 2);
            assert_ne!(recordings[0], recordings[1]);
            for path in recordings.iter() {
                assert_eq!(path.parent(), Some(folder.as_path()));
                assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("wav"));
            }
        }

        dictate(&h);
        assert_eq!(h.recordings().len(), 2);
        assert_eq!(h.injected().as_slice(), transcripts);
    }

    fn assert_dismissed_without_turn(h: &TestHarness, since: usize) {
        let events = h.app_events();
        let recording = &events[since..];
        assert!(
            recording.iter().any(|e| e["type"] == "dictation-stopped"),
            "{recording:?}"
        );
        assert!(
            !recording.iter().any(|e| e["type"] == "assistant-started"),
            "{recording:?}"
        );
    }

    #[tokio::test]
    async fn capture_init_failure_leaves_dictation_idle_and_allows_a_fresh_recording() {
        let h = TestHarness::new(vec!["fresh recording"], vec![], Some(Failure::CaptureInit)).await;
        assert!(matches!(
            h.app().start_dictation(),
            Err(AppError::Transcriber(TranscriberError::Init(_)))
        ));
        assert!(!h.app().is_busy());
        assert!(!h.is_open(&AppWindow::Dictation));
        assert!(
            !h.app_events()
                .iter()
                .any(|e| e["type"] == "dictation-started")
        );

        h.app().start_dictation().expect("retry");
        h.app().stop_dictation().expect("deliver retry");
        assert_eq!(h.injected().as_slice(), ["fresh recording"]);
    }

    #[tokio::test]
    async fn failed_dictation_dismisses_the_overlay_and_allows_a_fresh_recording() {
        for failure in [
            Failure::Transcription,
            Failure::Injection,
            Failure::ChatOpen,
        ] {
            let chat = matches!(failure, Failure::ChatOpen);
            let replies = if chat {
                vec![surface_reply("retry", "Received.", None)]
            } else {
                vec![]
            };
            let transcripts = vec!["discard this", "fresh recording"];
            let h = TestHarness::new(transcripts, replies, Some(failure)).await;
            h.app().start_dictation().expect("start");
            let error = if chat {
                h.app().stop_assistant()
            } else {
                h.app().stop_dictation()
            }
            .expect_err("recording should fail");
            let expected_error = match failure {
                Failure::CaptureInit => {
                    matches!(error, AppError::Transcriber(TranscriberError::Init(_)))
                }
                Failure::Transcription => {
                    matches!(error, AppError::Transcriber(TranscriberError::Stop(_)))
                }
                Failure::Injection => {
                    matches!(error, AppError::TextInjector(InjectError::Input(_)))
                }
                Failure::ChatOpen => {
                    matches!(error, AppError::AppWindow(AppWindowError::RuntimeError(_)))
                }
            };
            assert!(expected_error, "{failure:?}: {error:?}");
            assert_dismissed_without_turn(&h, 0);
            assert!(h.injected().is_empty());
            assert!(h.requests().is_empty());
            assert!(h.assistant_events().is_empty());
            assert!(!h.is_open(&AppWindow::Assistant));

            if chat {
                h.complete_turn(1).await;
                h.assert_displays("Received.");
                assert!(h.is_open(&AppWindow::Assistant));
                assert!(h.injected().is_empty());
                let requests = h.requests();
                assert_eq!(requests.len(), 1);
                assert!(input_texts(&requests[0], "user").eq(["fresh recording"]));
            } else {
                let since = h.app_events().len();
                h.app().start_dictation().expect("retry");
                h.app().stop_dictation().expect("deliver retry");
                assert_dismissed_without_turn(&h, since);
                assert_eq!(h.injected().as_slice(), ["fresh recording"]);
                assert!(h.requests().is_empty());
            }
        }
    }

    #[tokio::test]
    async fn pending_turn_rejects_another_request_but_ignores_blank_dictation() {
        let gate = Arc::new(Notify::new());
        let reply = surface_reply("original", "Original answer.", Some(Arc::clone(&gate)));
        let transcripts = vec!["original request", "another request", " \t\n"];
        let h = TestHarness::new(transcripts, vec![reply], None).await;
        h.start_turn();
        h.wait_for_thinking().await;

        for expected_busy in [true, false] {
            let app_since = h.app_events().len();
            let assistant_since = h.assistant_events().len();
            h.app().start_dictation().expect("start another recording");
            h.app().stop_assistant().expect("end recording");
            assert_dismissed_without_turn(&h, app_since);
            let events = h.assistant_events();
            let busy = events[assistant_since..]
                .iter()
                .any(|e| e["type"] == "assistant-busy");
            assert_eq!(busy, expected_busy);
        }

        gate.notify_one();
        h.wait_for_outcome(1).await;
        h.assert_displays("Original answer.");
        assert!(h.injected().is_empty());
        let requests = h.requests();
        assert_eq!(requests.len(), 1);
        assert!(input_texts(&requests[0], "user").eq(["original request"]));
    }

    #[tokio::test]
    async fn dictated_answer_reveals_the_assistant_before_stream_completion() {
        let finish = Arc::new(Notify::new());
        let mut reply = surface_reply("summary", "Here is your summary.", None);
        reply.finish = Some(Arc::clone(&finish));
        let h = TestHarness::new(vec!["summarize report"], vec![reply], None).await;
        h.start_turn();
        h.wait_for_expansion().await;
        assert!(h.is_open(&AppWindow::Assistant));
        assert!(h.injected().is_empty());
        assert!(
            h.app_events()
                .contains(&json!({ "type": "assistant-started", "data": "summarize report" }))
        );
        h.assert_displays("Here is your summary.");
        assert!(
            !h.assistant_events()
                .iter()
                .any(|event| event["type"] == "assistant-outcome")
        );
        finish.notify_one();
        h.wait_for_outcome(1).await;
    }

    #[tokio::test]
    async fn dictation_finishes_while_assistant_still_running() {
        let gate = Arc::new(Notify::new());
        let h = TestHarness::new(
            vec!["background task", "quick note"],
            vec![surface_reply("surf_1", "Done.", Some(Arc::clone(&gate)))],
            None,
        )
        .await;
        h.start_turn();
        h.wait_for_thinking().await;
        h.app().start_dictation().expect("start 2");
        h.app().stop_dictation().expect("stop 2");
        assert_eq!(h.injected().as_slice(), ["quick note"]);
        assert!(
            h.app_events()
                .contains(&json!({ "type": "dictation-stopped" }))
        );
        assert!(
            !h.app_events()
                .contains(&json!({ "type": "assistant-window-expanded" }))
        );
        gate.notify_one();
        h.wait_for_outcome(1).await;
        h.wait_for_expansion().await;
        h.assert_displays("Done.");
    }

    #[tokio::test]
    async fn assistant_finishes_while_dictation_is_active() {
        let gate = Arc::new(Notify::new());
        let h = TestHarness::new(
            vec!["background task", "after note"],
            vec![surface_reply("surf_1", "Ready.", Some(Arc::clone(&gate)))],
            None,
        )
        .await;
        h.start_turn();
        h.wait_for_thinking().await;
        h.app().start_dictation().expect("start 2");
        gate.notify_one();
        h.wait_for_outcome(1).await;
        h.wait_for_expansion().await;
        h.assert_displays("Ready.");
        assert!(h.app().is_busy());
        h.app().stop_dictation().expect("stop 2");
        assert_eq!(h.injected().as_slice(), ["after note"]);
        assert!(
            h.app_events()
                .contains(&json!({ "type": "dictation-stopped" }))
        );
    }

    #[tokio::test]
    async fn follow_up_dictation_into_visible_assistant_runs_second_turn() {
        let h = TestHarness::new(
            vec!["first prompt", "follow up"],
            vec![
                surface_reply("surf_1", "First answer.", None),
                surface_reply("surf_2", "Second answer.", None),
            ],
            None,
        )
        .await;
        h.complete_turn(1).await;
        h.wait_for_expansion().await;
        h.assert_displays("First answer.");
        h.complete_turn(2).await;
        h.assert_displays("Second answer.");
        assert!(
            h.app_events()
                .contains(&json!({ "type": "assistant-started", "data": "follow up" }))
        );
        let requests = h.requests();
        assert!(input_texts(&requests[1], "user").any(|text| text == "first prompt"));
        assert!(input_texts(&requests[1], "assistant").any(|text| text.contains("First answer.")));
        assert!(input_texts(&requests[1], "user").any(|text| text == "follow up"));
    }

    #[tokio::test]
    async fn changing_provider_or_endpoint_requires_closing_chat_and_keeps_history_private() {
        let (url, requests, server) =
            spawn_mock_server(None, vec![surface_reply("new", "Fresh reply.", None)])
                .await
                .expect("spawn new server");
        for provider in [AssistantProvider::OpenAI, AssistantProvider::Local] {
            let h = TestHarness::new(
                vec!["confidential prompt", "fresh prompt"],
                vec![surface_reply("old", "Confidential reply.", None)],
                None,
            )
            .await;
            let path = settings_path();
            let original = legacy_settings(h.base_url());
            fs::write(&path, &original).unwrap();
            h.complete_turn(1).await;
            assert_eq!(h.requests()[0]["model"], "test-model");
            h.assert_displays("Confidential reply.");

            let previous: AssistantSettings = toml::from_str(&original).unwrap();
            let next = match provider {
                AssistantProvider::OpenAI => {
                    let mut settings = previous.clone();
                    settings.connection.provider = provider;
                    settings.connection.openai_model = Some("gpt-5.2".into());
                    settings
                }
                AssistantProvider::Local => revised_settings(&url),
            };
            let save = || h.app().save_assistant_settings(next.clone(), &path);
            assert!(save().is_err());
            assert_eq!(h.app().config().assistant(), &previous);
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
            h.app().close_window(&AppWindow::Assistant).unwrap();
            save().expect("save after closing chat");
            let saved = fs::read_to_string(&path).unwrap();
            assert_eq!(toml::from_str::<AssistantSettings>(&saved).unwrap(), next);
            fs::remove_file(path).unwrap();
            assert_eq!(h.app().config().assistant(), &next);

            if provider == AssistantProvider::Local {
                h.complete_turn(2).await;
                let requests = requests.lock().expect("requests");
                let request = requests.first().expect("request to new server");
                assert_eq!(request["model"], "new-model");
                let input = request["input"].to_string();
                assert!(input.contains("fresh prompt"));
                assert!(!input.contains("confidential prompt"));
                assert!(!input.contains("Confidential reply."));
            }
        }
        server.abort();
    }

    #[tokio::test]
    async fn changing_models_waits_for_the_running_turn_and_keeps_chat_history() {
        let gate = Arc::new(Notify::new());
        let h = TestHarness::new(
            vec!["original question", "follow-up question"],
            vec![
                surface_reply("first", "Original answer.", Some(Arc::clone(&gate))),
                surface_reply("second", "Follow-up answer.", None),
            ],
            None,
        )
        .await;
        let path = settings_path();
        let previous: AssistantSettings = toml::from_str(&legacy_settings(h.base_url())).unwrap();
        h.start_turn();
        h.wait_for_thinking().await;
        let next = revised_settings(h.base_url());
        let rejected = h.app().save_assistant_settings(next.clone(), &path);
        assert!(rejected.is_err());
        assert_eq!(h.app().config().assistant(), &previous);
        gate.notify_one();
        h.wait_for_outcome(1).await;
        h.app()
            .save_assistant_settings(next.clone(), &path)
            .expect("save with chat still open");
        fs::remove_file(path).expect("remove settings");
        assert_eq!(h.app().config().assistant(), &next);
        h.complete_turn(2).await;
        let requests = h.requests();
        assert_eq!(requests[0]["model"], "test-model");
        assert_eq!(requests[1]["model"], "new-model");
        assert_eq!(requests[0]["reasoning"]["effort"], "low");
        assert_eq!(requests[1]["reasoning"]["effort"], "none");
        assert!(input_texts(&requests[1], "user").any(|text| text == "original question"));
        assert!(
            input_texts(&requests[1], "assistant").any(|text| text.contains("Original answer."))
        );
        assert!(input_texts(&requests[1], "user").any(|text| text == "follow-up question"));
    }

    #[tokio::test]
    async fn failed_settings_write_keeps_previous_model_for_the_next_turn() {
        let h = TestHarness::new(
            vec!["check my model"],
            vec![surface_reply("result", "Checked.", None)],
            None,
        )
        .await;
        let file = settings_path();
        let invalid_path = file.join("config.toml");
        let previous = h.app().config().assistant().clone();
        let next = revised_settings(h.base_url());
        let result = h.app().save_assistant_settings(next, &invalid_path);
        fs::remove_file(file).expect("remove settings");
        assert!(result.is_err());
        assert_eq!(h.app().config().assistant(), &previous);
        h.complete_turn(1).await;
        let requests = h.requests();
        assert_eq!(requests[0]["model"], "test-model");
        assert_eq!(requests[0]["reasoning"]["effort"], "low");
    }

    #[tokio::test]
    async fn only_valid_renderer_actions_continue_the_dictated_conversation() {
        let approval = surface(
            "approval",
            json!({
                "id": "root", "component": "Button", "label": "Approve order 42",
                "action": { "event": { "name": "approve_order" } }
            }),
        );
        let h = TestHarness::new(
            vec!["review my order"],
            vec![
                MockReply::message(approval, None),
                surface_reply("result", "Order approved.", None),
            ],
            None,
        )
        .await;
        h.complete_turn(1).await;
        let action = json!({
            "version": "1.0",
            "action": {
                "name": "approve_order",
                "surfaceId": "approval",
                "sourceComponentId": "root",
                "timestamp": "2026-12-10T00:00:00Z",
                "context": { "order_id": "order-42" }
            }
        });
        {
            let mut app = h.app();
            for ignored in [
                "{not json",
                r#"{"version":"1.0","action":{}}"#,
                r#"{"version":"1.0","error":{"code":"render_failed","message":"component crashed","surfaceId":"approval"}}"#,
            ] {
                Talksify::handle_assistant_action(&mut app, ignored.into());
            }
            Talksify::handle_assistant_action(&mut app, action.to_string());
        }
        h.wait_for_outcome(2).await;
        h.assert_displays("Order approved.");
        let requests = h.requests();
        assert_eq!(requests.len(), 2);
        let request = &requests[1];
        assert!(input_texts(request, "user").any(|text| text == "review my order"));
        assert!(input_texts(request, "assistant").any(|text| text.contains("Approve order 42")));
        let submitted = input_texts(request, "user")
            .find_map(|text| serde_json::from_str::<Value>(text).ok())
            .expect("renderer action sent to model");
        assert_eq!(submitted["action"]["name"], "approve_order");
        assert_eq!(
            submitted["action"]["context"],
            json!({ "order_id": "order-42" })
        );
    }
}
