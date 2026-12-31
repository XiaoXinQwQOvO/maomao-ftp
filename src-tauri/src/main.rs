#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod ftp;
mod monitor;

use config::{Change, Config, Profile};
use ftp::{Running, Settings};
use monitor::{SharedMonitor, Snapshot};
use serde::Serialize;
use std::{net::IpAddr, path::PathBuf, sync::Arc};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::Mutex;

#[derive(Clone)]
struct Desktop {
    path: PathBuf,
    settings: Settings,
    monitor: SharedMonitor,
    service: Arc<Mutex<Option<Running>>>,
}

impl Desktop {
    async fn set_running(&self, enabled: bool) -> Result<(), String> {
        let mut service = self.service.lock().await;
        if enabled && service.is_none() {
            match ftp::start(self.settings.clone(), self.monitor.clone()).await {
                Ok(running) => *service = Some(running),
                Err(error) => {
                    self.monitor.lock().log(0, "startError", &error);
                    return Err(error);
                }
            }
        } else if !enabled {
            if let Some(running) = service.take() {
                running.stop().await;
            }
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Initial {
    profile: Profile,
    addresses: Vec<IpAddr>,
    launch_on_login: bool,
    snapshot: Snapshot,
}

#[tauri::command]
fn initialize(state: State<'_, Desktop>, app: AppHandle) -> Initial {
    let profile = state.settings.read().profile.clone();
    let snapshot = state.monitor.lock().snapshot(0);
    Initial {
        profile,
        addresses: addresses(),
        launch_on_login: app.autolaunch().is_enabled().unwrap_or(false),
        snapshot,
    }
}

#[tauri::command]
fn addresses() -> Vec<IpAddr> {
    let mut addresses: Vec<_> = if_addrs::get_if_addrs().unwrap_or_default().into_iter()
        .map(|entry| entry.ip())
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified()
            && !matches!(ip, IpAddr::V6(v) if v.is_unicast_link_local()))
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses
}

#[tauri::command]
fn launch_on_login(app: AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled { manager.enable() } else { manager.disable() };
    result.map_err(|e| format!("launchError|{e}"))
}

#[tauri::command]
async fn change(state: State<'_, Desktop>, change: Change) -> Result<Profile, String> {
    let service = state.service.lock().await;
    if service.is_some() && matches!(&change, Change::Network { .. }) {
        return Err("stopFirst".into());
    }
    let mut next = (*state.settings.read()).as_ref().clone();
    let path = state.path.clone();
    let (next, affected) = tokio::task::spawn_blocking(move || {
        let affected = next.apply(change)?;
        next.save(&path).map_err(|e| format!("saveError|{e}"))?;
        Ok::<_, String>((next, affected))
    }).await.map_err(|e| e.to_string())??;
    let mut settings = state.settings.write();
    *settings = Arc::new(next);
    state.monitor.lock().revoke(&affected);
    Ok(settings.profile.clone())
}

#[tauri::command]
async fn set_running(state: State<'_, Desktop>, enabled: bool) -> Result<(), String> {
    state.set_running(enabled).await
}

#[tauri::command]
fn snapshot(state: State<'_, Desktop>, after: u64) -> Snapshot {
    let current = state.monitor.lock().snapshot(after);
    current
}

#[tauri::command]
fn disconnect(state: State<'_, Desktop>, id: u64) {
    state.monitor.lock().disconnect(id);
}

#[tauri::command]
fn open_share(state: State<'_, Desktop>, id: u64) -> Result<(), String> {
    let settings = state.settings.read();
    let share = settings.profile.shares.iter().find(|s| s.id == id).ok_or("missingShare")?;
    if !share.path.is_dir() { return Err("missingFolder".into()); }
    std::process::Command::new("explorer.exe").arg(&share.path)
        .spawn().map_err(|e| format!("openError|{e}"))?;
    Ok(())
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn exit_app(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = app.state::<Desktop>().set_running(false).await;
        app.exit(0);
    });
}

fn t(key: &str) -> &'static str {
    match key {
        "title" => "猫猫ftp",
        "show" => "打开猫猫ftp",
        "quit" => "停止服务并退出",
        _ => unreachable!(),
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .setup(|app| {
            let path = app.path().app_local_data_dir()?.join("server.json");
            let config = Config::load(&path)?;
            let auto_start = config.profile.preferences.start_server;
            let desktop = Desktop {
                settings: Arc::new(parking_lot::RwLock::new(Arc::new(config))),
                path,
                monitor: SharedMonitor::default(),
                service: Arc::new(Mutex::new(None)),
            };
            app.manage(desktop.clone());
            let show = MenuItem::with_id(app, "show", t("show"), true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", t("quit"), true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip(t("title"))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_window(app),
                    "quit" => exit_app(app),
                    _ => (),
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left, button_state: MouseButtonState::Up, ..
                    } = event {
                        show_window(tray.app_handle());
                    }
                })
                .build(app)?;
            if auto_start {
                tauri::async_runtime::spawn(async move {
                    let _ = desktop.set_running(true).await;
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let desktop = window.state::<Desktop>();
                if desktop.settings.read().profile.preferences.close_to_tray {
                    let _ = window.hide();
                } else {
                    exit_app(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            initialize, addresses, launch_on_login, snapshot, change, set_running,
            disconnect, open_share
        ])
        .run(tauri::generate_context!())
        .expect("无法启动猫猫ftp");
}
