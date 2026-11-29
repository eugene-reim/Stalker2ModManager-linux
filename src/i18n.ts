// Key-based UI translations. Every UI string lives in the JSON dictionaries.
import en from "./locales/en.json";
import ru from "./locales/ru.json";
import de from "./locales/de.json";

export type Lang = "de" | "en" | "ru";
export type MessageKey = keyof typeof en;
/** Base key of a plural group such as `key.one` / `key.few` / `key.many` / `key.other`. */
type PluralBase<K> = K extends `${infer Base}.other` ? Base : never;
export type PluralKey = PluralBase<MessageKey>;

export const LANGUAGES: { id: Lang; label: string }[] = [
  { id: "de", label: "Deutsch" },
  { id: "en", label: "English" },
  { id: "ru", label: "Русский" },
];

const canonical: Record<MessageKey, string> = en;
const dictionaries: Record<Lang, Record<MessageKey, string>> = { de, en, ru };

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

function lookup(key: MessageKey): string {
  return dictionaries[current][key] ?? canonical[key];
}

/** Translate a key; `{name}` placeholders are filled from `vars`. */
export function t(key: MessageKey, vars?: Record<string, string | number>): string {
  let s = lookup(key);
  if (vars) {
    for (const [k, v] of Object.entries(vars)) s = s.split(`{${k}}`).join(String(v));
  }
  return s;
}

/**
 * Plural-aware translation. The locale files provide `key.one`, `key.few`,
 * `key.many` and/or `key.other`; missing forms fall back to `.other`.
 */
export function tp(key: PluralKey, count: number, vars?: Record<string, string | number>): string {
  const rule = new Intl.PluralRules(locale()).select(count);
  const candidates = [`${key}.${rule}`, `${key}.other`] as MessageKey[];
  const found = candidates.find((candidate) => canonical[candidate] !== undefined) ?? candidates[1];
  return t(found, { count, ...vars });
}

export function locale(): string {
  return current === "de" ? "de-DE" : current === "ru" ? "ru-RU" : "en-GB";
}
