use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use wall_e_core::TaskAction;
use wall_e_runtime::{TaskActionExecutor, TaskExecutionError};

use crate::AiRuntime;
use crate::mvp_state::MvpState;

pub(crate) struct DesktopTaskExecutor {
    app: AppHandle,
    ai: Arc<Mutex<AiRuntime>>,
    mvp: Arc<Mutex<MvpState>>,
}

impl DesktopTaskExecutor {
    pub(crate) fn new(
        app: AppHandle,
        ai: Arc<Mutex<AiRuntime>>,
        mvp: Arc<Mutex<MvpState>>,
    ) -> Self {
        Self { app, ai, mvp }
    }
}

#[async_trait]
impl TaskActionExecutor for DesktopTaskExecutor {
    async fn execute(
        &self,
        action: &TaskAction,
        cancellation: &CancellationToken,
    ) -> Result<(), TaskExecutionError> {
        if cancellation.is_cancelled() {
            return Err(TaskExecutionError::Cancelled);
        }
        match action {
            TaskAction::Notification { title, body } => {
                use tauri_plugin_notification::NotificationExt;
                self.app
                    .notification()
                    .builder()
                    .title(title)
                    .body(body)
                    .show()
                    .map_err(|_| TaskExecutionError::Failed)
            }
            TaskAction::AiPrompt { prompt } => {
                let (engine, configs, active) = {
                    let runtime = self.ai.lock().map_err(|_| TaskExecutionError::Failed)?;
                    let configs: Vec<_> =
                        runtime.fallback_chain().into_iter().map(|(_, config)| config).collect();
                    if configs.is_empty() {
                        return Err(TaskExecutionError::Failed);
                    }
                    (
                        runtime.engine.clone(),
                        configs,
                        runtime.begin_request().map_err(|_| TaskExecutionError::Failed)?,
                    )
                };
                let messages = [wall_e_adapter_ai::AiMessage::new(
                    wall_e_adapter_ai::AiRole::User,
                    prompt.as_str(),
                )];
                let result = tokio::select! {
                    _ = cancellation.cancelled() => Err(wall_e_adapter_ai::AiProviderError::Cancelled),
                    _ = active.cancelled() => Err(wall_e_adapter_ai::AiProviderError::Cancelled),
                    result = engine.complete_with_fallback(&configs, &messages, &active) => result,
                };
                if let Ok(runtime) = self.ai.lock() {
                    runtime.finish_request();
                }
                result.map(|_| ()).map_err(|_| TaskExecutionError::Failed)
            }
            TaskAction::SyntheticMessenger { account_id, chat_id, body } => {
                if cancellation.is_cancelled() {
                    return Err(TaskExecutionError::Cancelled);
                }
                self.mvp
                    .lock()
                    .map_err(|_| TaskExecutionError::Failed)?
                    .send_message(account_id.as_str(), chat_id.as_str(), body)
                    .map(|_| ())
                    .map_err(|_| TaskExecutionError::PermissionDenied)
            }
        }
    }
}
