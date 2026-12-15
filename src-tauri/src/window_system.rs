use std::collections::HashMap;

#[cfg(target_os = "macos")]
use std::{any::TypeId, ptr::NonNull};

#[cfg(target_os = "macos")]
use block2::{RcBlock, StackBlock};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSAnimatablePropertyContainer, NSAnimationContext, NSWindow, NSWorkspace};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSPoint, NSRect, NSSize};
#[cfg(target_os = "macos")]
use objc2_quartz_core::CAMediaTimingFunction;
use tauri::{
    AppHandle, LogicalPosition, Monitor, Runtime, TitleBarStyle, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, utils::config::WindowConfig,
};
#[cfg(target_os = "macos")]
use tauri::{LogicalSize, Manager};
use thiserror::Error;

use crate::{
    events::{AppEmitter, AppPayload},
    theme::Theme,
};

#[derive(Error, Debug)]
pub enum AppWindowError {
    #[error("WebView Error: {0}")]
    WebViewErr(#[from] tauri::Error),
    #[error("Window System rutime error: {0}")]
    RuntimeError(String),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum AppWindow {
    Dictation,
    Assistant,
    Settings,
}

impl std::fmt::Display for AppWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppWindow::Dictation => f.write_str("Dictation"),
            AppWindow::Assistant => f.write_str("Assistant"),
            AppWindow::Settings => f.write_str("Settings"),
        }
    }
}

impl From<AppWindow> for String {
    fn from(value: AppWindow) -> Self {
        format!("{value}")
    }
}

impl From<String> for AppWindow {
    fn from(value: String) -> Self {
        match value.as_str() {
            "Dictation" => AppWindow::Dictation,
            "Assistant" => AppWindow::Assistant,
            "Settings" => AppWindow::Settings,
            _ => panic!("unknown window"),
        }
    }
}

impl AppWindow {
    pub fn url(&self) -> WebviewUrl {
        match self {
            AppWindow::Dictation => WebviewUrl::App("index.html".into()),
            AppWindow::Assistant => WebviewUrl::App("assistant.html".into()),
            AppWindow::Settings => WebviewUrl::App("settings.html".into()),
        }
    }

    pub fn config(&self) -> WindowConfig {
        match self {
            AppWindow::Dictation => WindowConfig {
                always_on_top: true,
                center: false,
                create: false,
                decorations: false,
                focus: false,
                focusable: false,
                height: 128.0,
                label: self.to_string(),
                resizable: false,
                skip_taskbar: true,
                title: "Talksify".into(),
                transparent: true,
                url: self.url(),
                visible_on_all_workspaces: true,
                width: 520.0,
                visible: false,
                ..Default::default()
            },
            AppWindow::Assistant => WindowConfig {
                accept_first_mouse: true,
                center: true,
                create: false,
                decorations: true,
                focus: false,
                height: 860.0,
                label: self.to_string(),
                resizable: true,
                skip_taskbar: false,
                title: "Talksify".into(),
                title_bar_style: TitleBarStyle::Overlay,
                hidden_title: true,
                transparent: false,
                url: self.url(),
                visible: false,
                width: 800.0,
                ..Default::default()
            },
            AppWindow::Settings => WindowConfig {
                accept_first_mouse: true,
                center: true,
                create: false,
                focus: false,
                height: 480.0,
                label: self.to_string(),
                min_height: Some(360.0),
                min_width: Some(380.0),
                title: "Settings".into(),
                url: self.url(),
                visible: false,
                width: 520.0,
                ..Default::default()
            },
        }
    }
}

pub trait AppWindows: Send {
    fn is_open(&self, window: &AppWindow) -> bool;
    fn open(&mut self, window: &AppWindow) -> Result<(), AppWindowError>;
    fn show(&self, window: &AppWindow) -> Result<(), AppWindowError>;
    fn animate_assistant_window(&self) -> Result<(), AppWindowError>;
    fn close(&mut self, window: &AppWindow) -> Result<(), AppWindowError>;
}

pub struct WindowSystem<R: Runtime> {
    windows: HashMap<AppWindow, WebviewWindow<R>>,
    app_handle: AppHandle<R>,
    theme: Theme,
}

impl<R: Runtime> WindowSystem<R> {
    pub fn new(app_handle: AppHandle<R>) -> Self {
        Self {
            windows: HashMap::new(),
            app_handle,
            theme: Theme::default(),
        }
    }

    pub(crate) fn set_theme(&mut self, theme: Theme) -> Result<(), AppWindowError> {
        self.theme = theme;
        for (kind, window) in &self.windows {
            window.eval(theme.script())?;
            if !matches!(kind, AppWindow::Dictation) {
                window.set_background_color(Some(theme.background()))?;
            }
        }
        Ok(())
    }

