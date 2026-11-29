// UI translations. German source strings are the keys; other languages map them.
// Missing entries fall back to English first, then to the German source key, so the UI never shows raw keys.
import { en } from "./locales/en";
import { ru } from "./locales/ru";

export type Lang = "de" | "en" | "ru";
export const LANGUAGES: { id: Lang; label: string }[] = [
  { id: "de", label: "Deutsch" },
  { id: "en", label: "English" },
  { id: "ru", label: "Русский" },
];

const dictionaries: Record<Lang, Record<string, string> | null> = { de: null, en, ru };

let current: Lang = "en";

/** "auto" follows the system/browser language. */
export function resolveLang(setting: string | null | undefined): Lang {
  if (setting === "de" || setting === "en" || setting === "ru") return setting;
  const sys = (navigator.languages?.[0] || navigator.language || "en").toLowerCase();
  if (sys.startsWith("de")) return "de";
  if (sys.startsWith("ru")) return "ru";
  return "en";
}

export function setLang(lang: Lang) {
  current = lang;
  document.documentElement.lang = lang;
}

export function getLang(): Lang {
  return current;
}

/** Translate a German source string; `{name}` placeholders are filled from `vars`. */
export function t(key: string, vars?: Record<string, string | number>): string {
  const dict = dictionaries[current];
  let s = (dict && dict[key]) || (current === "de" ? key : en[key]) || key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  }
  return s;
}

export function locale(): string {
  return current === "de" ? "de-DE" : current === "ru" ? "ru-RU" : "en-GB";
}
