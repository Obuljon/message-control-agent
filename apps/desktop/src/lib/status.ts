export type RuntimeMode = "mock_only";

export type RuntimeStatus = {
  phase: string;
  mode: RuntimeMode;
  automation_paused: boolean;
  active_accounts: number;
  active_tasks: number;
  message: string;
};

export const fallbackStatus: RuntimeStatus = {
  phase: "Phase 0 — Foundation",
  mode: "mock_only",
  automation_paused: true,
  active_accounts: 0,
  active_tasks: 0,
  message: "Browser preview only. The Tauri runtime is not connected.",
};

export function modeLabel(mode: RuntimeMode): string {
  return mode === "mock_only" ? "Mock-only" : mode;
}
