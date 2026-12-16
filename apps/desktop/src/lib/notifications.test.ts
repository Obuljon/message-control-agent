import { describe, expect, it } from "vitest";
import { unreadCount } from "./notifications";
import type { AutoReplyLogEntry } from "./runtime";

const entry = (at_ms: number, outcome: AutoReplyLogEntry["outcome"]): AutoReplyLogEntry => ({
  at_ms,
  account_id: "a",
  chat_id: "42",
  chat_title: "Synthetic friend",
  outcome,
  detail: "",
  text: null,
  connection_label: null,
  model: null,
});

describe("unreadCount", () => {
  it("counts only entries newer than the last opening", () => {
    const entries = [entry(30, "sent"), entry(20, "failed"), entry(10, "sent")];
    expect(unreadCount(entries, 0)).toBe(3);
    expect(unreadCount(entries, 15)).toBe(2);
    expect(unreadCount(entries, 30)).toBe(0);
  });

  it("does not count skipped attempts", () => {
    expect(unreadCount([entry(5, "skipped"), entry(6, "asked_owner")], 0)).toBe(1);
  });
});
