use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};
use wall_e_core::RuntimeStatus;
use wall_e_runtime::{BackgroundRuntime, RuntimeService, RuntimeSettings};

struct AppRuntime {
    service: RuntimeService,
    background: Option<BackgroundRuntime>,
    settings_path: PathBuf,
    quitting: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedRuntimeState {
    #[serde(flatten)]
    settings: RuntimeSettings,
    #[serde(default)]
    automation_paused: bool,
}

impl AppRuntime {
    fn new(settings_path: PathBuf, state: PersistedRuntimeState) -> Self {
        let mut service = RuntimeService::default();
        service.set_settings(state.settings);
        if state.automation_paused {
            let _ = service.pause();
        }
        service.set_background_active(true);
        Self {
            service,
            background: Some(BackgroundRuntime::start()),
            settings_path,
            quitting: false,
        }
    }

    fn status(&self) -> RuntimeStatus {
        let mut status = self.service.status();
        status.background_active =
            self.background.as_ref().map(|background| background.health().active).unwrap_or(false);
        status
    }
    fn persist_state(&self) -> Result<(), String> {
        persist_state(
            &self.settings_path,
            &PersistedRuntimeState {
                settings: self.service.settings(),
                automation_paused: self.service.status().automation_paused,
            },
        )
    }
}

fn load_state(app: &AppHandle) -> PersistedRuntimeState {
    let path = settings_path(app);
    fs::read_to_string(path)
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

fn settings_path(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")).join("runtime-settings.json")
}

fn persist_state(path: &PathBuf, state: &PersistedRuntimeState) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| "settings path is unavailable".to_owned())?;
    fs::create_dir_all(parent).map_err(|_| "settings directory could not be created".to_owned())?;
    let temporary = path.with_extension("json.tmp");
    let contents = serde_json::to_vec_pretty(state)
        .map_err(|_| "settings could not be serialized".to_owned())?;
    fs::write(&temporary, contents).map_err(|_| "settings could not be written".to_owned())?;
    fs::rename(&temporary, path).map_err(|_| "settings could not be committed".to_owned())
}

fn validate_settings_update(
    current: &RuntimeSettings,
    requested: &RuntimeSettings,
) -> Result<(), String> {
    if current.autostart_enabled != requested.autostart_enabled {
        return Err("autostart must be changed through the autostart command".to_owned());
    }
    Ok(())
}

fn notify_state(app: &AppHandle, body: &'static str) {
    let state = app.state::<Mutex<AppRuntime>>();
    if state.lock().map(|runtime| runtime.service.settings().notifications_enabled).unwrap_or(false)
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title("WALL-E").body(body).show();
    }
}

fn graceful_exit(app: &AppHandle) {
    let background = {
        let state = app.state::<Mutex<AppRuntime>>();
        let Ok(mut runtime) = state.lock() else { return };
        if runtime.quitting {
            return;
        }
        runtime.quitting = true;
        runtime.service.begin_shutdown();
        runtime.background.take()
    };
    if let Some(mut background) = background {
        tauri::async_runtime::block_on(background.shutdown());
    }
    if let Ok(mut runtime) = app.state::<Mutex<AppRuntime>>().lock() {
        runtime.service.finish_shutdown();
    }
    app.exit(0);
}

#[tauri::command]
fn get_runtime_status(state: tauri::State<'_, Mutex<AppRuntime>>) -> RuntimeStatus {
    state.lock().expect("runtime state mutex is not poisoned").status()
}

#[tauri::command]
fn get_runtime_settings(state: tauri::State<'_, Mutex<AppRuntime>>) -> RuntimeSettings {
    state.lock().expect("runtime state mutex is not poisoned").service.settings()
}

#[tauri::command]
fn set_runtime_settings(
    state: tauri::State<'_, Mutex<AppRuntime>>,
    settings: RuntimeSettings,
) -> Result<RuntimeSettings, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    let previous = runtime.service.settings();
    validate_settings_update(&previous, &settings)?;
    runtime.service.set_settings(settings);
    if let Err(error) = runtime.persist_state() {
        runtime.service.set_settings(previous);
        return Err(error);
    }
    Ok(runtime.service.settings())
}

#[tauri::command]
fn pause_automation(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime
        .service
        .pause()
        .map_err(|_| "runtime cannot be paused in its current state".to_owned())?;
    runtime.persist_state()?;
    let status = runtime.status();
    drop(runtime);
    notify_state(&app, "Automation is paused.");
    Ok(status)
}

