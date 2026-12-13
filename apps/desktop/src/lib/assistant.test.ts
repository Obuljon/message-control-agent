import { describe, expect, it } from "vitest";
import { translate } from "./i18n/translate";
import type { MessageKey } from "./i18n";
import type { AssistantDraft } from "./runtime";
import {
  assistantClient,
  candidateDetails,
  draftTitle,
  isDismissible,
  needsChoice,
  scheduleText,
  wholeNumber,
} from "./assistant";

const t = (key: MessageKey, params?: Record<string, string | number>) => translate("en", key, params);

function draft(change: Partial<AssistantDraft> = {}): AssistantDraft {
  return {
    id: "d1",
    kind: "check_in",
    name: "",
    schedule: {},
    delivery: "direct",
    group: null,
    people: [],
    goal: "",
    message: "",
    title: "",
    body: "",
    check_after_minutes: null,
    reminders: null,
    reminder_interval_minutes: null,
    close_after_hours: null,
    answer_rule: null,
    max_messages: null,
    duration_hours: null,
    nudge_hours: null,
    source: null,
    everyone: false,
    everyone_loaded: false,
    missing: [],
    ...change,
  };
}

describe("assistant helpers", () => {
  it("describes schedules in plain words", () => {
    expect(scheduleText({ repeat: "daily", time: "09:00" }, t)).toBe("Every day at 09:00");
    expect(scheduleText({ repeat: "weekly", weekday: 1, time: "08:30" }, t)).toBe("Every Monday at 08:30");
    expect(scheduleText({ repeat: "once", date: "2026-12-20", time: "10:00" }, t)).toBe(
      "Once on 2026-12-20 at 10:00",
    );
    expect(scheduleText({ repeat: "hourly", every_hours: 3 }, t)).toBe("Every 3 hours");
    expect(scheduleText({}, t)).toBe("Not set yet");
  });

  it("reads whole numbers only", () => {
    expect(wholeNumber(" 15 ")).toBe(15);
    expect(wholeNumber("1.5")).toBeNull();
    expect(wholeNumber("")).toBeNull();
  });

  it("reports the client zone and language", () => {
    const client = assistantClient("uz", new Date());
    expect(client.language).toBe("uz");
    expect(typeof client.zone.offset_minutes).toBe("number");
    expect(client.zone.name.length).toBeGreaterThan(0);
  });

  it("labels drafts and choice cards", () => {
    expect(draftTitle(draft(), t)).toBe("Assignment and reminders");
    expect(draftTitle(draft({ name: "Hisobot" }), t)).toBe("Hisobot");
    expect(needsChoice(draft())).toBe(false);
    expect(needsChoice(draft({ people: [{ query: "Aziz", state: "not_found" }] }))).toBe(true);
    expect(candidateDetails({ id: 1, name: "A", username: "aziz", last_message_ms: null }, "en")).toBe("@aziz");
  });

  it("closes only the confirmation notices on their own", () => {
    expect(isDismissible({ role: "notice", kind: "created" })).toBe(true);
    expect(isDismissible({ role: "notice", kind: "error" })).toBe(false);
    expect(isDismissible({ role: "assistant", kind: "text" })).toBe(false);
  });
});
