use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SyntheticAuthorizationState {
    NotConfigured,
    WaitingPhoneNumber,
    WaitingCode,
    Ready,
    Disconnected,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct SyntheticTelegramAccount {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) authorization: SyntheticAuthorizationState,
    pub(crate) synthetic: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct SyntheticChat {
    pub(crate) id: String,
    pub(crate) account_id: String,
    pub(crate) title: String,
    pub(crate) preview: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct SyntheticMessage {
    pub(crate) id: String,
    pub(crate) chat_id: String,
    pub(crate) sender: String,
    pub(crate) body: String,
    pub(crate) direction: String,
    pub(crate) synthetic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AiProviderKind {
    Mock,
    Local,
    OpenAiCompatible,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct AiProviderSettings {
    pub(crate) provider: AiProviderKind,
    pub(crate) endpoint: String,
    pub(crate) model: String,
    pub(crate) enabled: bool,
    pub(crate) api_key_configured: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct SyntheticAuthorizationStatus {
    pub(crate) account_id: String,
    pub(crate) authorization: SyntheticAuthorizationState,
    pub(crate) message: String,
}

#[derive(Debug)]
pub(crate) struct MvpState {
    accounts: BTreeMap<String, SyntheticTelegramAccount>,
    chats: BTreeMap<String, SyntheticChat>,
    messages: BTreeMap<String, Vec<SyntheticMessage>>,
    ai: AiProviderSettings,
    next_message_id: u64,
}

impl Default for AiProviderSettings {
    fn default() -> Self {
        Self {
            provider: AiProviderKind::Mock,
            endpoint: String::new(),
            model: "synthetic-demo".to_owned(),
            enabled: false,
            api_key_configured: false,
        }
    }
}

impl Default for MvpState {
    fn default() -> Self {
        let mut state = Self {
            accounts: BTreeMap::new(),
            chats: BTreeMap::new(),
            messages: BTreeMap::new(),
            ai: AiProviderSettings::default(),
            next_message_id: 1,
        };
        state.accounts.insert(
            "synthetic-demo".to_owned(),
            SyntheticTelegramAccount {
                id: "synthetic-demo".to_owned(),
                label: "Synthetic demo account".to_owned(),
                authorization: SyntheticAuthorizationState::Ready,
                synthetic: true,
            },
        );
        state.accounts.insert(
            "synthetic-authorization".to_owned(),
            SyntheticTelegramAccount {
                id: "synthetic-authorization".to_owned(),
                label: "Synthetic authorization flow".to_owned(),
                authorization: SyntheticAuthorizationState::NotConfigured,
                synthetic: true,
            },
        );
        state.add_chat("synthetic-demo", "Alice (synthetic)", "Ready for a local demo message.");
        state.add_chat("synthetic-demo", "WALL-E test room", "Synthetic messages stay in memory.");
        state.add_message(
            "synthetic-demo-chat-1",
            "Alice (synthetic)",
            "Hello from the local WALL-E demo.",
            "inbound",
        );
        state
    }
}

impl MvpState {
    pub(crate) fn accounts(&self) -> Vec<SyntheticTelegramAccount> {
        self.accounts.values().cloned().collect()
    }

    pub(crate) fn start_authorization(
        &mut self,
        account_id: &str,
    ) -> Result<SyntheticAuthorizationStatus, String> {
        let account = self.account_mut(account_id)?;
        if !matches!(
            account.authorization,
            SyntheticAuthorizationState::NotConfigured | SyntheticAuthorizationState::Disconnected
        ) {
            return Err("synthetic authorization is already in progress or ready".to_owned());
        }
        account.authorization = SyntheticAuthorizationState::WaitingPhoneNumber;
        Ok(self.authorization_status(account_id, "Enter the synthetic phone number to continue."))
    }

    pub(crate) fn submit_phone(
        &mut self,
        account_id: &str,
        phone: &str,
    ) -> Result<SyntheticAuthorizationStatus, String> {
        let account = self.account_mut(account_id)?;
        if account.authorization != SyntheticAuthorizationState::WaitingPhoneNumber {
            return Err("the synthetic flow is not waiting for a phone number".to_owned());
        }
        if phone != "+15550001111" {
            return Err("use the documented synthetic phone +15550001111".to_owned());
        }
        account.authorization = SyntheticAuthorizationState::WaitingCode;
        Ok(self.authorization_status(account_id, "Enter the synthetic code 12345."))
    }

    pub(crate) fn submit_code(
        &mut self,
        account_id: &str,
        code: &str,
    ) -> Result<SyntheticAuthorizationStatus, String> {
        let account = self.account_mut(account_id)?;
        if account.authorization != SyntheticAuthorizationState::WaitingCode {
            return Err("the synthetic flow is not waiting for a code".to_owned());
        }
        if code != "12345" {
            return Err("use the documented synthetic code 12345".to_owned());
        }
        account.authorization = SyntheticAuthorizationState::Ready;
        Ok(self.authorization_status(account_id, "Synthetic authorization is ready."))
    }

    pub(crate) fn disconnect(
        &mut self,
        account_id: &str,
    ) -> Result<SyntheticAuthorizationStatus, String> {
        let account = self.account_mut(account_id)?;
        account.authorization = SyntheticAuthorizationState::Disconnected;
        Ok(self.authorization_status(account_id, "Synthetic account disconnected."))
    }

    pub(crate) fn chats(&self, account_id: &str) -> Result<Vec<SyntheticChat>, String> {
        let account = self.account(account_id)?;
        if account.authorization != SyntheticAuthorizationState::Ready {
            return Ok(Vec::new());
        }
        Ok(self.chats.values().filter(|chat| chat.account_id == account_id).cloned().collect())
    }

    pub(crate) fn messages(
        &self,
        account_id: &str,
        chat_id: &str,
    ) -> Result<Vec<SyntheticMessage>, String> {
        let account = self.account(account_id)?;
        if account.authorization != SyntheticAuthorizationState::Ready {
            return Err("the synthetic account is not authorized".to_owned());
        }
        let chat = self.chat(chat_id)?;
        if chat.account_id != account_id {
            return Err("chat does not belong to the selected account".to_owned());
        }
        Ok(self.messages.get(chat_id).cloned().unwrap_or_default())
    }

    pub(crate) fn send_message(
        &mut self,
        account_id: &str,
        chat_id: &str,
        body: &str,
    ) -> Result<SyntheticMessage, String> {
        let account = self.account(account_id)?;
        if account.authorization != SyntheticAuthorizationState::Ready {
            return Err("the synthetic account is not authorized".to_owned());
        }
        let chat = self.chat(chat_id)?;
        if chat.account_id != account_id {
            return Err("chat does not belong to the selected account".to_owned());
        }
        let body = body.trim();
        if body.is_empty() || body.chars().count() > 4_096 || body.chars().any(char::is_control) {
            return Err("synthetic message text is invalid".to_owned());
        }
        let message = SyntheticMessage {
            id: format!("synthetic-message-{}", self.next_message_id),
            chat_id: chat_id.to_owned(),
            sender: "You (synthetic)".to_owned(),
            body: body.to_owned(),
            direction: "outbound".to_owned(),
            synthetic: true,
        };
        self.next_message_id += 1;
        self.messages.entry(chat_id.to_owned()).or_default().push(message.clone());
        Ok(message)
    }

    pub(crate) fn ai(&self) -> AiProviderSettings {
        self.ai.clone()
    }

    pub(crate) fn set_ai(
        &mut self,
        mut settings: AiProviderSettings,
    ) -> Result<AiProviderSettings, String> {
        if settings.enabled {
            return Err("AI processing is disabled until policy and consent review".to_owned());
        }
        if settings.endpoint.chars().count() > 2_048
            || settings.endpoint.chars().any(char::is_control)
        {
            return Err("provider endpoint is invalid".to_owned());
        }
        if settings.model.is_empty()
            || settings.model.chars().count() > 128
            || settings.model.chars().any(char::is_control)
        {
            return Err("provider model is invalid".to_owned());
        }
        settings.api_key_configured = false;
        self.ai = settings.clone();
        Ok(settings)
    }

    fn account(&self, account_id: &str) -> Result<&SyntheticTelegramAccount, String> {
        self.accounts.get(account_id).ok_or_else(|| "synthetic account was not found".to_owned())
    }

    fn account_mut(&mut self, account_id: &str) -> Result<&mut SyntheticTelegramAccount, String> {
        self.accounts
            .get_mut(account_id)
            .ok_or_else(|| "synthetic account was not found".to_owned())
    }

    fn chat(&self, chat_id: &str) -> Result<&SyntheticChat, String> {
        self.chats.get(chat_id).ok_or_else(|| "synthetic chat was not found".to_owned())
    }

    fn authorization_status(
        &self,
        account_id: &str,
        message: &str,
    ) -> SyntheticAuthorizationStatus {
        SyntheticAuthorizationStatus {
            account_id: account_id.to_owned(),
            authorization: self.accounts[account_id].authorization.clone(),
            message: message.to_owned(),
        }
    }

    fn add_chat(&mut self, account_id: &str, title: &str, preview: &str) {
        let index = self.chats.len() + 1;
        let id = format!("synthetic-demo-chat-{index}");
        self.chats.insert(
            id.clone(),
            SyntheticChat {
                id,
                account_id: account_id.to_owned(),
                title: title.to_owned(),
                preview: preview.to_owned(),
            },
        );
    }

    fn add_message(&mut self, chat_id: &str, sender: &str, body: &str, direction: &str) {
        self.messages.entry(chat_id.to_owned()).or_default().push(SyntheticMessage {
            id: format!("synthetic-fixture-{}", self.next_message_id),
            chat_id: chat_id.to_owned(),
            sender: sender.to_owned(),
            body: body.to_owned(),
            direction: direction.to_owned(),
            synthetic: true,
        });
        self.next_message_id += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_authorization_requires_the_documented_sequence() {
        let mut state = MvpState::default();
        let account = "synthetic-authorization";
        assert_eq!(
            state.start_authorization(account).unwrap().authorization,
            SyntheticAuthorizationState::WaitingPhoneNumber
        );
        assert!(state.submit_phone(account, "bad").is_err());
        assert_eq!(
            state.submit_phone(account, "+15550001111").unwrap().authorization,
            SyntheticAuthorizationState::WaitingCode
        );
        assert!(state.submit_code(account, "bad").is_err());
        assert_eq!(
            state.submit_code(account, "12345").unwrap().authorization,
            SyntheticAuthorizationState::Ready
        );
    }

    #[test]
    fn synthetic_chat_send_preserves_account_isolation() {
        let mut state = MvpState::default();
        assert!(
            state.send_message("synthetic-authorization", "synthetic-demo-chat-1", "x").is_err()
        );
        let message =
            state.send_message("synthetic-demo", "synthetic-demo-chat-1", "local").unwrap();
        assert_eq!(message.direction, "outbound");
        assert!(state.messages("synthetic-demo", "unknown-chat").is_err());
        assert!(state.messages("synthetic-authorization", "synthetic-demo-chat-1").is_err());
    }

    #[test]
    fn synthetic_chat_reads_are_denied_after_disconnect() {
        let mut state = MvpState::default();
        assert_eq!(state.chats("synthetic-demo").unwrap().len(), 2);

        state.disconnect("synthetic-demo").unwrap();

        assert!(state.chats("synthetic-demo").unwrap().is_empty());
        assert_eq!(
            state.messages("synthetic-demo", "synthetic-demo-chat-1"),
            Err("the synthetic account is not authorized".to_owned())
        );
    }

    #[test]
    fn ai_settings_cannot_enable_processing() {
        let mut state = MvpState::default();
        let mut settings = state.ai();
        settings.enabled = true;
        assert!(state.set_ai(settings).is_err());
    }
}
