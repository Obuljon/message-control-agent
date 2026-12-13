import { describe, expect, it } from "vitest";
import { createAiAccessStore } from "./aiAccessStore";
import type { TelegramAiAccess } from "./runtime";

const access = (enabled: boolean): TelegramAiAccess => ({
  enabled,
  chats: [],
  auto_chats: [],
  off_chats: [],
  auto_reply: { enabled, delay_seconds: 20, marker: true, custom_prompt: "", everyone: false },
  decisions: {
    enabled: false,
    targets: [],
    holding_message: "",
    reminder_minutes: 30,
    rules: "",
    language: "uz",
  },
});

describe("aiAccessStore", () => {
  it("loads once and notifies subscribers of updates", async () => {
    let calls = 0;
    const store = createAiAccessStore(() => {
      calls += 1;
      return Promise.resolve(access(false));
    });
    let notified = 0;
    store.subscribe(() => {
      notified += 1;
    });
    await Promise.all([store.load(), store.load()]);
    expect(calls).toBe(1);
    expect(store.get()?.enabled).toBe(false);
    store.set(access(true));
    expect(store.get()?.auto_reply.enabled).toBe(true);
    expect(notified).toBe(2);
    await store.load(true);
    expect(calls).toBe(2);
  });

  it("stays empty when loading fails", async () => {
    const store = createAiAccessStore(() => Promise.reject(new Error("no desktop shell")));
    await store.load();
    expect(store.get()).toBeNull();
  });
});
