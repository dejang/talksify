#[cfg(test)]
pub(crate) mod dictation {
    use std::{
        cell::Cell,
        collections::{HashSet, VecDeque},
        path::PathBuf,
        sync::{Arc, Mutex, MutexGuard},
        time::Duration,
    };

    use crate::common::{MockReply, spawn_mock_server};
    use serde_json::Value;
    use talksify_core::{TranscriberError, Transcript};
    use talksify_lib::{
        app::{SpeechInput, Talksify, TextOutput},
        events::{AppEmitter, AppPayload, Event},
        inject::InjectError,
        window_system::{AppWindow, AppWindowError, AppWindows},
    };
    use tauri::{AppHandle, Listener, test::MockRuntime};
    use tokio::{sync::Notify, task::JoinHandle};

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Failure {
        CaptureInit,
        Transcription,
        Injection,
        ChatOpen,
    }

    pub(crate) struct FakeWindows {
        open: HashSet<AppWindow>,
        app: AppHandle<MockRuntime>,
        chat_error: Option<AppWindowError>,
    }

    impl AppWindows for FakeWindows {
        fn open(&mut self, window: &AppWindow) -> Result<(), AppWindowError> {
            if window == &AppWindow::Assistant
                && let Some(error) = self.chat_error.take()
            {
                return Err(error);
            }
            self.open.insert(window.clone());
            Ok(())
        }

        fn show(&self, window: &AppWindow) -> Result<(), AppWindowError> {
            if !self.is_open(window) {
                return Err(AppWindowError::RuntimeError(format!("{window} is closed")));
            }
            Ok(())
        }

        fn animate_assistant_window(&self) -> Result<(), AppWindowError> {
            self.show(&AppWindow::Assistant)?;
            self.app.emit_app(AppPayload::AssistantWindowExpanded);
            Ok(())
        }

        fn close(&mut self, window: &AppWindow) -> Result<(), AppWindowError> {
            self.open.remove(window);
            Ok(())
        }

        fn is_open(&self, window: &AppWindow) -> bool {
            self.open.contains(window)
        }
    }

    pub(crate) struct FakeSpeech {
        transcribing: bool,
        recordings: Arc<Mutex<Vec<PathBuf>>>,
        transcripts: VecDeque<String>,
        pending_error: Option<TranscriberError>,
    }

    impl SpeechInput for FakeSpeech {
        fn start_transcribing(
            &mut self,
            recording_destination: Option<PathBuf>,
        ) -> Result<(), TranscriberError> {
            if let Some(error) = self
                .pending_error
                .take_if(|error| matches!(error, TranscriberError::Init(_)))
            {
                return Err(error);
            }
            self.transcribing = true;
            if let Some(destination) = recording_destination {
                self.recordings
                    .lock()
                    .expect("recordings")
                    .push(destination);
            }
            Ok(())
        }

        fn stop_transcribing(&mut self) -> Result<Transcript, TranscriberError> {
            if !self.transcribing {
                return Err(TranscriberError::NotRunning);
            }
            self.transcribing = false;
            let text = self.transcripts.pop_front().unwrap_or_default();
            if let Some(error) = self.pending_error.take() {
                return Err(error);
            }
            Ok(Transcript {
                raw: text.clone(),
                cleaned: text,
            })
        }

        fn is_transcribing(&self) -> bool {
            self.transcribing
        }
    }

    pub(crate) struct FakeInjector {
        typed: Arc<Mutex<Vec<String>>>,
        error: Cell<Option<InjectError>>,
    }

    impl TextOutput for FakeInjector {
        fn type_text(&self, text: &str) -> Result<(), InjectError> {
            if let Some(error) = self.error.take() {
                return Err(error);
            }
            self.typed.lock().expect("typed").push(text.to_owned());
            Ok(())
        }
    }

    type TestTalksify = Talksify<MockRuntime, FakeWindows, FakeSpeech, FakeInjector>;

    pub(crate) struct TestHarness {
        _app: tauri::App<MockRuntime>,
        talksify: Mutex<TestTalksify>,
        window_system: Arc<Mutex<FakeWindows>>,
        injected: Arc<Mutex<Vec<String>>>,
        recordings: Arc<Mutex<Vec<PathBuf>>>,
        app_events: Arc<Mutex<Vec<Value>>>,
        assistant_events: Arc<Mutex<Vec<Value>>>,
        event_received: Arc<Notify>,
        base_url: String,
        requests: Arc<Mutex<Vec<Value>>>,
        server: JoinHandle<()>,
    }

    impl Drop for TestHarness {
        fn drop(&mut self) {
            self.server.abort();
        }
    }

    impl TestHarness {
        pub(crate) async fn new(
            transcripts: Vec<&str>,
            replies: Vec<MockReply>,
            failure: Option<Failure>,
        ) -> Self {
            let (base_url, requests, server) = spawn_mock_server(None, replies)
                .await
                .expect("spawn mock server");

            let app = tauri::test::mock_app();
            let app_events = Arc::new(Mutex::new(Vec::new()));
            let assistant_events = Arc::new(Mutex::new(Vec::new()));
            let event_received = Arc::new(Notify::new());
            let record = |events: &Arc<Mutex<Vec<Value>>>| {
                let received = Arc::clone(&event_received);
                let events = Arc::clone(events);
                move |ev: tauri::Event| {
                    let payload = serde_json::from_str(ev.payload()).expect("event JSON");
                    events.lock().expect("events").push(payload);
                    received.notify_one();
                }
            };
            app.listen(Event::App, record(&app_events));
            let config = AppWindow::Assistant.config();
            let asst_win = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)
                .expect("asst cfg")
                .build()
                .expect("asst win");
            asst_win.listen(Event::Assistant, record(&assistant_events));

