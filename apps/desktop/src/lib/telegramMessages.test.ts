import { describe, expect, it } from "vitest";
import type { TelegramClientMessage } from "./runtime";
import { mergeIncomingMessages, orderMessages } from "./telegramMessages";

function message(
  message_id: string,
  timestamp_ms: number,
  overrides: Partial<TelegramClientMessage> = {},
): TelegramClientMessage {
  return {
    message_id,
    chat_id: "42",
    sender_id: "9",
    text: `synthetic ${message_id}`,
    timestamp_ms,
    outgoing: false,
    kind: "text",
    media_name: null,
    reply_to_message_id: null,
    ...overrides,
  };
}

const ids = (messages: TelegramClientMessage[]) => messages.map((item) => item.message_id);

describe("telegram message ordering", () => {
  it("orders newest-first TDLib history oldest-first", () => {
    expect(ids(orderMessages([message("3", 3000), message("2", 2000), message("1", 1000)]))).toEqual([
      "1",
      "2",
      "3",
    ]);
  });

  it("breaks timestamp ties by numeric message id beyond float precision", () => {
    const ordered = orderMessages([
      message("9007199254740993", 1000),
      message("999", 1000),
      message("9007199254740992", 1000),
    ]);
    expect(ids(ordered)).toEqual(["999", "9007199254740992", "9007199254740993"]);
  });
});

describe("merging live messages", () => {
  it("appends new messages for the open chat in order", () => {
    const merged = mergeIncomingMessages([message("1", 1000)], [message("2", 2000)], "42");
    expect(ids(merged)).toEqual(["1", "2"]);
  });

  it("ignores messages for other chats", () => {
    const current = [message("1", 1000)];
    const merged = mergeIncomingMessages(current, [message("5", 5000, { chat_id: "77" })], "42");
    expect(merged).toBe(current);
  });

  it("replaces a message that is already shown instead of duplicating it", () => {
    const merged = mergeIncomingMessages(
      [message("1", 1000, { text: "old" })],
      [message("1", 1000, { text: "edited" })],
      "42",
    );
    expect(merged).toHaveLength(1);
    expect(merged[0].text).toBe("edited");
  });
});
