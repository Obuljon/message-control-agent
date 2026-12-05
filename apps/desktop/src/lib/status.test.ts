import { describe, expect, it } from "vitest";
import { fallbackStatus, modeLabel } from "./status";

describe("foundation status", () => {
  it("defaults to a fail-closed mock mode", () => {
    expect(fallbackStatus.mode).toBe("mock_only");
    expect(fallbackStatus.automation_paused).toBe(true);
    expect(fallbackStatus.active_accounts).toBe(0);
  });

  it("uses a user-facing mock label", () => {
    expect(modeLabel("mock_only")).toBe("Mock-only");
  });
});
