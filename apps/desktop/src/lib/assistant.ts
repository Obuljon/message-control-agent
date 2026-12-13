import type { MessageKey, Translate } from "./i18n";
import type {
  AssistantCandidate,
  AssistantEntry,
  AssistantClient,
  AssistantDraft,
  AssistantSchedule,
  DraftKind,
} from "./runtime";

/** What the window tells Rust on every call: time zone and language. */
export function assistantClient(language: string, now: Date = new Date()): AssistantClient {
  const name = Intl.DateTimeFormat().resolvedOptions().timeZone || "Asia/Tashkent";
  return { zone: { name, offset_minutes: -now.getTimezoneOffset() }, language };
}

export const KIND_LABEL: Record<DraftKind, MessageKey> = {
  check_in: "Assignment and reminders",
  conversation: "Conversation with a person (AI)",
  notification: "Desktop notification",
};

const WEEKDAY_KEYS: MessageKey[] = [
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
  "Sunday",
];

export function weekdayKey(day: number | null | undefined): MessageKey | null {
  return day && day >= 1 && day <= 7 ? WEEKDAY_KEYS[day - 1] : null;
}

/** A schedule in plain words, e.g. "Every day at 09:00". */
export function scheduleText(schedule: AssistantSchedule, t: Translate): string {
  const time = schedule.time ?? "";
  switch (schedule.repeat) {
    case "once":
      return t("Once on {date} at {time}", { date: schedule.date ?? "?", time: time || "?" });
    case "daily":
      return t("Every day at {time}", { time: time || "?" });
    case "weekly": {
      const day = weekdayKey(schedule.weekday);
      return t("Every {day} at {time}", { day: day ? t(day) : "?", time: time || "?" });
    }
    case "hourly":
      return t("Every {hours} hours", { hours: schedule.every_hours ?? "?" });
    default:
      return t("Not set yet");
  }
}

/** A whole number typed in a form field, or null when it is not one. */
export function wholeNumber(value: string): number | null {
  const trimmed = value.trim();
  return /^\d{1,6}$/.test(trimmed) ? Number(trimmed) : null;
}

export function candidateDetails(candidate: AssistantCandidate, locale: string): string {
  const parts: string[] = [];
  if (candidate.username) parts.push(`@${candidate.username}`);
  if (candidate.last_message_ms)
    parts.push(new Date(candidate.last_message_ms).toLocaleDateString(locale));
  return parts.join(" · ");
}

/** A draft's heading: its name, else its kind. */
export function draftTitle(draft: AssistantDraft, t: Translate): string {
  if (draft.name.trim()) return draft.name;
  return draft.kind ? t(KIND_LABEL[draft.kind]) : t("New task");
}

/** Whether the draft has a person or group that still needs the owner. */
export function needsChoice(draft: AssistantDraft): boolean {
  const refs = [...draft.people, ...(draft.group ? [draft.group] : [])];
  return refs.some((ref) => ref.state === "choose" || ref.state === "not_found");
}

/** Confirmation notices disappear after this long. */
export const AUTO_DISMISS_MS = 7_000;

/** Notices with a close button that also close on their own. */
export function isDismissible(entry: Pick<AssistantEntry, "role" | "kind">): boolean {
  return entry.role === "notice" && entry.kind === "created";
}
