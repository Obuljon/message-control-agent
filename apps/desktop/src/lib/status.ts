export type RuntimeMode = "mock_only";

export type RuntimeStatus = {
  phase: string;
  mode: RuntimeMode;
  runtime_state: string;
  automation_paused: boolean;
  emergency_stop: boolean;
  background_active: boolean;
  autostart_enabled: boolean;
  close_to_tray: boolean;
  notifications_enabled: boolean;
  active_accounts: number;
  active_tasks: number;
  message: string;
};

export const fallbackStatus: RuntimeStatus = {
  phase: "Phase 3 — Always Active runtime",
  mode: "mock_only",
  runtime_state: "running",
  automation_paused: true,
  emergency_stop: false,
  background_active: false,
  autostart_enabled: false,
  close_to_tray: true,
  notifications_enabled: true,
  active_accounts: 0,
  active_tasks: 0,
  message: "Browser preview only. The Tauri runtime is not connected.",
};

export type RuntimeSettings = Pick<RuntimeStatus, "autostart_enabled" | "close_to_tray" | "notifications_enabled"> & {
  /** Global shortcut that opens the assistant; empty = off (ADR-0039). */
  assistant_shortcut?: string;
};

export function modeLabel(mode: RuntimeMode): string {
  return mode === "mock_only" ? "Mock-only" : mode;
}
