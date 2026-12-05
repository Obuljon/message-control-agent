use std::sync::Mutex;

use wall_e_core::RuntimeStatus;
use wall_e_runtime::RuntimeService;

#[tauri::command]
fn get_runtime_status(state: tauri::State<'_, Mutex<RuntimeService>>) -> RuntimeStatus {
    state.lock().expect("runtime state mutex is not poisoned").status()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(RuntimeService::default()))
        .invoke_handler(tauri::generate_handler![get_runtime_status])
        .run(tauri::generate_context!())
        .expect("error while running WALL-E");
}
