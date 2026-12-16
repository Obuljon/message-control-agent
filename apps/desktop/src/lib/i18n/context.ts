import { createContext, useContext } from "react";
import type { MessageKey } from "./messages";
import {
  LANGUAGE_LOCALE,
  translate,
  translateDynamic,
  type Language,
  type TranslationParams,
} from "./translate";

export type Translate = (key: MessageKey, params?: TranslationParams) => string;

export type I18nValue = {
  language: Language;
  setLanguage: (language: Language) => void;
  /** BCP 47 locale for Intl/Date formatting. */
  locale: string;
  /** Translates a catalog key. */
  t: Translate;
  /** Translates a runtime value when it is in the catalog, otherwise returns it unchanged. */
  tx: (value: string) => string;
};

const fallback: I18nValue = {
  language: "en",
  setLanguage: () => undefined,
  locale: LANGUAGE_LOCALE.en,
  t: (key, params) => translate("en", key, params),
  tx: (value) => translateDynamic("en", value),
};

export const I18nContext = createContext<I18nValue>(fallback);

export function useI18n(): I18nValue {
  return useContext(I18nContext);
}
