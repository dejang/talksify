use std::sync::{Arc, Mutex};

use tauri::{
    AppHandle, Listener, Manager, Runtime,
    menu::{CheckMenuItemBuilder, MenuBuilder, MenuId, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;

use crate::{
    app::Talksify,
    theme::Theme,
    updater::Updater,
    window_system::{AppWindow, AppWindows, WindowSystem},
};

pub(crate) enum MenuItem {
    Chat,
    Settings,
    Autostart,
    Quit,
    RecordAudio,
    Theme(Theme),
    Update,
}

impl MenuItem {
    pub(crate) fn id_and_label(&self) -> (&'static str, &'static str) {
        match self {
            MenuItem::Chat => ("chat", "Show Chat"),
            MenuItem::Settings => ("settings", "Settings…"),
            MenuItem::Autostart => ("autostart", "Start at Login"),
            MenuItem::Quit => ("quit", "Quit"),
            MenuItem::RecordAudio => ("record", "Save recordings"),
            MenuItem::Theme(theme) => theme.id_and_label(),
            MenuItem::Update => ("update", "Check for updates..."),
        }
    }
}

impl From<MenuId> for MenuItem {
    fn from(value: MenuId) -> Self {
        match value.as_ref() {
            "chat" => MenuItem::Chat,
            "settings" => MenuItem::Settings,
            "autostart" => MenuItem::Autostart,
            "quit" => MenuItem::Quit,
            "record" => MenuItem::RecordAudio,
            "update" => MenuItem::Update,
            "graphite" => MenuItem::Theme(Theme::Graphite),
            "stone" => MenuItem::Theme(Theme::Stone),
            "slate" => MenuItem::Theme(Theme::Slate),
            "pine" => MenuItem::Theme(Theme::Pine),
            _ => panic!("Unknown menu item"),
        }
    }
}

pub(crate) struct TrayIconBuilder<R: Runtime> {
    app_handle: AppHandle<R>,
}

impl<R: Runtime> TrayIconBuilder<R> {
    pub(crate) fn new(app_handle: AppHandle<R>) -> Self {
        Self { app_handle }
    }

    pub(crate) fn build(
        self,
        window_system: Arc<Mutex<WindowSystem<R>>>,
        theme: Theme,
    ) -> Result<TrayIcon<R>, Box<dyn std::error::Error>> {
        let Self { app_handle } = self;

        let chat_item = MenuItemBuilder::with_id(
            MenuItem::Chat.id_and_label().0,
            MenuItem::Chat.id_and_label().1,
        )
        .build(&app_handle)?;

        let (id, label) = MenuItem::Settings.id_and_label();
        let settings_item = MenuItemBuilder::with_id(id, label).build(&app_handle)?;

        let autostart_item = CheckMenuItemBuilder::with_id(
            MenuItem::Autostart.id_and_label().0,
            MenuItem::Autostart.id_and_label().1,
        )
        .checked(app_handle.autolaunch().is_enabled().unwrap_or(false))
        .build(&app_handle)?;

        let (id, label) = MenuItem::RecordAudio.id_and_label();
        let recordings_item = CheckMenuItemBuilder::with_id(id, label)
            .checked(false)
            .build(&app_handle)?;

        let theme_items = [Theme::Graphite, Theme::Stone, Theme::Slate, Theme::Pine]
            .into_iter()
            .map(|option| {
                let (id, label) = MenuItem::Theme(option).id_and_label();
                CheckMenuItemBuilder::with_id(id, label)
                    .checked(option == theme)
                    .build(&app_handle)
            })
            .collect::<Result<Vec<_>, _>>()?;

        let theme_menu = theme_items
            .iter()
            .fold(SubmenuBuilder::new(&app_handle, "Theme"), |menu, item| {
                menu.item(item)
            })
            .build()?;

        let update_item = MenuItemBuilder::with_id(
            MenuItem::Update.id_and_label().0,
            format!("Talksify v{}", app_handle.package_info().version),
        )
        .enabled(false)
        .build(&app_handle)?;

        let quit_item = MenuItemBuilder::with_id(
            MenuItem::Quit.id_and_label().0,
            MenuItem::Quit.id_and_label().1,
        )
        .build(&app_handle)?;

        let menu = MenuBuilder::new(&app_handle)
            .item(&chat_item)
            .item(&settings_item)
            .item(&autostart_item)
            .item(&recordings_item)
            .item(&theme_menu)
            .separator()
            .item(&update_item)
            .separator()
            .item(&quit_item)
            .build()?;

        let update_label_item = update_item.clone();
        let _ = app_handle.listen("update-available", move |event| {
            let version: String = match serde_json::from_str(event.payload()) {
                Ok(version) => version,
                Err(e) => {
                    log::warn!("[tray] invalid update payload: {e}");
                    return;
                }
            };
            if let Err(e) = update_label_item.set_text(format!("New Update v{version}")) {
                log::warn!("[tray] failed to relabel update item: {e}");
            }
            if let Err(e) = update_label_item.set_enabled(true) {
                log::warn!("[tray] failed to enable update item: {e}");
            }
        });

        let show_window = move |window: AppWindow| {
            let mut guard = window_system.lock().unwrap_or_else(|e| {
                log::error!("tray window lock poisoned: {e}");
                e.into_inner()
            });
            if let Err(err) = guard.open(&window).and_then(|()| guard.show(&window)) {
                log::error!("{err:?}");
            }
        };
        let show_chat = show_window.clone();

        let tray = tauri::tray::TrayIconBuilder::<R>::new()
            .icon_templated(tauri::include_image!("icons/tray.png"))
            .menu(&menu)
            .show_menu_on_left_click(false)
            .tooltip("Talksify")
            .on_tray_icon_event(move |_tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_chat(AppWindow::Assistant);
                }
            })
            .on_menu_event(move |app, event| {
                let lock_app = || {
                    app.state::<Arc<Mutex<Talksify<R>>>>()
                        .inner()
                        .lock()
                        .unwrap_or_else(|e| {
                            log::error!("tray app lock poisoned: {e}");
                            e.into_inner()
                        })
                };
                match MenuItem::from(event.id) {
                    MenuItem::Chat => show_window(AppWindow::Assistant),
                    MenuItem::Settings => show_window(AppWindow::Settings),
                    MenuItem::Autostart => {
                        let autostart = app.app_handle().autolaunch();
                        let result = match autostart.is_enabled() {
                            Ok(true) => autostart.disable(),
                            Ok(false) => autostart.enable(),
                            Err(err) => {
                                log::error!("autostart state: {err:?}");
                                return;
                            }
                        };
                        if let Err(err) = result {
                            log::error!("{err:?}");
                        }
                    }
                    MenuItem::Quit => app.exit(0),
                    MenuItem::RecordAudio => {
                        let enabled = lock_app().toggle_save_recordings();
                        if let Err(err) = recordings_item.set_checked(enabled) {
                            log::error!("Could not update Save recordings: {err}");
                        }
                    }
                    MenuItem::Theme(theme) => {
                        let mut talksify = lock_app();
                        if let Err(err) = talksify.set_theme(theme) {
                            log::error!("{err:?}");
                        }
                        let selected = talksify.config().theme().id_and_label().0;
                        drop(talksify);
                        for item in &theme_items {
                            let _ = item.set_checked(item.id().as_ref() == selected);
                        }
                    }
                    MenuItem::Update => {
                        let updater = app.state::<Arc<Updater>>().inner().clone();
                        let app_handle = app.app_handle().clone();
                        tauri::async_runtime::spawn(async move {
                            updater.install(&app_handle).await;
                        });
                    }
                }
            })
            .build(&app_handle)?;

        Ok(tray)
    }
}
