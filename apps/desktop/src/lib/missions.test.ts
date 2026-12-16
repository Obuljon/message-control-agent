import { describe, expect, it } from "vitest";
import type { TelegramMission } from "./runtime";
import {
  defaultMissionForm,
  mergeMission,
  missionAction,
  missionFormFromAction,
  validateMissionForm,
} from "./missions";

const ready = () => ({
  ...defaultMissionForm(),
  accountId: "telegram-a",
  chatId: "42",
  chatTitle: "Aziz",
  goal: "  Sayt dizayni qachon tayyor?  ",
});

function mission(id: string, status: TelegramMission["status"], started_ms: number): TelegramMission {
  return {
    id,
    account_id: "a",
    chat_id: "1",
    chat_title: "x",
    goal: "g",
    max_messages: 10,
    duration_hours: 72,
    nudge_hours: 24,
    status,
    messages_sent: 0,
    started_ms,
    expires_ms: 0,
    nudge_due_ms: null,
    last_incoming_id: null,
    question: null,
    summary: null,
    finished_ms: null,
    updated_ms: 0,
    steps: [],
  };
}

describe("conversation task form", () => {
  it("needs a chat and a topic and checks the limits", () => {
    expect(validateMissionForm(defaultMissionForm())).toBe("Choose the Telegram chat.");
    expect(validateMissionForm({ ...ready(), goal: " " })).toBe("Describe what the AI should talk about.");
    expect(validateMissionForm(ready())).toBeNull();
    expect(validateMissionForm({ ...ready(), maxMessages: "0" })).toBe("AI messages must be between 1 and 30.");
    expect(validateMissionForm({ ...ready(), maxMessages: "2.5" })).not.toBeNull();
    expect(validateMissionForm({ ...ready(), durationHours: "169" })).toBe(
      "Duration must be between 1 and 168 hours.",
    );
    expect(validateMissionForm({ ...ready(), durationHours: "24", nudgeHours: "24" })).not.toBeNull();
    expect(validateMissionForm({ ...ready(), nudgeHours: "0" })).toBeNull();
  });

  it("round-trips through the task action", () => {
    const action = missionAction(ready());
    expect(action).toMatchObject({
      type: "telegram_mission",
      chat_id: "42",
      goal: "Sayt dizayni qachon tayyor?",
      opening: "",
      max_messages: 10,
      duration_hours: 72,
      nudge_hours: 24,
    });
    expect(missionFormFromAction(action)).toMatchObject({ chatId: "42", maxMessages: "10" });
    expect(missionFormFromAction({ type: "ai_prompt", prompt: "x" })).toBeNull();
  });

  it("keeps open missions first and replaces by id", () => {
    let list = [mission("old", "done", 1)];
    list = mergeMission(list, mission("new", "done", 5));
    list = mergeMission(list, mission("run", "active", 2));
    expect(list.map((m) => m.id)).toEqual(["run", "new", "old"]);
    list = mergeMission(list, mission("run", "stopped", 2));
    expect(list.map((m) => m.id)).toEqual(["new", "run", "old"]);
  });
});
