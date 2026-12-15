use std::sync::mpsc;

use serde_json::{Value, json};
use talksify_lib::{
    events::Event,
    window_system::{AppWindow, AppWindowError, AppWindows, WindowSystem},
};
use tauri::{Listener, Manager, test::MockRuntime};

#[cfg(test)]
mod window_system_integration {
    use super::*;

    fn observe_expansion(app: &tauri::App<MockRuntime>) -> mpsc::Receiver<()> {
        let (tx, rx) = mpsc::channel();
        app.listen(Event::App, move |event| {
            let payload: Value = serde_json::from_str(event.payload()).expect("app event JSON");
            if payload == json!({ "type": "assistant-window-expanded" }) {
                tx.send(()).expect("notify expansion observer");
            }
        });
        rx
    }

    #[test]
    fn window_configs_match_contract() {
        let dictation = AppWindow::Dictation.config();
        assert!(!dictation.visible);
        assert!(!dictation.focusable);
        assert!(dictation.transparent);
        assert!(dictation.always_on_top);

        let assistant = AppWindow::Assistant.config();
        assert!(!assistant.visible);
        assert!(assistant.accept_first_mouse);
        assert!(!assistant.focus);
    }

    #[test]
    fn operations_before_open_return_runtime_error() {
        let app = tauri::test::mock_app();
        let mut ws = WindowSystem::new(app.handle().clone());

        assert!(matches!(
            ws.show(&AppWindow::Assistant),
            Err(AppWindowError::RuntimeError(_))
        ));
        let expansion = observe_expansion(&app);
        assert!(matches!(
            ws.animate_assistant_window(),
            Err(AppWindowError::RuntimeError(_))
        ));
        assert_eq!(expansion.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(matches!(
            ws.close(&AppWindow::Assistant),
            Err(AppWindowError::RuntimeError(_))
        ));
    }

    #[test]
    fn open_creates_windows_and_is_idempotent() {
        let app = tauri::test::mock_app();
        let mut ws = WindowSystem::new(app.handle().clone());

        ws.open(&AppWindow::Dictation).expect("open dictation");
        ws.open(&AppWindow::Assistant).expect("open assistant");
        ws.open(&AppWindow::Settings).expect("open settings");

        assert!(app.get_webview_window("Dictation").is_some());
        assert!(app.get_webview_window("Assistant").is_some());
        assert!(app.get_webview_window("Settings").is_some());

        ws.open(&AppWindow::Dictation)
            .expect("second open dictation");
        ws.open(&AppWindow::Assistant)
            .expect("second open assistant");
        ws.open(&AppWindow::Settings).expect("second open settings");
        ws.show(&AppWindow::Settings).expect("show settings");
    }

    #[test]
    fn show_after_open_succeeds() {
        let app = tauri::test::mock_app();
        let mut ws = WindowSystem::new(app.handle().clone());

        ws.open(&AppWindow::Assistant).expect("open assistant");
        assert!(ws.show(&AppWindow::Assistant).is_ok());
    }

    #[test]
    fn animate_assistant_window_after_open_emits_expansion() {
        let app = tauri::test::mock_app();
        let mut ws = WindowSystem::new(app.handle().clone());

        ws.open(&AppWindow::Assistant).expect("open assistant");
        let expansion = observe_expansion(&app);
        ws.animate_assistant_window().expect("animate assistant");

        assert_eq!(
            expansion.recv_timeout(std::time::Duration::from_secs(1)),
            Ok(())
        );
    }

    #[test]
    fn close_removes_window() {
        let app = tauri::test::mock_app();
        let mut ws = WindowSystem::new(app.handle().clone());

        ws.open(&AppWindow::Assistant).expect("open assistant");
        ws.open(&AppWindow::Settings).expect("open settings");
        ws.close(&AppWindow::Settings).expect("close settings");
        assert!(!ws.is_open(&AppWindow::Settings));
        assert!(ws.show(&AppWindow::Settings).is_err());
        assert!(ws.is_open(&AppWindow::Assistant));
        ws.show(&AppWindow::Assistant).expect("chat still open");

        assert!(ws.close(&AppWindow::Assistant).is_ok());
        assert!(!ws.is_open(&AppWindow::Assistant));

        assert!(ws.show(&AppWindow::Assistant).is_err());
        let expansion = observe_expansion(&app);
        assert!(ws.animate_assistant_window().is_err());
        assert_eq!(expansion.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(ws.close(&AppWindow::Assistant).is_err());
    }
}