            let window_system = Arc::new(Mutex::new(FakeWindows {
                open: HashSet::new(),
                app: app.handle().clone(),
                chat_error: matches!(failure, Some(Failure::ChatOpen))
                    .then(|| AppWindowError::RuntimeError("chat failed to open".into())),
            }));
            let recordings = Arc::new(Mutex::new(Vec::new()));
            let speech = FakeSpeech {
                transcribing: false,
                recordings: Arc::clone(&recordings),
                transcripts: transcripts.into_iter().map(str::to_owned).collect(),
                pending_error: match failure {
                    Some(Failure::CaptureInit) => {
                        Some(TranscriberError::Init("microphone unavailable".into()))
                    }
                    Some(Failure::Transcription) => {
                        Some(TranscriberError::Stop("transcription failed".into()))
                    }
                    _ => None,
                },
            };
            let injected = Arc::new(Mutex::new(Vec::new()));
            let injector = FakeInjector {
                typed: Arc::clone(&injected),
                error: Cell::new(
                    matches!(failure, Some(Failure::Injection))
                        .then(|| InjectError::Input("injection failed".into())),
                ),
            };
            let talksify = Talksify::with_deps(
                app.handle().clone(),
                Arc::clone(&window_system),
                (speech, injector),
                toml::from_str(&legacy_settings(&base_url)).expect("local settings"),
            )
            .expect("talksify");

            Self {
                _app: app,
                talksify: Mutex::new(talksify),
                window_system,
                injected,
                recordings,
                app_events,
                assistant_events,
                event_received,
                base_url,
                requests,
                server,
            }
        }

        pub(crate) fn app_events(&self) -> MutexGuard<'_, Vec<Value>> {
            self.app_events.lock().expect("app_events")
        }

        pub(crate) fn assistant_events(&self) -> MutexGuard<'_, Vec<Value>> {
            self.assistant_events.lock().expect("asst_events")
        }

        pub(crate) fn assert_displays(&self, text: &str) {
            let events = self.assistant_events();
            assert!(
                events.iter().any(|event| {
                    event["type"] == "assistant-message"
                        && event["data"]["createSurface"]["components"]
                            .as_array()
                            .is_some_and(|components| components.iter().any(|c| c["text"] == text))
                }),
                "missing displayed text {text:?} in {events:?}"
            );
        }

        pub(crate) fn is_open(&self, window: &AppWindow) -> bool {
            self.window_system.lock().expect("windows").is_open(window)
        }

        pub(crate) fn injected(&self) -> MutexGuard<'_, Vec<String>> {
            self.injected.lock().expect("injected")
        }

        pub(crate) fn recordings(&self) -> MutexGuard<'_, Vec<PathBuf>> {
            self.recordings.lock().expect("recordings")
        }

        pub(crate) fn app(&self) -> MutexGuard<'_, TestTalksify> {
            self.talksify.lock().expect("lock")
        }

        pub(crate) fn start_turn(&self) {
            let mut app = self.app();
            Talksify::start_dictation(&mut app).expect("start");
            Talksify::stop_assistant(&mut app).expect("stop assistant");
        }

        pub(crate) async fn complete_turn(&self, count: usize) {
            self.start_turn();
            self.wait_for_outcome(count).await;
        }

        pub(crate) async fn wait_for_outcome(&self, count: usize) {
            self.wait_for_event(&self.assistant_events, "assistant-outcome", count)
                .await;
            tokio::time::timeout(Duration::from_secs(5), async {
                while self.app().is_assistant_busy() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("assistant still busy after outcome");
        }

        pub(crate) async fn wait_for_expansion(&self) {
            self.wait_for_event(&self.app_events, "assistant-window-expanded", 1)
                .await;
        }

        pub(crate) fn base_url(&self) -> &str {
            &self.base_url
        }

        pub(crate) fn requests(&self) -> MutexGuard<'_, Vec<Value>> {
            self.requests.lock().expect("requests")
        }

        pub(crate) async fn wait_for_thinking(&self) {
            self.wait_for_event(&self.assistant_events, "assistant-thinking", 1)
                .await;
        }

        async fn wait_for_event(&self, events: &Mutex<Vec<Value>>, event_type: &str, count: usize) {
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if let Some(event) = events
                        .lock()
                        .expect("events")
                        .iter()
                        .filter(|ev| ev["type"] == event_type)
                        .nth(count - 1)
                    {
                        if event_type == "assistant-outcome" {
                            assert_eq!(event["data"]["status"], "completed", "{event}");
                        }
                        return;
                    }
                    self.event_received.notified().await;
                }
            })
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "timed out waiting for {count} `{event_type}`; got {:?}",
                    events.lock().expect("events")
                )
            });
        }
    }

    pub(crate) fn legacy_settings(url: &str) -> String {
        format!(
            "base_url = '{url}'\nmodel = 'test-model'\nparallelism = 1\nmax_repair_attempts = 0\n"
        )
    }
}
