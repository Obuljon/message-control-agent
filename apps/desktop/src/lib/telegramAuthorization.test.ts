import { describe, expect, it } from "vitest";
import {
  authorizationStateExplanation,
  authorizationView,
} from "./telegramAuthorization";

describe("Telegram authorization presentation", () => {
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
    expect(
      authorizationView("closed", "phone", true, false, false, false),
    ).toBe("cancelled");
    expect(authorizationView("closed", "qr", true, false, true, false)).toBe(
      "cancelled",
    );
    expect(authorizationView("failed", "qr", true, false, false, false)).toBe(
      "error",
    );
    expect(authorizationStateExplanation("wait_password")).toContain("Waiting");
  });
});
