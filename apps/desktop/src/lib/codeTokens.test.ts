import { describe, expect, it } from "vitest";
import { codeSegments } from "./codeTokens";

describe("codeSegments", () => {
  it("marks error codes and state identifiers as code", () => {
    expect(
      codeSegments(
        "TELEGRAM_CLIENT_NOT_REGISTERED: start again · state wait_tdlib_parameters",
      ),
    ).toEqual([
      { text: "TELEGRAM_CLIENT_NOT_REGISTERED", code: true },
      { text: ": start again · state ", code: false },
      { text: "wait_tdlib_parameters", code: true },
    ]);
  });

  it("marks TDLib type names but leaves ordinary words alone", () => {
    expect(codeSegments("TDLib sent authorizationStateWaitCode")).toEqual([
      { text: "TDLib sent ", code: false },
      { text: "authorizationStateWaitCode", code: true },
    ]);
    expect(codeSegments("Live Telegram authorization is disabled.")).toEqual([
      { text: "Live Telegram authorization is disabled.", code: false },
    ]);
  });

  it("keeps variable names such as WALLE_ENABLE_TELEGRAM_AUTHORIZATION as code", () => {
    expect(codeSegments("must set WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1")).toEqual([
      { text: "must set ", code: false },
      { text: "WALLE_ENABLE_TELEGRAM_AUTHORIZATION", code: true },
      { text: "=1", code: false },
    ]);
  });
});
