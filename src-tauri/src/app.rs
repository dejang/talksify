use std::{
    error::Error,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
};

use talksify_core::{Transcriber, TranscriberError, Transcript};
use tauri::{
    AppHandle, Emitter, Manager, Runtime,
    async_runtime::{JoinHandle, Mutex as AsyncMutex},
};
use thiserror::Error;

use crate::{
    assistant::{Assistant, AssistantError},
    config::{AssistantSettings, Config, config_path},
    events::{AppEmitter, AppPayload, AssistantPayload, Event},
    inject::{InjectError, TextInjector},
    theme::Theme,
    window_system::{AppWindow, AppWindowError, AppWindows, WindowSystem},
};

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Transcriber error: {0}")]
    Transcriber(#[from] TranscriberError),
    #[error("Windowing error: {0}")]
    AppWindow(#[from] AppWindowError),
    #[error("Text Injector error: {0}")]
    TextInjector(#[from] InjectError),
    #[error("Assistant Error: {0}")]
    Assistant(#[from] AssistantError),
    #[error("Mutex lock error: {0}")]
    Lock(String),
}

impl<T> From<std::sync::PoisonError<T>> for AppError {
    fn from(err: std::sync::PoisonError<T>) -> Self {
        AppError::Lock(err.to_string())
    }
}

impl<R: Runtime> AppEmitter for AppHandle<R> {
    fn emit_app(&self, payload: AppPayload) {
        if let Err(err) = self.emit(Event::App.into(), payload) {
            log::error!("Error emitting app event: {err}");
        }
    }

    fn emit_assistant(&self, payload: AssistantPayload) {
        let result = match &payload {
            AssistantPayload::Message(_) => self.emit_to(
                AppWindow::Assistant.to_string(),
                Event::Assistant.into(),
                payload,
            ),
            _ => self.emit(Event::Assistant.into(), payload),
        };
        if let Err(err) = result {
            log::error!("Error emitting assistant event: {err}");
        }
    }
}

pub trait SpeechInput: Send {
    fn start_transcribing(
        &mut self,
        save_audio_to: Option<PathBuf>,
    ) -> Result<(), TranscriberError>;
    fn stop_transcribing(&mut self) -> Result<Transcript, TranscriberError>;
    fn is_transcribing(&self) -> bool;
}

impl SpeechInput for Transcriber {
    fn start_transcribing(
        &mut self,
        save_audio_to: Option<PathBuf>,
    ) -> Result<(), TranscriberError> {
        self.start_transcribing(save_audio_to)
    }

    fn stop_transcribing(&mut self) -> Result<Transcript, TranscriberError> {
        self.stop_transcribing()
    }

    fn is_transcribing(&self) -> bool {
        self.is_transcribing()
    }
}

pub trait TextOutput: Send {
    fn type_text(&self, text: &str) -> Result<(), InjectError>;
}

impl TextOutput for TextInjector {
    fn type_text(&self, text: &str) -> Result<(), InjectError> {
        self.type_text(text)
    }
}

#[repr(u8)]
enum ResponseAction {
    None,
    ShowAssistant,
    DismissHud,
}

fn present_response(app: &impl AppEmitter, windows: &Mutex<impl AppWindows>, pending: &AtomicU8) {
    let action = pending.swap(ResponseAction::None as u8, Ordering::Relaxed);
    if action == ResponseAction::ShowAssistant as u8 {
        if let Ok(ws) = windows.lock() {
            let _ = ws.animate_assistant_window();
        }
    } else if action == ResponseAction::DismissHud as u8 {
        app.emit_app(AppPayload::AssistantWindowExpanded);
    }
}

pub struct Talksify<
    R: Runtime,
    W: AppWindows + 'static = WindowSystem<R>,
    S: SpeechInput + 'static = Transcriber,
    I: TextOutput + 'static = TextInjector,
> {
    app_handle: AppHandle<R>,
    config: Config,
    window_system: Arc<Mutex<W>>,
    transcriber: S,
    recordings_dir: Option<PathBuf>,
    text_injector: I,
    assistant: Arc<AsyncMutex<Assistant>>,
    active_turn: Option<JoinHandle<()>>,
    // Only the first response should dismiss the HUD. Raise Chat only if this request
    // opened it, so follow-ups leave a minimized or background window alone.
    pending_response_action: Arc<AtomicU8>,
}

impl<R: Runtime> Talksify<R> {
    pub(crate) fn new(
        app_handle: &AppHandle<R>,
        window_system: Arc<Mutex<WindowSystem<R>>>,
        config: Config,
    ) -> Result<Self, Box<dyn Error>> {
        let text_injector = TextInjector::new();
        if !text_injector.request_accessibility() {
            log::warn!("waiting for user to grant accessibility permission");
        }

        let mut model_dir = app_handle
            .path()
            .resource_dir()
            .map_err(|e| format!("resource dir: {e}"))?;
        model_dir.push("models");
        let level_handle = app_handle.clone();
        let transcriber = Transcriber::with_default(
            &model_dir,
            config.audio_device().map(str::to_owned),
            Arc::new(move |level: f32| {
                let _ = level_handle.emit(Event::AudioLevel.into(), level);
            }),
        )?;

        Ok(Self::with_deps(
            app_handle.clone(),
            window_system,
            (transcriber, text_injector),
            config,
        )?)
    }

    pub(crate) fn set_theme(&mut self, theme: Theme) -> Result<(), Box<dyn Error>> {
        let path = config_path().ok_or("No configuration directory is available.")?;
        let mut windows = self.window_system.lock().map_err(AppError::from)?;
        self.config.set_theme(&path, theme)?;
        windows.set_theme(theme)?;
        Ok(())
    }
}

impl<R: Runtime, W: AppWindows + 'static, S: SpeechInput + 'static, I: TextOutput + 'static>
    Talksify<R, W, S, I>
{
    pub fn with_deps(
        app_handle: AppHandle<R>,
        window_system: Arc<Mutex<W>>,
        dictation: (S, I),
        config: Config,
    ) -> Result<Self, AppError> {
        let (transcriber, text_injector) = dictation;
        let settings = config.assistant();
        let assistant_handle = app_handle.clone();
        let assistant_ws = window_system.clone();
        let pending_response_action = Arc::new(AtomicU8::new(ResponseAction::None as u8));
        let pending = pending_response_action.clone();
        let assistant = Assistant::new(
            settings
                .connection
                .configure(&app_handle.config().identifier),
            settings.options,
            Arc::new(move |payload| {
                let is_message = matches!(payload, AssistantPayload::Message(_));
                assistant_handle.emit_assistant(payload);
                if is_message {
                    present_response(&assistant_handle, &assistant_ws, &pending);
                }
            }),
        )?;
        Ok(Self {
            app_handle,
            config,
            window_system,
            transcriber,
            recordings_dir: None,
            text_injector,
            assistant: Arc::new(AsyncMutex::new(assistant)),
            active_turn: None,
            pending_response_action,
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn save_assistant_settings(
        &mut self,
        settings: AssistantSettings,
        path: &std::path::Path,
    ) -> Result<(), Box<dyn Error>> {
        let busy = "Wait for the current request to finish, then save again.";
        if self.is_assistant_busy() {
            return Err(busy.into());
        }
        let windows = self.window_system.lock().map_err(AppError::from)?;
        let mut assistant = self.assistant.try_lock().map_err(|_| busy)?;
        if self
            .config
            .assistant()
            .connection
            .changes_destination(&settings.connection)
            && windows.is_open(&AppWindow::Assistant)
        {
            return Err("Close Chat before changing the provider or endpoint.".into());
        }
        self.config.set_assistant(path, &settings)?;
        let saved = self.config.assistant();
        assistant.reconfigure(saved.options, |provider| {
            provider.reconfigure(&saved.connection, &self.app_handle.config().identifier)
        });
        Ok(())
    }

    pub fn is_busy(&self) -> bool {
        self.transcriber.is_transcribing()
    }

    pub fn is_assistant_busy(&self) -> bool {
        self.active_turn
            .as_ref()
            .is_some_and(|handle| !handle.inner().is_finished())
    }

    pub fn toggle_save_recordings(&mut self) -> bool {
        if self.recordings_dir.take().is_some() {
            return false;
        }
        let Some(dir) = crate::storage_dir() else {
            log::error!("Cannot save recordings: no application storage directory");
            return false;
        };
        self.recordings_dir = Some(dir.join("recordings"));
        true
    }

    pub fn start_dictation(&mut self) -> Result<(), AppError> {
        let recording_path = self
            .recordings_dir
            .as_ref()
            .map(|dir| dir.join(format!("{}.wav", uuid::Uuid::new_v4())));
        self.transcriber.start_transcribing(recording_path)?;
        self.window_system.lock()?.open(&AppWindow::Dictation)?;
        self.app_handle.emit_app(AppPayload::DictationStarted);
        Ok(())
    }

    fn stop_recording(&mut self) -> Result<String, AppError> {
        if !self.is_busy() {
            return Err(TranscriberError::NotRunning.into());
        }
        self.app_handle.emit_app(AppPayload::DictationTranscribing);
        let transcript = self.transcriber.stop_transcribing().inspect_err(|_| {
            self.app_handle.emit_app(AppPayload::DictationStopped);
        })?;
        Ok(transcript.cleaned)
    }

    pub fn stop_dictation(&mut self) -> Result<(), AppError> {
        let input = self.stop_recording()?;
        let result = self.text_injector.type_text(&input);
        self.app_handle.emit_app(AppPayload::DictationStopped);
        result.map_err(AppError::from)
    }

    pub fn stop_assistant(&mut self) -> Result<(), AppError> {
        let input = self.stop_recording()?;
        if input.trim().is_empty() || !self.accept_turn() {
            self.app_handle.emit_app(AppPayload::DictationStopped);
            return Ok(());
        }
        let action = self
            .window_system
            .lock()
            .map_err(AppError::from)
            .and_then(|mut windows| {
                let first_time_show_assistant = !windows.is_open(&AppWindow::Assistant);
                windows.open(&AppWindow::Assistant)?;
                Ok(if first_time_show_assistant {
                    ResponseAction::ShowAssistant
                } else {
                    ResponseAction::DismissHud
                })
            })
            .inspect_err(|_| self.app_handle.emit_app(AppPayload::DictationStopped))?;
        self.app_handle
            .emit_app(AppPayload::AssistantStarted(input.clone()));
        self.spawn_turn(input, action);
        Ok(())
    }

    pub fn handle_assistant_action(&mut self, payload: String) {
        match crate::assistant::parse_action_input(&payload) {
            Ok(Some(input)) if self.accept_turn() => self.spawn_turn(input, ResponseAction::None),
            Ok(_) => {}
            Err(err) => log::error!("assistant action: {err}"),
        }
    }

    fn accept_turn(&self) -> bool {
        if self.is_assistant_busy() {
            self.app_handle.emit_assistant(AssistantPayload::Busy);
            return false;
        }
        true
    }

    fn spawn_turn(&mut self, input: String, action: ResponseAction) {
        let assistant = self.assistant.clone();
        let app = self.app_handle.clone();
        let windows = self.window_system.clone();
        let pending = self.pending_response_action.clone();
        self.active_turn = Some(tauri::async_runtime::spawn(async move {
            let mut assistant = assistant.lock().await;
            pending.store(action as u8, Ordering::Relaxed);
            if let Err(err) = assistant.prompt(&input).await {
                log::error!("assistant: {err}");
                app.emit_assistant(AssistantPayload::Idle);
            }
            present_response(&app, &windows, &pending);
        }));
    }

    pub fn close_window(&mut self, app_window: &AppWindow) -> Result<(), AppError> {
        self.window_system.lock()?.close(app_window)?;
        if matches!(app_window, AppWindow::Assistant) {
            self.app_handle.emit_app(AppPayload::AssistantClosed);
            if let Some(handle) = self.active_turn.take() {
                handle.abort();
            }
            if let Ok(mut assistant) = self.assistant.try_lock() {
                assistant.reset_conversation();
            } else {
                let assistant = self.assistant.clone();
                self.active_turn = Some(tauri::async_runtime::spawn(async move {
                    assistant.lock().await.reset_conversation();
                }));
            }
        }
        Ok(())
    }
}
