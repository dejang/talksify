pub mod app;
pub mod assistant;
pub mod authentication;
pub mod config;
pub mod events;
pub mod inject;
pub mod provider;
mod theme;
mod tray_icon;
mod updater;
pub mod window_system;

use authentication::{AccountManagement, Accounts, SignIn};
use provider::{ModelProvider, ProviderSettings, openai};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{App, AppHandle, Listener, Manager, State, WebviewWindow, WindowEvent, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use tray_icon::TrayIconBuilder;
use window_system::WindowSystem;

use crate::{
    app::Talksify,
    config::{AssistantSettings, Config, config_path},
    events::Event,
    updater::Updater,
    window_system::AppWindow,
};

fn storage_dir() -> Option<PathBuf> {
    let mut directory = dirs::config_dir()?;
    directory.push("talksify");
    Some(directory)
}

fn require_settings_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != AppWindow::Settings.to_string() {
        return Err("Open Settings from the tray.".into());
    }
    Ok(())
}

#[tauri::command]
fn load_assistant_settings(
    window: WebviewWindow,
    state: State<'_, Arc<Mutex<Talksify<Wry>>>>,
) -> Result<AssistantSettings, String> {
    require_settings_window(&window)?;
    let app = state.lock().map_err(|err| err.to_string())?;
    Ok(app.config().assistant().clone())
}

#[tauri::command]
fn save_assistant_settings(
    window: WebviewWindow,
    state: State<'_, Arc<Mutex<Talksify<Wry>>>>,
    settings: AssistantSettings,
) -> Result<(), String> {
    require_settings_window(&window)?;
    let path = config_path().ok_or("No configuration directory is available.")?;
    let mut app = state.lock().map_err(|err| err.to_string())?;
    app.save_assistant_settings(settings, &path)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn assistant_provider(
    window: WebviewWindow,
    state: State<'_, Arc<Mutex<Talksify<Wry>>>>,
) -> Result<provider::AssistantProvider, String> {
    if window.label() != AppWindow::Assistant.to_string() {
        return Err("Open Chat from the tray.".into());
    }
    let app = state.lock().map_err(|err| err.to_string())?;
    Ok(app.config().assistant().connection.provider)
}

fn chatgpt_connection(window: &WebviewWindow) -> Result<impl AccountManagement, String> {
    require_settings_window(window)?;
    Ok(openai::authentication(&window.config().identifier))
}

#[tauri::command]
async fn provider_models(
    window: WebviewWindow,
    connection: ProviderSettings,
) -> Result<provider::Catalog, String> {
    require_settings_window(&window)?;
    connection
        .configure(&window.config().identifier)
        .models()
        .await
}

#[tauri::command]
async fn chatgpt_accounts(window: WebviewWindow) -> Result<Accounts, String> {
    chatgpt_connection(&window)?.accounts(None).await
}

#[tauri::command]
async fn chatgpt_select_account(window: WebviewWindow, id: String) -> Result<Accounts, String> {
    chatgpt_connection(&window)?.accounts(Some(id)).await
}

#[tauri::command]
async fn chatgpt_sign_out(window: WebviewWindow, id: String) -> Result<Accounts, String> {
    chatgpt_connection(&window)?.sign_out(&id).await
}

#[tauri::command]
fn chatgpt_cancel_sign_in(window: WebviewWindow, sign_in: State<'_, SignIn>) -> Result<(), String> {
    require_settings_window(&window)?;
    sign_in.cancel();
    Ok(())
}

#[tauri::command]
async fn chatgpt_sign_in(
    window: WebviewWindow,
    sign_in: State<'_, SignIn>,
    id: Option<String>,
) -> Result<Accounts, String> {
    chatgpt_connection(&window)?
        .sign_in(&sign_in, id, |url| {
            window
                .opener()
                .open_url(url, None::<&str>)
                .map_err(|_| "Could not open the sign-in page in your browser.".into())
        })
        .await
}

fn install_dictation_hotkey(
    app_handle: &AppHandle,
    talksify: Arc<Mutex<Talksify<Wry>>>,
    hotkey: Shortcut,
) {
    let _ = app_handle
        .global_shortcut()
        .on_shortcut(hotkey, move |_app, _shortcut, event| {
            if matches!(event.state, ShortcutState::Pressed) {
                return;
            }
            let mut guard = talksify.lock().unwrap_or_else(|e| {
                log::error!("dictation hotkey lock poisoned: {e}");
                e.into_inner()
            });
            log::info!("Transcriber busy: {}", guard.is_busy());
            if !guard.is_busy() {
                if let Err(err) = guard.start_dictation() {
                    log::error!("Error starting dictation: {err:?}");
                }
            } else if let Err(err) = guard.stop_dictation() {
                log::error!("Error stopping dictation: {err:?}");
            }
        });
}

fn install_assistant_hotkey(app: &AppHandle, hotkey: Shortcut) {
    let _ = app
        .global_shortcut()
        .on_shortcut(hotkey, move |app, _shortcut, event| {
            if matches!(event.state, ShortcutState::Pressed) {
                return;
            }
            let talksify = app.state::<Arc<Mutex<Talksify<Wry>>>>();
            let mut guard = talksify.lock().unwrap_or_else(|e| {
                log::error!("assistant hotkey lock poisoned: {e}");
                e.into_inner()
            });
            log::info!("Transcriber busy: {}", guard.is_busy());

            if let Err(err) = guard.stop_assistant() {
                log::error!("Error stopping assistant: {err:?}");
            }
        });
}

fn app_setup(app: &mut App) -> Result<(), Box<dyn std::error::Error + 'static>> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    let config = Config::startup();
    let theme = config.theme();
    let hotkey = config.hotkey();
    let assistant_hotkey = config.assistant_hotkey();

    let mut window_system = WindowSystem::new(app.handle().clone());
    window_system.set_theme(theme)?;
    let window_system = Arc::new(Mutex::new(window_system));
    let talksify = Talksify::new(app.handle(), window_system.clone(), config)
        .map_err(|e| format!("Failed to start the app: {e:?}"))?;
    let talksify = Arc::new(Mutex::new(talksify));
    app.manage(talksify.clone());
    install_dictation_hotkey(app.handle(), talksify, hotkey);
    install_assistant_hotkey(app.handle(), assistant_hotkey);

    let tray_icon = TrayIconBuilder::new(app.handle().clone()).build(window_system, theme)?;
    app.manage(tray_icon);

    let action_app = app.handle().clone();
    app.listen(Event::AssistantAction, move |event| {
        let talksify = action_app.state::<Arc<Mutex<Talksify<Wry>>>>();
        let mut guard = talksify.lock().unwrap_or_else(|e| {
            log::error!("assistant action lock poisoned: {e}");
            e.into_inner()
        });
        guard.handle_assistant_action(event.payload().to_owned());
    });

    let updater = Updater::new();

    updater.spawn_update_loop(app.handle().clone());

    app.manage(updater);

    Ok(())
}

