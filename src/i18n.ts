// Key-based UI translations. Explicit keys live in JSON files; the old German
// source strings stay available through the legacy dictionaries until each screen
// has been migrated.
import en from "./locales/en.json";
import ru from "./locales/ru.json";
import de from "./locales/de.json";
import { en as legacyEn } from "./locales/en";
import { ru as legacyRu } from "./locales/ru";

export type Lang = "de" | "en" | "ru";
export type MessageKey = keyof typeof en;
/** New keys are autocompleted; legacy German strings are accepted during migration. */
export type TranslationKey = MessageKey | (string & {});

export const LANGUAGES: { id: Lang; label: string }[] = [
  { id: "de", label: "Deutsch" },
  { id: "en", label: "English" },
  { id: "ru", label: "Русский" },
];

const canonical: Record<string, string> = en;
const dictionaries: Record<Lang, Record<string, string>> = { de, en, ru };
const legacy: Record<Lang, Record<string, string> | null> = { de: null, en: legacyEn, ru: legacyRu };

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

function lookup(key: string): string | undefined {
  const direct = dictionaries[current][key] ?? canonical[key];
  if (direct !== undefined) return direct;
  const old = legacy[current]?.[key] ?? legacyEn[key];
  if (old !== undefined) {
    // A legacy German string is its own German translation.
    return current === "de" ? key : old;
  }
  if (current === "de" && key.includes(".")) return canonical[key];
  return undefined;
}

/** Translate a key; `{name}` placeholders are filled from `vars`. */
export function t(key: TranslationKey, vars?: Record<string, string | number>): string {
  let s = lookup(key) ?? key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  }
  return s;
}

/**
 * Plural-aware translation. The locale files provide `key.one`, `key.few`,
 * `key.many` and/or `key.other`; missing forms fall back to `.other`.
 */
export function tp(key: string, count: number, vars?: Record<string, string | number>): string {
  const rule = new Intl.PluralRules(locale()).select(count);
  const candidates = [`${key}.${rule}`, `${key}.other`, key];
  const found = candidates.find((candidate) => lookup(candidate) !== undefined) ?? key;
  return t(found, { count, ...vars });
}

export function locale(): string {
  return current === "de" ? "de-DE" : current === "ru" ? "ru-RU" : "en-GB";
}
