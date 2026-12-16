import type { AutoReplyLogEntry } from "./runtime";

/** New notifications since the bell was last opened; skipped attempts are
 * listed but never counted. */
export function unreadCount(entries: AutoReplyLogEntry[], seenAt: number): number {
  return entries.filter((entry) => entry.outcome !== "skipped" && entry.at_ms > seenAt).length;
}
