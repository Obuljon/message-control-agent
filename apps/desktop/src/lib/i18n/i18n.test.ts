import { describe, expect, it } from "vitest";
import { NAV_ITEMS, pageTitle } from "../navigation";
import { MESSAGES, type MessageKey } from "./messages";
import {
  LANGUAGE_KEY,
  detectLanguage,
  readLanguage,
  translate,
  translateDynamic,
  writeLanguage,
} from "./translate";

function placeholders(text: string): string[] {
  return [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
}

function memoryStore(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => void data.set(key, value),
    data,
  };
}

describe("translation catalog", () => {
  const entries = Object.entries(MESSAGES) as [MessageKey, readonly [string, string]][];

  it("has non-empty Uzbek and Russian text for every key", () => {
    for (const [key, [uz, ru]] of entries) {
      expect(uz.trim(), `uz: ${key}`).not.toBe("");
      expect(ru.trim(), `ru: ${key}`).not.toBe("");
    }
  });

  it("keeps the same placeholders in every language", () => {
    for (const [key, [uz, ru]] of entries) {
      expect(placeholders(uz), `uz: ${key}`).toEqual(placeholders(key));
      expect(placeholders(ru), `ru: ${key}`).toEqual(placeholders(key));
    }
  });

  it("covers every navigation label and description", () => {
    for (const item of NAV_ITEMS) {
      expect(item.label in MESSAGES, item.label).toBe(true);
      expect(item.description in MESSAGES, item.description).toBe(true);
    }
    expect(pageTitle("telegram-authorization") in MESSAGES).toBe(true);
  });
});

describe("translate", () => {
  it("returns the English source text for English", () => {
    expect(translate("en", "Settings")).toBe("Settings");
  });

  it("returns Uzbek and Russian text", () => {
    expect(translate("uz", "Settings")).toBe("Sozlamalar");
    expect(translate("ru", "Settings")).toBe("Настройки");
  });

  it("interpolates parameters", () => {
    expect(translate("en", "{count} unread", { count: 3 })).toBe("3 unread");
    expect(translate("uz", "{count} unread", { count: 3 })).toBe("3 ta o'qilmagan");
    expect(translate("ru", "Running {name} now…", { name: "Backup" })).toBe("Выполняется Backup…");
  });

  it("leaves unknown runtime values unchanged", () => {
    expect(translateDynamic("ru", "some backend state")).toBe("some backend state");
    expect(translateDynamic("ru", "wait code")).toBe("Ожидание кода");
  });
});

describe("language preference", () => {
  it("detects a supported system language", () => {
    expect(detectLanguage(["ru-RU", "en-US"])).toBe("ru");
    expect(detectLanguage(["uz-Latn-UZ"])).toBe("uz");
    expect(detectLanguage(["de-DE"])).toBe("en");
    expect(detectLanguage([])).toBe("en");
  });

  it("prefers a saved language over the system language", () => {
    expect(readLanguage(memoryStore({ [LANGUAGE_KEY]: "uz" }), ["ru-RU"])).toBe("uz");
  });

  it("ignores invalid saved values", () => {
    expect(readLanguage(memoryStore({ [LANGUAGE_KEY]: "fr" }), ["ru-RU"])).toBe("ru");
  });

  it("falls back safely when storage is unavailable", () => {
    const broken = {
      getItem: () => {
        throw new Error("unavailable");
      },
      setItem: () => {
        throw new Error("unavailable");
      },
    };
    expect(readLanguage(broken, ["uz"])).toBe("uz");
    expect(() => writeLanguage(broken, "ru")).not.toThrow();
  });

  it("persists the selected language", () => {
    const store = memoryStore();
    writeLanguage(store, "ru");
    expect(store.data.get(LANGUAGE_KEY)).toBe("ru");
  });
});
