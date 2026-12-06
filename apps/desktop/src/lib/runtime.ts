import { invoke } from "@tauri-apps/api/core";
import type { RuntimeSettings, RuntimeStatus } from "./status";

export type MaxAccountStatus = {
  configured: boolean;
  state: "credential_saved" | "connected" | "auth_required" | "permission_denied" | "unavailable" | "failed";
};

export type TelegramStatus = {
  integration: "official_tdlib";
  native_transport: "library_unavailable" | "library_available";
  native_client: "not_checked" | "verified" | "verification_failed";
  tdlib_version: string | null;
  credential_vault: "available" | "unavailable";
  protected_storage: "starting" | "available" | "unavailable";
  security_ready: boolean;
  state: "disabled" | "waiting_for_storage" | "ready_for_authorization" | "blocked" | "stopped";
  authorization: "required" | "disabled";
  authenticated: boolean;
  account: string | null;
  capabilities: ["user_authorization", "chat_discovery", "incoming_updates", "authorized_text"];
  message: string;
};

export type SyntheticAuthorizationState = "not_configured" | "waiting_phone_number" | "waiting_code" | "ready" | "disconnected";

export type SyntheticTelegramAccount = {
  id: string;
  label: string;
  authorization: SyntheticAuthorizationState;
  synthetic: true;
};

export type SyntheticChat = {
  id: string;
  account_id: string;
  title: string;
  preview: string;
};

export type SyntheticMessage = {
  id: string;
  chat_id: string;
  sender: string;
  body: string;
  direction: "inbound" | "outbound";
  synthetic: true;
};

export type SyntheticAuthorizationStatus = {
  account_id: string;
  authorization: SyntheticAuthorizationState;
  message: string;
};

export type AiProviderSettings = {
  provider: "mock" | "local" | "open_ai_compatible";
  endpoint: string;
  model: string;
  enabled: false;
  api_key_configured: false;
};

export function getRuntimeStatus(): Promise<RuntimeStatus> {
  return invoke<RuntimeStatus>("get_runtime_status");
}

export function getRuntimeSettings(): Promise<RuntimeSettings> {
  return invoke<RuntimeSettings>("get_runtime_settings");
}

export function setRuntimeSettings(settings: RuntimeSettings): Promise<RuntimeSettings> {
  return invoke<RuntimeSettings>("set_runtime_settings", { settings });
}

export function setAutostart(enabled: boolean): Promise<RuntimeSettings> {
  return invoke<RuntimeSettings>("set_autostart", { enabled });
}

export function updateRuntimeStatus(
  command: "pause_automation" | "resume_automation" | "emergency_stop" | "reset_emergency_stop",
): Promise<RuntimeStatus> {
  return invoke<RuntimeStatus>(command);
}

export function saveMaxCredential(accountId: string, token: string): Promise<MaxAccountStatus> {
  return invoke<MaxAccountStatus>("save_max_credential", { accountId, token });
}

export function testMaxConnection(accountId: string): Promise<MaxAccountStatus> {
  return invoke<MaxAccountStatus>("test_max_connection", { accountId });
}

export function deleteMaxCredential(accountId: string): Promise<MaxAccountStatus> {
  return invoke<MaxAccountStatus>("delete_max_credential", { accountId });
}

export function getTelegramStatus(): Promise<TelegramStatus> {
  return invoke<TelegramStatus>("get_telegram_status");
}

export function getSyntheticTelegramAccounts(): Promise<SyntheticTelegramAccount[]> {
  return invoke<SyntheticTelegramAccount[]>("get_synthetic_telegram_accounts");
}

export function startSyntheticTelegramAuthorization(accountId: string): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>("start_synthetic_telegram_authorization", { accountId });
}

export function submitSyntheticTelegramPhone(accountId: string, phone: string): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>("submit_synthetic_telegram_phone", { accountId, phone });
}

export function submitSyntheticTelegramCode(accountId: string, code: string): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>("submit_synthetic_telegram_code", { accountId, code });
}

export function disconnectSyntheticTelegram(accountId: string): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>("disconnect_synthetic_telegram", { accountId });
}

export function getSyntheticChats(accountId: string): Promise<SyntheticChat[]> {
  return invoke<SyntheticChat[]>("get_synthetic_chats", { accountId });
}

export function getSyntheticMessages(accountId: string, chatId: string): Promise<SyntheticMessage[]> {
  return invoke<SyntheticMessage[]>("get_synthetic_messages", { accountId, chatId });
}

export function sendSyntheticMessage(accountId: string, chatId: string, body: string): Promise<SyntheticMessage> {
  return invoke<SyntheticMessage>("send_synthetic_message", { accountId, chatId, body });
}

export function getAiProviderSettings(): Promise<AiProviderSettings> {
  return invoke<AiProviderSettings>("get_ai_provider_settings");
}

export function setAiProviderSettings(settings: AiProviderSettings): Promise<AiProviderSettings> {
  return invoke<AiProviderSettings>("set_ai_provider_settings", { settings });
}