/// # Errors
///
/// Returns an error if the Tauri application fails to build or run.
pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Off)
                .level_for("talksify", log::LevelFilter::Debug)
                .level_for("talksify_lib", log::LevelFilter::Debug)
                .level_for("talksify_core", log::LevelFilter::Debug)
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(SignIn::default())
        .invoke_handler(tauri::generate_handler![
            load_assistant_settings,
            save_assistant_settings,
            assistant_provider,
            provider_models,
            chatgpt_accounts,
            chatgpt_sign_in,
            chatgpt_cancel_sign_in,
            chatgpt_select_account,
            chatgpt_sign_out,
        ])
        .setup(|app| app_setup(app))
        .build(tauri::generate_context!())?;

    app.run(|app, event| match event {
        tauri::RunEvent::ExitRequested { code, api, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { .. },
            ..
        } => {
            if label == AppWindow::Settings.to_string() {
                app.state::<SignIn>().cancel();
            }
            let talksify = app.state::<Arc<Mutex<Talksify<Wry>>>>();
            let mut guard = talksify.lock().unwrap_or_else(|e| {
                log::error!("close-window lock poisoned: {e}");
                e.into_inner()
            });
            if let Err(err) = guard.close_window(&label.into()) {
                log::error!("{err:?}");
            }
        }
        _ => {}
    });

    Ok(())
}
