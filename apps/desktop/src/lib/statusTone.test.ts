import { describe, expect, it } from "vitest";
import { statusTone, taskRunTone, type StatusTone } from "./statusTone";

const cases: Array<[string | null | undefined, StatusTone]> = [
  // Accounts and connections
  ["connected", "connected"],
  ["disconnected", "disconnected"],
  ["auth_required", "pending"],
  ["revoked", "error"],
  ["blocked", "error"],
  ["Telegram · connected", "connected"],
  // TDLib authorization and connection states
  ["ready", "connected"],
  ["wait_phone_number", "pending"],
  ["wait_tdlib_parameters", "pending"],
  ["closed", "disconnected"],
  ["logging_out", "disconnected"],
  ["failed", "error"],
  ["connecting_to_proxy", "pending"],
  ["waiting_for_network", "pending"],
  // Runtime diagnostics
  ["ready_for_authorization", "connected"],
  ["waiting_for_storage", "pending"],
  ["configuration_unavailable", "error"],
  ["unavailable", "error"],
  ["available", "connected"],
  ["not registered", "disconnected"],
  ["registered", "connected"],
  ["Not checked", "disconnected"],
  ["closed (explicit approval required)", "disconnected"],
  ["open (debug approval detected)", "connected"],
  // Synthetic accounts
  ["not_configured", "disconnected"],
  ["waiting_code", "pending"],
  // Tasks
  ["enabled", "connected"],
  ["disabled", "disconnected"],
  ["cancelled", "disconnected"],
  // Messenger availability and badges
  ["Official onboarding required", "pending"],
  ["Not available in this build", "disconnected"],
  ["Synthetic only", "disconnected"],
  // Runtime pill wording
  ["Emergency stop", "error"],
  ["Automation paused", "pending"],
  ["Runtime ready", "connected"],
  // Empty and unknown values fall back to neutral
  [null, "disconnected"],
  ["", "disconnected"],
  ["something new", "disconnected"],
];

describe("statusTone", () => {
  it.each(cases)("%s → %s", (value, expected) => {
    expect(statusTone(value)).toBe(expected);
  });
});

describe("taskRunTone", () => {
  it("treats a running execution as in progress and keeps other run states", () => {
    expect(taskRunTone("running")).toBe("pending");
    expect(taskRunTone("succeeded")).toBe("connected");
    expect(taskRunTone("failed")).toBe("error");
    expect(taskRunTone("interrupted")).toBe("error");
    expect(taskRunTone("cancelled")).toBe("disconnected");
  });
});
