import { describe, expect, it } from "vitest";
import { HOVER_DELAY_MS, placeInfoTip } from "./infoTip";

describe("placeInfoTip", () => {
  const rect = (left: number, top: number) => ({ left, top, bottom: top + 18, width: 18 });

  it("centres the explanation under the button", () => {
    expect(placeInfoTip(rect(491, 100), 1280, 720)).toEqual({ left: 350, width: 300, top: 126 });
  });

  it("stays inside the window near the edges", () => {
    expect(placeInfoTip(rect(2, 100), 1280, 720).left).toBe(8);
    expect(placeInfoTip(rect(1260, 100), 1280, 720).left).toBe(1280 - 300 - 8);
  });

  it("opens above the button near the bottom edge", () => {
    const placement = placeInfoTip(rect(491, 650), 1280, 720);
    expect(placement.top).toBeUndefined();
    expect(placement.bottom).toBe(720 - 650 + 8);
  });

  it("narrows in a small window", () => {
    expect(placeInfoTip(rect(100, 100), 200, 720).width).toBe(184);
  });

  it("waits two seconds on hover", () => {
    expect(HOVER_DELAY_MS).toBe(2000);
  });
});
