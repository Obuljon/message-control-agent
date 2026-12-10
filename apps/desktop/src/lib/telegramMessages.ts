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