    fn open_dictation_hud(&mut self) -> Result<(), AppWindowError> {
        let Some(hud) = self.windows.get(&AppWindow::Dictation) else {
            return Err(AppWindowError::RuntimeError("None existing window".into()));
        };

        let primary = hud.primary_monitor().ok().flatten();
        let target_monitor = hud
            .cursor_position()
            .ok()
            .and_then(|cursor| {
                #[cfg(target_os = "macos")]
                let (px, py) = {
                    let scale = primary.as_ref().map_or(1.0, Monitor::scale_factor);
                    (cursor.x / scale, cursor.y / scale)
                };
                #[cfg(not(target_os = "macos"))]
                let (px, py) = (cursor.x, cursor.y);

                hud.monitor_from_point(px, py).ok().flatten()
            })
            .or(primary);

        if let Some(monitor) = target_monitor
            && let Ok(size) = hud.outer_size()
        {
            let bottom_gap: f64 = 24.0;
            let monitor_scale = monitor.scale_factor();
            let hud_scale = hud.scale_factor().unwrap_or(monitor_scale);
            let area = monitor.work_area();
            let area_pos = area.position.to_logical::<f64>(monitor_scale);
            let area_size = area.size.to_logical::<f64>(monitor_scale);
            let hud_size = size.to_logical::<f64>(hud_scale);
            let x = area_pos.x + (area_size.width - hud_size.width) / 2.0;
            let y = area_pos.y + area_size.height - hud_size.height - bottom_gap;
            let _ = hud.set_position(LogicalPosition::new(x, y));
        }
        let _ = hud.set_ignore_cursor_events(true);
        hud.show()?;
        Ok(())
    }
}

impl<R: Runtime> AppWindows for WindowSystem<R> {
    fn is_open(&self, window: &AppWindow) -> bool {
        self.windows.contains_key(window)
    }

    fn open(&mut self, window: &AppWindow) -> Result<(), AppWindowError> {
        if !self.is_open(window) {
            let mut config = window.config();
            if !config.transparent {
                config.background_color = Some(self.theme.background());
            }
            let webview = WebviewWindowBuilder::from_config(&self.app_handle, &config)?
                .initialization_script(self.theme.script())
                .build()?;
            self.windows.insert(window.clone(), webview);
        }

        if matches!(window, AppWindow::Dictation) {
            self.open_dictation_hud()?;
        }
        Ok(())
    }

    fn show(&self, window: &AppWindow) -> Result<(), AppWindowError> {
        let Some(win) = self.windows.get(window) else {
            return Err(AppWindowError::RuntimeError("Window not found".into()));
        };

        let _ = win.unminimize();
        win.show()?;
        win.set_focus()?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn animate_assistant_window(&self) -> Result<(), AppWindowError> {
        let Some(window) = self.windows.get(&AppWindow::Assistant).cloned() else {
            return Err(AppWindowError::RuntimeError("None existing window".into()));
        };

        // MockRuntime's window_handle() returns a fake pointer that crashes inside Tauri's
        // ns_window(), so only run AppKit frame animation on the real Wry runtime.
        if TypeId::of::<R>() != TypeId::of::<tauri::Wry>() {
            let _ = window.unminimize();
            window.show()?;
            self.app_handle
                .emit_app(AppPayload::AssistantWindowExpanded);
            return Ok(());
        }

        let runner = window.clone();
        runner.run_on_main_thread(move || {
            let visible = window.is_visible().unwrap_or(false);
            let reduce_motion =
                NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();

            if visible {
                let _ = window.unminimize();
            } else {
                let _ = window.set_size(LogicalSize::new(800.0, 860.0));
                let _ = window.center();
            }

            let Ok(ns_window_ptr) = window.ns_window() else {
                let _ = window.show();
                window
                    .app_handle()
                    .emit_app(AppPayload::AssistantWindowExpanded);
                return;
            };
            let ns_window_addr = ns_window_ptr as usize;
            let ns_window: &NSWindow = unsafe { &*(ns_window_addr as *const NSWindow) };

            if visible || reduce_motion {
                ns_window.orderFrontRegardless();
                window
                    .app_handle()
                    .emit_app(AppPayload::AssistantWindowExpanded);
                return;
            }

            let target_frame = ns_window.frame();
            let width = 360.0_f64.min(target_frame.size.width);
            let height = 120.0_f64.min(target_frame.size.height);
            let x = target_frame.origin.x + (target_frame.size.width - width) / 2.0;
            let y = target_frame.origin.y + (target_frame.size.height - height) * 0.25;
            let start_frame = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
            ns_window.setFrame_display(start_frame, false);
            ns_window.orderFrontRegardless();

            let changes = StackBlock::new(move |ctx: NonNull<NSAnimationContext>| {
                let context = unsafe { ctx.as_ref() };
                context.setDuration(0.34);
                let timing = CAMediaTimingFunction::functionWithControlPoints(0.16, 1.0, 0.3, 1.0);
                context.setTimingFunction(Some(&timing));
                let win: &NSWindow = unsafe { &*(ns_window_addr as *const NSWindow) };
                win.animator().setFrame_display(target_frame, true);
            });

            let completion = RcBlock::new(move || {
                window
                    .app_handle()
                    .emit_app(AppPayload::AssistantWindowExpanded);
            });

            NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
        })?;
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    fn animate_assistant_window(&self) -> Result<(), AppWindowError> {
        let Some(window) = self.windows.get(&AppWindow::Assistant) else {
            return Err(AppWindowError::RuntimeError("None existing window".into()));
        };
        let _ = window.unminimize();
        window.show()?;
        self.app_handle
            .emit_app(AppPayload::AssistantWindowExpanded);
        Ok(())
    }

    fn close(&mut self, window: &AppWindow) -> Result<(), AppWindowError> {
        let Some(win) = self.windows.get(window) else {
            return Err(AppWindowError::RuntimeError("Window not found".into()));
        };

        win.destroy()?;
        self.windows.remove(window);
        Ok(())
    }
}
