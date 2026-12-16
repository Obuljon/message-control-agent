import type { MessageKey } from "./i18n";
import type {
  CheckInAnswerRule,
  CheckInRecipient,
  CheckInRound,
  CheckInRoundRecipient,
  CheckInRoundStatus,
  TaskAction,
} from "./runtime";

/** Limits shared with the Rust validation of check-ins (ADR-0037). */
export const CHECK_IN_LIMITS = {
  recipients: 50,
  goal: 2000,
  message: 2000,
  minMinutes: 15,
  maxMinutes: 1440,
  maxReminders: 3,
  maxCloseHours: 24,
} as const;

export type CheckInForm = {
  accountId: string;
  delivery: "group" | "direct";
  groupId: string;
  groupTitle: string;
  recipients: CheckInRecipient[];
  goal: string;
  message: string;
  checkAfterMinutes: string;
  reminders: string;
  intervalMinutes: string;
  answerRule: CheckInAnswerRule;
  closeAfterHours: string;
};

/** Owner defaults (ADR-0037): check after 3 h, 2 reminders 2 h apart. */
export function defaultCheckInForm(): CheckInForm {
  return {
    accountId: "",
    delivery: "group",
    groupId: "",
    groupTitle: "",
    recipients: [],
    goal: "",
    message: "",
    checkAfterMinutes: "180",
    reminders: "2",
    intervalMinutes: "120",
    answerRule: "reply_or_message",
    closeAfterHours: "20",
  };
}

function wholeNumber(value: string): number | null {
  return /^\d+$/.test(value.trim()) ? Number(value.trim()) : null;
}

/** The first problem with the form, as a translation key; null when valid. */
export function validateCheckInForm(form: CheckInForm): MessageKey | null {
  if (!form.accountId) return "Choose the Telegram account.";
  if (form.delivery === "group" && !form.groupId) return "Choose the group.";
  if (form.recipients.length === 0) return "Choose at least one person.";
  if (form.recipients.length > CHECK_IN_LIMITS.recipients) return "Choose at most 50 people.";
  if (!form.goal.trim()) return "Describe the work.";
  if (form.goal.length > CHECK_IN_LIMITS.goal) return "The description is too long (at most 2,000 characters).";
  if (form.message.length > CHECK_IN_LIMITS.message) return "The message is too long (at most 2,000 characters).";
  const check = wholeNumber(form.checkAfterMinutes);
  const interval = wholeNumber(form.intervalMinutes);
  if (check === null || check < CHECK_IN_LIMITS.minMinutes || check > CHECK_IN_LIMITS.maxMinutes)
    return "Check after 15 to 1,440 minutes.";
  if (interval === null || interval < CHECK_IN_LIMITS.minMinutes || interval > CHECK_IN_LIMITS.maxMinutes)
    return "Reminders must be 15 to 1,440 minutes apart.";
  const reminders = wholeNumber(form.reminders);
  if (reminders === null || reminders > CHECK_IN_LIMITS.maxReminders) return "Reminders must be between 0 and 3.";
  const close = wholeNumber(form.closeAfterHours);
  if (close === null || close < 1 || close > CHECK_IN_LIMITS.maxCloseHours)
    return "The round must last 1 to 24 hours.";
  const last = check + Math.max(0, reminders - 1) * interval;
  if (last >= close * 60) return "The check and every reminder must come before the round closes.";
  return null;
}

export function checkInAction(form: CheckInForm): TaskAction {
  return {
    type: "telegram_check_in",
    account_id: form.accountId,
    delivery:
      form.delivery === "group"
        ? { type: "group", chat_id: form.groupId, chat_title: form.groupTitle.trim() || form.groupId }
        : { type: "direct" },
    recipients: form.recipients.map((recipient) => ({ user_id: recipient.user_id, name: recipient.name.trim() })),
    goal: form.goal.trim(),
    message: form.message.trim(),
    check_after_minutes: Number(form.checkAfterMinutes),
    reminders: Number(form.reminders),
    reminder_interval_minutes: Number(form.intervalMinutes),
    answer_rule: form.answerRule,
    close_after_hours: Number(form.closeAfterHours),
  };
}

export function checkInFormFromAction(action: TaskAction): CheckInForm | null {
  if (action.type !== "telegram_check_in") return null;
  return {
    accountId: action.account_id,
    delivery: action.delivery.type,
    groupId: action.delivery.type === "group" ? action.delivery.chat_id : "",
    groupTitle: action.delivery.type === "group" ? action.delivery.chat_title : "",
    recipients: action.recipients,
    goal: action.goal,
    message: action.message,
    checkAfterMinutes: String(action.check_after_minutes),
    reminders: String(action.reminders),
    intervalMinutes: String(action.reminder_interval_minutes),
    answerRule: action.answer_rule,
    closeAfterHours: String(action.close_after_hours),
  };
}

/** Adds or removes one person, keeping the chosen order. */
/** Every member except the owner, administrators and bots (at most 50). */
export function everyoneButAdmins(
  members: { user_id: number; name: string; is_bot: boolean; is_admin: boolean }[],
): CheckInRecipient[] {
  return members
    .filter((member) => !member.is_bot && !member.is_admin)
    .slice(0, CHECK_IN_LIMITS.recipients)
    .map((member) => ({ user_id: member.user_id, name: member.name }));
}

export function toggleRecipient(list: CheckInRecipient[], person: CheckInRecipient): CheckInRecipient[] {
  return list.some((item) => item.user_id === person.user_id)
    ? list.filter((item) => item.user_id !== person.user_id)
    : [...list, person];
}

/** Inserts or replaces a round; open ones first, then newest first. */
export function mergeRound(list: CheckInRound[], round: CheckInRound): CheckInRound[] {
  const next = [round, ...list.filter((item) => item.id !== round.id)];
  return next.sort(
    (a, b) => Number(b.status === "open") - Number(a.status === "open") || b.started_ms - a.started_ms,
  );
}

export type RecipientState = "answered" | "waiting" | "not_delivered";

export function recipientState(recipient: CheckInRoundRecipient): RecipientState {
  if (recipient.error) return "not_delivered";
  return recipient.answered_ms !== null ? "answered" : "waiting";
}

export const ROUND_STATUS: Record<CheckInRoundStatus, { label: MessageKey; tone: string }> = {
  open: { label: "In progress", tone: "connected" },
  closed: { label: "Finished", tone: "disconnected" },
  failed: { label: "Failed", tone: "error" },
};