#[tauri::command]
fn resume_automation(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime
        .service
        .resume()
        .map_err(|_| "runtime cannot be resumed; clear emergency stop or restart".to_owned())?;
    runtime.persist_state()?;
    let status = runtime.status();
    drop(runtime);
    notify_state(&app, "Automation is resumed.");
    Ok(status)
}

#[tauri::command]
fn emergency_stop(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime.service.emergency_stop();
    let status = runtime.status();
    drop(runtime);
    notify_state(&app, "Emergency stop enabled.");
    Ok(status)
}

#[tauri::command]
fn reset_emergency_stop(
    state: tauri::State<'_, Mutex<AppRuntime>>,
) -> Result<RuntimeStatus, String> {
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    runtime
        .service
        .reset_emergency_stop()
        .map_err(|_| "emergency stop is not active".to_owned())?;
    runtime.persist_state()?;
    Ok(runtime.status())
}

#[tauri::command]
fn set_autostart(
    app: AppHandle,
    state: tauri::State<'_, Mutex<AppRuntime>>,
    enabled: bool,
) -> Result<RuntimeSettings, String> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|_| "autostart could not be enabled".to_owned())?;
    } else {
        manager.disable().map_err(|_| "autostart could not be disabled".to_owned())?;
    }
    let mut runtime = state.lock().map_err(|_| "runtime state is unavailable".to_owned())?;
    let previous = runtime.service.settings();
    let mut settings = previous.clone();
    settings.autostart_enabled = enabled;
    runtime.service.set_settings(settings);
    if let Err(error) = runtime.persist_state() {
        runtime.service.set_settings(previous.clone());
        let rollback =
            if previous.autostart_enabled { manager.enable() } else { manager.disable() };
        if rollback.is_err() {
            return Err("autostart and runtime settings could not be rolled back".to_owned());
        }
        return Err(error);
    }
    Ok(runtime.service.settings())
}

#[tauri::command]
fn quit_application(app: AppHandle) {
    graceful_exit(&app);
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open WALL-E", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause automation", true, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", "Resume automation", true, None::<&str>)?;
    let kill = MenuItem::with_id(app, "kill", "Emergency stop", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit WALL-E", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &pause, &resume, &kill, &quit])?;
    TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("WALL-E runtime")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "pause" => {
                let state = app.state::<Mutex<AppRuntime>>();
                let _ = pause_automation(app.clone(), state);
            }
            "resume" => {
                let state = app.state::<Mutex<AppRuntime>>();
                let _ = resume_automation(app.clone(), state);
            }
            "kill" => {
                let state = app.state::<Mutex<AppRuntime>>();
                let _ = emergency_stop(app.clone(), state);
            }
            "quit" => graceful_exit(app),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }))
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec!["--autostart"]),
            ))
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_window_state::Builder::default().build());
    }
    builder
        .setup(|app| {
            let settings_path = settings_path(app.handle());
            let state = load_state(app.handle());
            app.manage(Mutex::new(AppRuntime::new(settings_path, state)));
            if std::env::args().any(|argument| argument == "--autostart")
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.hide();
            }
            build_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let should_hide = window
                    .app_handle()
                    .state::<Mutex<AppRuntime>>()
                    .lock()
                    .map(|runtime| runtime.service.settings().close_to_tray && !runtime.quitting)
                    .unwrap_or(false);
                if should_hide {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_status,
            get_runtime_settings,
            set_runtime_settings,
            pause_automation,
            resume_automation,
            emergency_stop,
            reset_emergency_stop,
            set_autostart,
            quit_application
        ])
        .build(tauri::generate_context!())
        .expect("error while building WALL-E")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                let already_quitting = app
                    .state::<Mutex<AppRuntime>>()
                    .lock()
                    .map(|runtime| runtime.quitting)
                    .unwrap_or(true);
                if !already_quitting {
                    api.prevent_exit();
                    graceful_exit(app);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_state_is_backward_compatible_with_settings_only_files() {
        let state: PersistedRuntimeState = serde_json::from_str(
            r#"{"autostart_enabled":true,"close_to_tray":false,"notifications_enabled":false}"#,
        )
        .unwrap();

        assert!(state.settings.autostart_enabled);
        assert!(!state.settings.close_to_tray);
        assert!(!state.automation_paused);
    }

    #[test]
    fn generic_settings_update_cannot_desynchronize_autostart() {
        let current = RuntimeSettings::default();
        let requested = RuntimeSettings { autostart_enabled: true, ..current.clone() };

        assert!(validate_settings_update(&current, &requested).is_err());
    }
}
