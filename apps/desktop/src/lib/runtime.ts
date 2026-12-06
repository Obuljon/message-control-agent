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
