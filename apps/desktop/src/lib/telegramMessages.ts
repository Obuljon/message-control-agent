import type { TelegramClientMessage } from "./runtime";

// Telegram message IDs are decimal int64 strings: compare them as numbers
// without losing precision (longer digit strings are larger).
function compareIds(left: string, right: string): number {
  if (left.length !== right.length) return left.length - right.length;
  return left < right ? -1 : left > right ? 1 : 0;
}

export function compareMessages(
  left: TelegramClientMessage,
  right: TelegramClientMessage,
): number {
  return (
    left.timestamp_ms - right.timestamp_ms ||
    compareIds(left.message_id, right.message_id)
  );
}

/** TDLib returns history newest-first; the conversation reads oldest-first. */
export function orderMessages(
  messages: readonly TelegramClientMessage[],
): TelegramClientMessage[] {
  return [...messages].sort(compareMessages);
}

/**
 * Merge live messages into the open conversation. Messages for other chats
 * are ignored; a message already shown is replaced by its newer copy.
 */
export function mergeIncomingMessages(
  current: readonly TelegramClientMessage[],
  incoming: readonly TelegramClientMessage[],
  chatId: string,
): TelegramClientMessage[] {
  const relevant = incoming.filter((message) => message.chat_id === chatId);
  if (relevant.length === 0) return current as TelegramClientMessage[];
  const byId = new Map(current.map((message) => [message.message_id, message]));
  for (const message of relevant) byId.set(message.message_id, message);
  return orderMessages([...byId.values()]);
}

/** A message typed in the composer that Telegram has not echoed back yet. */
export type PendingTelegramMessage = {
  local_id: string;
  chat_id: string;
  text: string;
  sent_at_ms: number;
  state: "sending" | "failed";
};

export type DisplayTelegramMessage = TelegramClientMessage & {
  local_state?: PendingTelegramMessage["state"];
};

// Local and Telegram clocks differ; an echo can carry an earlier timestamp.
const ECHO_CLOCK_SKEW_MS = 120_000;

/**
 * Pending messages that Telegram has not yet returned as outgoing messages.
 * Each server message confirms at most one pending message with the same
 * chat and text. Failed messages are never confirmed.
 */
export function unconfirmedPending(
  pending: readonly PendingTelegramMessage[],
  server: readonly TelegramClientMessage[],
): PendingTelegramMessage[] {
  const used = new Set<string>();
  return pending.filter((item) => {
    if (item.state === "failed") return true;
    const echo = server.find(
      (message) =>
        message.outgoing &&
        !used.has(message.message_id) &&
        message.chat_id === item.chat_id &&
        message.text === item.text &&
        message.timestamp_ms >= item.sent_at_ms - ECHO_CLOCK_SKEW_MS,
    );
    if (echo) used.add(echo.message_id);
    return !echo;
  });
}

/** Server messages plus this chat's unconfirmed pending ones, oldest-first. */
export function displayMessages(
  server: readonly TelegramClientMessage[],
  pending: readonly PendingTelegramMessage[],
  chatId: string,
): DisplayTelegramMessage[] {
  const local: DisplayTelegramMessage[] = unconfirmedPending(pending, server)
    .filter((item) => item.chat_id === chatId)
    .map((item) => ({
      message_id: item.local_id,
      chat_id: item.chat_id,
      sender_id: "",
      text: item.text,
      timestamp_ms: item.sent_at_ms,
      outgoing: true,
      kind: "text",
      media_name: null,
      reply_to_message_id: null,
      local_state: item.state,
    }));
  // Pending messages always follow the server history they were sent after.
  return [...orderMessages(server), ...local];
}

/** `unconfirmedPending`, keeping the same array when nothing was confirmed. */
export function confirmPending(
  pending: PendingTelegramMessage[],
  server: readonly TelegramClientMessage[],
): PendingTelegramMessage[] {
  const left = unconfirmedPending(pending, server);
  return left.length === pending.length ? pending : left;
}
