// Pure translation helpers. Presentation state only: no user content,
// credentials or messenger data pass through this module.

import { MESSAGES, type MessageKey } from "./messages";

export type Language = "en" | "uz" | "ru";

export const LANGUAGES: readonly { id: Language; nativeName: string; short: string }[] = [
  { id: "en", nativeName: "English", short: "EN" },
  { id: "uz", nativeName: "O'zbekcha", short: "UZ" },
  { id: "ru", nativeName: "Русский", short: "RU" },
];

export const LANGUAGE_KEY = "walle-language";

/** BCP 47 tags used for date and number formatting. */
export const LANGUAGE_LOCALE: Record<Language, string> = {
  en: "en-US",
  uz: "uz-Latn-UZ",
  ru: "ru-RU",
};

export type TranslationParams = Record<string, string | number>;

function interpolate(template: string, params?: TranslationParams): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

export function translate(
  language: Language,
  key: MessageKey,
  params?: TranslationParams,
): string {
  const entry = MESSAGES[key];
  const text = language === "uz" ? entry[0] : language === "ru" ? entry[1] : key;
  return interpolate(text, params);
}

/**
 * Translates a value that is only known at runtime (backend states, labels
 * produced by library helpers). Unknown values are returned unchanged.
 */
export function translateDynamic(language: Language, value: string): string {
  return isMessageKey(value) ? translate(language, value) : value;
}

export function isMessageKey(value: string): value is MessageKey {
  return Object.prototype.hasOwnProperty.call(MESSAGES, value);
}

export function isLanguage(value: unknown): value is Language {
  return value === "en" || value === "uz" || value === "ru";
}

type PreferenceStore = Pick<Storage, "getItem" | "setItem">;

export function detectLanguage(navigatorLanguages: readonly string[]): Language {
  for (const tag of navigatorLanguages) {
    const primary = tag.toLowerCase().split("-")[0];
    if (isLanguage(primary)) return primary;
  }
  return "en";
}

export function readLanguage(
  store: PreferenceStore,
  navigatorLanguages: readonly string[],
): Language {
  try {
    const saved = store.getItem(LANGUAGE_KEY);
    if (isLanguage(saved)) return saved;
  } catch {
    // Storage can be unavailable; fall back to the system language.
  }
  return detectLanguage(navigatorLanguages);
}

export function writeLanguage(store: PreferenceStore, language: Language): void {
  try {
    store.setItem(LANGUAGE_KEY, language);
  } catch {
    // A preference that cannot be saved only resets on the next launch.
  }
}
