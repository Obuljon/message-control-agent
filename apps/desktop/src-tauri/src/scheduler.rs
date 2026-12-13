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
        task_id: &wall_e_core::TaskId,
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
                let messages = vec![wall_e_adapter_ai::AiMessage::new(
                    wall_e_adapter_ai::AiRole::User,
                    prompt.as_str(),
                )];
                // Runs through the AI pool (ADR-0036); the task's own token
                // cancels the request too.
                crate::run_ai_request_with(
                    &self.ai,
                    messages,
                    crate::AiRequestOptions { parent: Some(cancellation), ..Default::default() },
                )
                .await
                .map(|_| ())
                .map_err(|error| {
                    if cancellation.is_cancelled() {
                        TaskExecutionError::Cancelled
                    } else {
                        TaskExecutionError::FailedWith(String::from(error))
                    }
                })
            }
            TaskAction::TelegramMission {
                account_id,
                chat_id,
                chat_title: _,
                goal,
                opening,
                max_messages,
                duration_hours,
                nudge_hours,
            } => crate::telegram_missions::start(
                &self.app,
                crate::telegram_missions::MissionStart {
                    account_id,
                    chat_id,
                    goal,
                    opening,
                    max_messages: *max_messages,
                    duration_hours: *duration_hours,
                    nudge_hours: *nudge_hours,
                },
            )
            .await
            .map(|_| ())
            .map_err(TaskExecutionError::FailedWith),
            TaskAction::TelegramCheckIn { goal, .. } => {
                let name: String =
                    goal.lines().next().unwrap_or_default().chars().take(60).collect();
                crate::telegram_check_ins::start(&self.app, task_id, name, action)
                    .await
                    .map_err(TaskExecutionError::FailedWith)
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
