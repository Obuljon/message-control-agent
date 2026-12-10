/**
 * Maps any runtime, account, task or diagnostic state string onto the four
 * status colours used across the UI. Rendering (bar or dot) is done in CSS via
 * a `data-status` attribute; this module only classifies.
 */
export type StatusTone = "connected" | "pending" | "error" | "disconnected";

// Checked in order: negative and neutral words must win over positive
// substrings ("disconnected", "not registered", "not available").
const ERROR =
  /\b(error|errors|failed|failure|revoked|blocked|denied|unavailable|invalid|interrupted|emergency)\b/;
const DISCONNECTED =
  /\b(not|disconnected|closed|closing|logging out|stopped|disabled|cancelled|canceled|archived|draft|none|absent|offline|idle|unknown|synthetic)\b/;
const PENDING =
  /\b(wait|waiting|pending|starting|connecting|updating|required|onboarding|paused|scheduled|retrying|proxy)\b/;
const CONNECTED =
  /\b(connected|ready|running|enabled|succeeded|success|available|registered|authenticated|active|open|verified|supported|isolated|present)\b/;

export function statusTone(value: string | null | undefined): StatusTone {
  const text = (value ?? "").toLowerCase().replace(/[_-]+/g, " ").trim();
  if (!text) return "disconnected";
  if (ERROR.test(text)) return "error";
  if (DISCONNECTED.test(text)) return "disconnected";
  if (PENDING.test(text)) return "pending";
  if (CONNECTED.test(text)) return "connected";
  return "disconnected";
}

/** Task runs: a running execution is in progress, not a healthy connection. */
export function taskRunTone(state: string): StatusTone {
  return state === "running" ? "pending" : statusTone(state);
}
