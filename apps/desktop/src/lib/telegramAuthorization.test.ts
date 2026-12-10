import { describe, expect, it } from "vitest";
import {
  authorizationErrorMessage,
  authorizationMethodAction,
  authorizationStateExplanation,
  authorizationView,
  shouldRenderAuthorizationStatusMessage,
} from "./telegramAuthorization";

describe("Telegram authorization presentation", () => {
  it("maps QR and phone controls to their intended start actions", () => {
    expect(authorizationMethodAction("qr", true)).toBe("start_qr");
    expect(authorizationMethodAction("phone", true)).toBe("start_phone");
    expect(authorizationMethodAction("qr", false)).toBe("blocked");
    expect(authorizationMethodAction("phone", false)).toBe("blocked");
  });

  it("keeps IPC errors visible while redacting credential-shaped values", () => {
    expect(
      authorizationErrorMessage("authorization failed: api_hash=secret-value"),
    ).toBe("authorization failed: api_hash: [redacted]");
    expect(authorizationErrorMessage(new Error("TDLib request failed"))).toBe(
      "TDLib request failed",
    );
    expect(authorizationErrorMessage({ reason: "hidden" })).toContain(
      "could not be updated",
    );
    expect(
      authorizationErrorMessage(
        "TELEGRAM_CLIENT_NOT_REGISTERED: start authorization again",
      ),
    ).toContain("TELEGRAM_CLIENT_NOT_REGISTERED");
  });

  it("keeps the gate closed and never treats an intermediate state as ready", () => {
    expect(
      authorizationView(
        "wait_phone_number",
        "phone",
        false,
        false,
        false,
        false,
      ),
    ).toBe("gate_disabled");
    expect(
      authorizationView("wait_code", "phone", true, false, false, false),
    ).toBe("code");
    expect(
      authorizationView("wait_phone_number", "qr", true, false, false, false),
    ).toBe("qr");
    expect(
      authorizationView(
        "wait_phone_number",
        "phone",
        true,
        false,
        false,
        false,
      ),
    ).toBe("phone");
    expect(authorizationView("ready", "qr", true, false, false, false)).toBe(
      "ready",
    );
    expect(shouldRenderAuthorizationStatusMessage("gate_disabled")).toBe(false);
    expect(shouldRenderAuthorizationStatusMessage("error")).toBe(true);
  });

  it("renders QR, confirmation, additional verification, cancellation and errors distinctly", () => {
    expect(authorizationView("closed", "qr", true, false, false, false)).toBe(
      "qr",
    );
    expect(
      authorizationView(
        "wait_other_device_confirmation",
        "qr",
        true,
        false,
        false,
        false,
      ),
    ).toBe("confirmation");
    expect(
      authorizationView(
        "wait_email_address",
        "phone",
        true,
        false,
        false,
        false,
      ),
    ).toBe("additional_verification");
    expect(authorizationView("closed", "phone", true, false, false, false)).toBe(
      "phone",
    );
    expect(authorizationView("closed", "qr", true, false, true, false)).toBe(
      "cancelled",
    );
    expect(authorizationView("failed", "qr", true, false, false, false)).toBe(
      "error",
    );
    expect(authorizationStateExplanation("wait_password")).toContain("Waiting");
  });
});
