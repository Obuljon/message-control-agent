import type { MessageKey } from "./i18n";
import type { MissionStatus, TaskAction, TelegramMission } from "./runtime";

/** Limits shared with the Rust validation of conversation tasks (ADR-0034). */
export const MISSION_LIMITS = {
  goal: 2000,
  opening: 1000,
  maxMessages: 30,
  maxHours: 168,
  maxNudgeHours: 72,
} as const;

export type MissionForm = {
  accountId: string;
  chatId: string;
  chatTitle: string;
  goal: string;
  opening: string;
  maxMessages: string;
  durationHours: string;
  nudgeHours: string;
};

export function defaultMissionForm(): MissionForm {
  return {
    accountId: "",
    chatId: "",
    chatTitle: "",
    goal: "",
    opening: "",
    maxMessages: "10",
    durationHours: "72",
    nudgeHours: "24",
  };
}

function wholeNumber(value: string): number | null {
  return /^\d+$/.test(value.trim()) ? Number(value.trim()) : null;
}

/** The first problem with the form, as a translation key; null when valid. */
export function validateMissionForm(form: MissionForm): MessageKey | null {
  if (!form.accountId || !form.chatId) return "Choose the Telegram chat.";
  if (!form.goal.trim()) return "Describe what the AI should talk about.";
  if (form.goal.length > MISSION_LIMITS.goal) return "The topic is too long (at most 2,000 characters).";
  if (form.opening.length > MISSION_LIMITS.opening)
    return "The first message is too long (at most 1,000 characters).";
  const max = wholeNumber(form.maxMessages);
  if (max === null || max < 1 || max > MISSION_LIMITS.maxMessages)
    return "AI messages must be between 1 and 30.";
  const hours = wholeNumber(form.durationHours);
  if (hours === null || hours < 1 || hours > MISSION_LIMITS.maxHours)
    return "Duration must be between 1 and 168 hours.";
  const nudge = wholeNumber(form.nudgeHours);
  if (nudge === null || nudge > MISSION_LIMITS.maxNudgeHours || (nudge > 0 && nudge >= hours))
    return "Follow-up must be 0 (off) or shorter than the duration, at most 72 hours.";
  return null;
}

export function missionAction(form: MissionForm): TaskAction {
  return {
    type: "telegram_mission",
    account_id: form.accountId,
    chat_id: form.chatId,
    chat_title: form.chatTitle.trim() || form.chatId,
    goal: form.goal.trim(),
    opening: form.opening.trim(),
    max_messages: Number(form.maxMessages),
    duration_hours: Number(form.durationHours),
    nudge_hours: Number(form.nudgeHours),
  };
}

export function missionFormFromAction(action: TaskAction): MissionForm | null {
  if (action.type !== "telegram_mission") return null;
  return {
    accountId: action.account_id,
    chatId: action.chat_id,
    chatTitle: action.chat_title,
    goal: action.goal,
    opening: action.opening,
    maxMessages: String(action.max_messages),
    durationHours: String(action.duration_hours),
    nudgeHours: String(action.nudge_hours),
  };
}

/** Inserts or replaces a mission; open ones first, then newest first. */
export function mergeMission(list: TelegramMission[], mission: TelegramMission): TelegramMission[] {
  const next = [mission, ...list.filter((item) => item.id !== mission.id)];
  return next.sort(
    (a, b) =>
      Number(isOpenMission(b.status)) - Number(isOpenMission(a.status)) || b.started_ms - a.started_ms,
  );
}

export function isOpenMission(status: MissionStatus): boolean {
  return status === "active" || status === "paused";
}

export const MISSION_STATUS: Record<MissionStatus, { label: MessageKey; tone: string }> = {
  active: { label: "In progress", tone: "connected" },
  paused: { label: "Waiting for you", tone: "pending" },
  done: { label: "Done", tone: "connected" },
  expired: { label: "Time is up", tone: "disconnected" },
  limit_reached: { label: "Message limit reached", tone: "disconnected" },
  stopped: { label: "Stopped", tone: "disconnected" },
  failed: { label: "Failed", tone: "error" },
};
