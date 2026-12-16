import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { I18nContext, type I18nValue } from "./context";
import type { MessageKey } from "./messages";
import {
  LANGUAGE_LOCALE,
  readLanguage,
  translate,
  translateDynamic,
  writeLanguage,
  type Language,
  type TranslationParams,
} from "./translate";

function systemLanguages(): readonly string[] {
  if (typeof navigator === "undefined") return [];
  return navigator.languages?.length ? navigator.languages : [navigator.language];
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [language, setLanguage] = useState<Language>(() =>
    readLanguage(window.localStorage, systemLanguages()),
  );

  useEffect(() => {
    writeLanguage(window.localStorage, language);
    document.documentElement.lang = language;
  }, [language]);

  const t = useCallback(
    (key: MessageKey, params?: TranslationParams) => translate(language, key, params),
    [language],
  );
  const tx = useCallback((value: string) => translateDynamic(language, value), [language]);

  const value = useMemo<I18nValue>(
    () => ({ language, setLanguage, locale: LANGUAGE_LOCALE[language], t, tx }),
    [language, t, tx],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}
