import { describe, expect, it } from "vitest";
import { NAV_ITEMS, pageTitle } from "./navigation";

describe("desktop navigation", () => {
  it("keeps the product sections as separate destinations", () => {
    expect(NAV_ITEMS.slice(0, 10).map((item) => item.id)).toEqual([
      "overview",
      "assistant",
      "accounts",
      "chats",
      "ai-models",
      "tasks",
      "automation",
      "workflows",
      "activity",
      "settings",
    ]);
    expect(pageTitle("telegram-authorization")).toBe("Telegram authorization");
    expect(pageTitle("developer-tools")).toBe("Developer Tools");
    expect(new Set(NAV_ITEMS.map((item) => item.id)).size).toBe(
      NAV_ITEMS.length,
    );
  });
});
