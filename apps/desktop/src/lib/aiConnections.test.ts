import { describe, expect, it } from "vitest";
import { chatAiMode, groupPresets, healthLabel, initialConnectionForm, mergeDecision } from "./aiConnections";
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
    } as AiConnection;
    expect(initialConnectionForm(preset({}), connection)).toEqual({
      label: "Work",
      apiKey: "",
      endpoint: "https://x/v1",
      model: "m",
      enabled: false,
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
