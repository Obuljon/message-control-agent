import { describe, expect, it } from "vitest";
import {
  everyoneButAdmins,
  checkInAction,
  checkInFormFromAction,
  defaultCheckInForm,
  mergeRound,
  recipientState,
  toggleRecipient,
  validateCheckInForm,
  type CheckInForm,
} from "./checkIns";
import type { CheckInRound, CheckInRoundRecipient } from "./runtime";

const valid = (patch: Partial<CheckInForm> = {}): CheckInForm => ({
  ...defaultCheckInForm(),
  accountId: "telegram-a",
  groupId: "-100500",
  groupTitle: "Jamoa",
  recipients: [{ user_id: 11, name: "Aziz" }],
  goal: "Hisobot yuboring",
  ...patch,
});

describe("check-in form", () => {
  it("uses the owner's defaults", () => {
    const form = defaultCheckInForm();
    expect([form.checkAfterMinutes, form.reminders, form.intervalMinutes]).toEqual(["180", "2", "120"]);
    expect(form.answerRule).toBe("reply_or_message");
    expect(validateCheckInForm(valid())).toBeNull();
  });

  it("reports the first problem", () => {
    expect(validateCheckInForm(valid({ accountId: "" }))).toBe("Choose the Telegram account.");
    expect(validateCheckInForm(valid({ groupId: "" }))).toBe("Choose the group.");
    expect(validateCheckInForm(valid({ delivery: "direct", groupId: "" }))).toBeNull();
    expect(validateCheckInForm(valid({ recipients: [] }))).toBe("Choose at least one person.");
    const many = Array.from({ length: 51 }, (_, i) => ({ user_id: i + 1, name: `P${i}` }));
    expect(validateCheckInForm(valid({ recipients: many }))).toBe("Choose at most 50 people.");
    expect(validateCheckInForm(valid({ goal: " " }))).toBe("Describe the work.");
    expect(validateCheckInForm(valid({ checkAfterMinutes: "10" }))).toBe("Check after 15 to 1,440 minutes.");
    expect(validateCheckInForm(valid({ reminders: "4" }))).toBe("Reminders must be between 0 and 3.");
    expect(validateCheckInForm(valid({ intervalMinutes: "x" }))).toBe(
      "Reminders must be 15 to 1,440 minutes apart.",
    );
    expect(validateCheckInForm(valid({ closeAfterHours: "25" }))).toBe("The round must last 1 to 24 hours.");
    // 180 + 120 minutes needs more than 5 hours.
    expect(validateCheckInForm(valid({ closeAfterHours: "5" }))).toBe(
      "The check and every reminder must come before the round closes.",
    );
    expect(validateCheckInForm(valid({ closeAfterHours: "6" }))).toBeNull();
  });

  it("round-trips through the task action", () => {
    const form = valid({ message: " Salom ", answerRule: "reply_only" });
    const action = checkInAction(form);
    expect(action).toMatchObject({
      type: "telegram_check_in",
      delivery: { type: "group", chat_id: "-100500", chat_title: "Jamoa" },
      message: "Salom",
      check_after_minutes: 180,
      answer_rule: "reply_only",
    });
    expect(checkInFormFromAction(action)).toEqual({ ...form, message: "Salom" });
    const direct = checkInAction(valid({ delivery: "direct" }));
    expect(direct).toMatchObject({ delivery: { type: "direct" } });
    expect(checkInFormFromAction({ type: "ai_prompt", prompt: "x" })).toBeNull();
  });

  it("toggles people", () => {
    const one = toggleRecipient([], { user_id: 1, name: "A" });
    const two = toggleRecipient(one, { user_id: 2, name: "B" });
    expect(two.map((p) => p.user_id)).toEqual([1, 2]);
    expect(toggleRecipient(two, { user_id: 1, name: "A" }).map((p) => p.user_id)).toEqual([2]);
  });
});

describe("check-in rounds", () => {
  const person = (patch: Partial<CheckInRoundRecipient>): CheckInRoundRecipient => ({
    user_id: 1,
    name: "A",
    sent_message_id: null,
    read: "unknown",
    answered_ms: null,
    answer_message_id: null,
    answer_text: null,
    reminders_sent: 0,
    error: null,
    ...patch,
  });

  it("tells each person's state", () => {
    expect(recipientState(person({}))).toBe("waiting");
    expect(recipientState(person({ answered_ms: 5 }))).toBe("answered");
    expect(recipientState(person({ error: "blocked" }))).toBe("not_delivered");
  });

  it("keeps open rounds first, then the newest", () => {
    const round = (id: string, status: CheckInRound["status"], started: number) =>
      ({ id, status, started_ms: started }) as CheckInRound;
    let list = mergeRound([], round("a", "closed", 30));
    list = mergeRound(list, round("b", "open", 10));
    list = mergeRound(list, round("c", "closed", 20));
    expect(list.map((r) => r.id)).toEqual(["b", "a", "c"]);
    list = mergeRound(list, round("b", "closed", 10));
    expect(list.map((r) => r.id)).toEqual(["a", "c", "b"]);
  });

  it("selects everyone except admins and bots", () => {
    const members = [
      { user_id: 1, name: "Aziz", is_bot: false, is_admin: false },
      { user_id: 2, name: "Owner", is_bot: false, is_admin: true },
      { user_id: 3, name: "Bot", is_bot: true, is_admin: false },
      ...Array.from({ length: 60 }, (_, i) => ({ user_id: 10 + i, name: `P${i}`, is_bot: false, is_admin: false })),
    ];
    const chosen = everyoneButAdmins(members);
    expect(chosen).toHaveLength(50);
    expect(chosen[0]).toEqual({ user_id: 1, name: "Aziz" });
    expect(chosen.some((person) => person.user_id === 2 || person.user_id === 3)).toBe(false);
  });
});
