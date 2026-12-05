import { invoke } from "@tauri-apps/api/core";
import type { RuntimeSettings, RuntimeStatus } from "./status";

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
