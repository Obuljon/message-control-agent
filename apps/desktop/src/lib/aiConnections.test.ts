import { describe, expect, it } from "vitest";
import {
  chatAiMode,
  clampConcurrent,
  cooldownSecondsLeft,
  coveredByEveryone,
  groupPresets,
  healthLabel,
  initialConnectionForm,
  mergeDecision,
} from "./aiConnections";
import type { AiConnection, AiProviderPreset } from "./runtime";

const preset = (overrides: Partial<AiProviderPreset>): AiProviderPreset => ({
  id: "groq",
  name: "Groq",
  kind: "open_ai_compatible",
  base_url: "https://api.groq.com/openai/v1",
  models_url: null,
  key_url: "https://console.groq.com/keys",
  requires_api_key: true,
  endpoint_editable: false,
  pricing: "free",
  free_tier_data_use_warning: false,
  suggested_model: "llama-3.3-70b-versatile",
  retired: null,
  ...overrides,
});

describe("initialConnectionForm", () => {
  it("prefills a new connection from its preset", () => {
    expect(initialConnectionForm(preset({}))).toEqual({
      label: "Groq",
      apiKey: "",
      endpoint: "",
      model: "llama-3.3-70b-versatile",
      enabled: true,
      maxConcurrent: 1,
    });
    expect(
      initialConnectionForm(preset({ id: "ollama", endpoint_editable: true, base_url: "http://127.0.0.1:11434" }))
        .endpoint,
    ).toBe("http://127.0.0.1:11434");
  });

  it("never prefills a stored key when editing", () => {
    const connection = {
      label: "Work",
      endpoint: "https://x/v1",
      model: "m",
      enabled: false,
      max_concurrent: 3,
    } as AiConnection;
    expect(initialConnectionForm(preset({}), connection)).toEqual({
      label: "Work",
      apiKey: "",
      endpoint: "https://x/v1",
      model: "m",
      enabled: false,
      maxConcurrent: 3,
    });
  });
});

describe("groupPresets", () => {
  it("lists free providers first and drops empty groups", () => {
    const groups = groupPresets([
      preset({ id: "openai", pricing: "paid" }),
      preset({ id: "groq", pricing: "free" }),
      preset({ id: "gemini", pricing: "free" }),
    ]);
    expect(groups.map((group) => group.pricing)).toEqual(["free", "paid"]);
    expect(groups[0].presets.map((item) => item.id)).toEqual(["groq", "gemini"]);
  });
});

describe("healthLabel", () => {
  it("names every health state", () => {
    expect(healthLabel("rate_limited")).toBe("Limit reached");
    expect(healthLabel("key_rejected")).toBe("Key rejected");
  });
});


describe("chatAiMode", () => {
  it("reads off, suggest and auto from the access lists", () => {
    const access = { enabled: true, chats: ["a:1", "a:2"], auto_chats: ["a:2"] };
    expect(chatAiMode(access, "a", "1")).toBe("suggest");
    expect(chatAiMode(access, "a", "2")).toBe("auto");
    expect(chatAiMode(access, "a", "3")).toBe("off");
    expect(chatAiMode(null, "a", "1")).toBe("off");
  });
});

describe("mergeDecision", () => {
  it("replaces by code and keeps open decisions first", () => {
    const list = [
      { code: 1, status: "answered", created_ms: 30 },
      { code: 2, status: "open", created_ms: 10 },
    ];
    const merged = mergeDecision(list, { code: 1, status: "open", created_ms: 30 });
    expect(merged.map((item) => item.code)).toEqual([1, 2]);
    expect(mergeDecision(merged, { code: 1, status: "answered", created_ms: 30 })[0].code).toBe(2);
  });
});

describe("coveredByEveryone", () => {
  const access = {
    enabled: true,
    chats: ["a:1"],
    auto_chats: [],
    off_chats: ["a:2"],
    auto_reply: { enabled: true, everyone: true },
  };
  it("covers only one-to-one chats whose mode was never chosen", () => {
    expect(coveredByEveryone(access, "a", "3", "direct")).toBe(true);
    expect(coveredByEveryone(access, "a", "1", "direct")).toBe(false);
    expect(coveredByEveryone(access, "a", "2", "direct")).toBe(false);
    expect(coveredByEveryone(access, "a", "-100", "group")).toBe(false);
    expect(coveredByEveryone(access, "a", "3", "channel")).toBe(false);
  });
  it("needs every switch", () => {
    expect(coveredByEveryone({ ...access, auto_reply: { enabled: true, everyone: false } }, "a", "3", "direct")).toBe(false);
    expect(coveredByEveryone({ ...access, auto_reply: { enabled: false, everyone: true } }, "a", "3", "direct")).toBe(false);
    expect(coveredByEveryone({ ...access, enabled: false }, "a", "3", "direct")).toBe(false);
    expect(coveredByEveryone(null, "a", "3", "direct")).toBe(false);
  });
});

describe("parallel requests (ADR-0036)", () => {
  it("keeps the count between 1 and 8", () => {
    expect(clampConcurrent(0)).toBe(1);
    expect(clampConcurrent(3)).toBe(3);
    expect(clampConcurrent(2.6)).toBe(3);
    expect(clampConcurrent(40)).toBe(8);
    expect(clampConcurrent(Number.NaN)).toBe(1);
  });

  it("counts the seconds left in a cooldown", () => {
    expect(cooldownSecondsLeft(null, 1_000)).toBe(0);
    expect(cooldownSecondsLeft(31_000, 1_000)).toBe(30);
    expect(cooldownSecondsLeft(1_500, 1_000)).toBe(1);
    expect(cooldownSecondsLeft(500, 1_000)).toBe(0);
  });
});
