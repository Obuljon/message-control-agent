import { describe, expect, it } from "vitest";
import { translate } from "./i18n/translate";
import type { MessageKey } from "./i18n";
import type { AssistantCommand, AssistantDraft } from "./runtime";
import {
  assistantClient,
  atQuery,
  insertPick,
  candidateDetails,
  commandQuery,
  commandText,
  confirmLabels,
  confirmWait,
  filterCommands,
  secondsLeft,
  sendableWhileWorking,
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

const COMMANDS: AssistantCommand[] = [
  { name: "help", alias: "yordam", description: "", risk: "read", needs_ai: false, readiness: "now" },
  { name: "task", alias: "vazifa", description: "", risk: "people", needs_ai: true, readiness: "form" },
  { name: "tasks", alias: "vazifalar", description: "", risk: "read", needs_ai: false, readiness: "now" },
  { name: "stop", alias: "toxtat", description: "", risk: "local", needs_ai: false, readiness: "now" },
];

describe("chat commands (ADR-0039)", () => {
  it("opens the list only while the command word is typed", () => {
    expect(commandQuery("/")).toBe("");
    expect(commandQuery("/Vaz")).toBe("vaz");
    expect(commandQuery("/vazifa ertaga")).toBeNull();
    expect(commandQuery("hello /vaz")).toBeNull();
  });

  it("filters by name or alias, prefix matches first", () => {
    expect(filterCommands(COMMANDS, "").length).toBe(4);
    expect(filterCommands(COMMANDS, "vaz").map((c) => c.name)).toEqual(["task", "tasks"]);
    expect(filterCommands(COMMANDS, "st").map((c) => c.name)).toEqual(["stop"]);
    expect(filterCommands(COMMANDS, "lar").map((c) => c.name)).toEqual(["tasks"]);
    expect(filterCommands(COMMANDS, "xyz")).toEqual([]);
  });

  it("puts the localized word into the input and lets commands through while busy", () => {
    expect(commandText(COMMANDS[1])).toBe("/vazifa ");
    expect(commandText({ ...COMMANDS[0], alias: null })).toBe("/help ");
    expect(sendableWhileWorking(" /stop")).toBe(true);
    expect(sendableWhileWorking("stop")).toBe(false);
  });
});

describe("@ people picker", () => {
  it("opens only for a trailing @word", () => {
    expect(atQuery("@")).toBe("");
    expect(atQuery("Remind @Az")).toBe("Az");
    expect(atQuery("/note @Aziz")).toBe("Aziz");
    expect(atQuery("mail me at a@b")).toBeNull();
    expect(atQuery("@Aziz tomorrow")).toBeNull();
  });

  it("replaces the typed name with the token", () => {
    expect(insertPick("Remind @Az", "@Aziz_Karimov")).toBe("Remind @Aziz_Karimov ");
    expect(insertPick("@", "@sardor")).toBe("@sardor ");
  });
});

describe("people-risk and destructive confirmations (ADR-0039 step 5)", () => {
  it("labels buttons by risk", () => {
    expect(confirmLabels("note", "reversible")).toEqual({ yes: "Save", no: "Cancel" });
    expect(confirmLabels("tasks", "destructive")).toEqual({ yes: "Delete", no: "Cancel" });
    expect(confirmLabels("send", "people")).toEqual({ yes: "Confirm", no: "Cancel" });
    expect(confirmLabels("pause", "reversible")).toEqual({ yes: "Yes", no: "No" });
  });

  it("holds the red button for 3 seconds", () => {
    expect(confirmWait("destructive", 1_000, 1_000)).toBe(3);
    expect(confirmWait("destructive", 1_000, 3_100)).toBe(1);
    expect(confirmWait("destructive", 1_000, 4_000)).toBe(0);
    expect(confirmWait("people", 1_000, 1_000)).toBe(0);
  });

  it("counts the send hold down to zero", () => {
    expect(secondsLeft(10_000, 0)).toBe(10);
    expect(secondsLeft(10_000, 9_001)).toBe(1);
    expect(secondsLeft(10_000, 12_000)).toBe(0);
  });
});
