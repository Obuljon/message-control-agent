import type { MessageKey, Translate } from "./i18n";
import type {
  AssistantCandidate,
  AssistantCommand,
  CommandRisk,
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

/** The word being typed after "/", or null when the input is not a command
 * still being named (no "/" at the start, or a space already typed). */
export function commandQuery(input: string): string | null {
  const match = /^\/(\S*)$/.exec(input.trimStart());
  return match ? match[1].toLowerCase() : null;
}

/** Commands for the "/" list: name or alias starting with the query first,
 * then those that only contain it. */
export function filterCommands(commands: AssistantCommand[], query: string): AssistantCommand[] {
  const q = query.toLowerCase();
  if (!q) return commands;
  const words = (command: AssistantCommand) => [command.name, command.alias ?? ""].filter(Boolean);
  const starts = commands.filter((command) => words(command).some((word) => word.startsWith(q)));
  const contains = commands.filter(
    (command) => !starts.includes(command) && words(command).some((word) => word.includes(q)),
  );
  return [...starts, ...contains];
}

/** What the input becomes when a command is picked from the list. */
export function commandText(command: AssistantCommand): string {
  return `/${command.alias ?? command.name} `;
}

/** Window event that asks the app shell to switch the theme. */
export const THEME_EVENT = "walle:theme";

/** Messages that may be sent while the assistant is still working: only
 * commands, so /stop and /pause always get through. */
export function sendableWhileWorking(text: string): boolean {
  return text.trim().startsWith("/");
}

/** The name being typed after "@" at the end of the input, or null. */
export function atQuery(input: string): string | null {
  const match = /(?:^|\s)@([^\s@]{0,40})$/.exec(input);
  return match ? match[1] : null;
}

/** The input with the trailing "@query" replaced by the picked token. */
export function insertPick(input: string, token: string): string {
  return input.replace(/@[^\s@]{0,40}$/, `${token} `);
}

/** Yes on a deletion works only after this delay (ADR-0039 point 3). */
export const DESTRUCTIVE_DELAY_MS = 3_000;

/** Button labels of a confirmation card by command and risk. */
export function confirmLabels(command: string, risk: CommandRisk): { yes: MessageKey; no: MessageKey } {
  if (command === "note") return { yes: "Save", no: "Cancel" };
  if (risk === "destructive") return { yes: "Delete", no: "Cancel" };
  if (risk === "people") return { yes: "Confirm", no: "Cancel" };
  return { yes: "Yes", no: "No" };
}

/** Whole seconds until Yes works on a card shown at `shownAt`; 0 = ready. */
export function confirmWait(risk: CommandRisk, shownAt: number, now: number): number {
  if (risk !== "destructive") return 0;
  return Math.max(0, Math.ceil((shownAt + DESTRUCTIVE_DELAY_MS - now) / 1000));
}

/** Whole seconds left until `dueMs`, never below 0. */
export function secondsLeft(dueMs: number, now: number): number {
  return Math.max(0, Math.ceil((dueMs - now) / 1000));
}

export const HISTORY_RESULT: Record<string, MessageKey> = {
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
  expired: "Expired",
};
