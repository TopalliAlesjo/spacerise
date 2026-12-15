// Interface language. English text is the key: `t("Scan disk")` shows the translation for
// the current language, or the English text when there is none. Placeholders in braces are
// filled from `params`: `t("{count} files", { count: "12" })`.
//
// Texts that come from the Rust engine (rule names, reasons an item was skipped, notes) are
// translated by `tb`, with exact matches and a few patterns.
import { IT, IT_PATTERNS } from "./i18n/it";
import { RULES_IT, STARTUP_IT } from "./i18n/rules.it";

export type Lang = "en" | "it";
export type LangSetting = "system" | Lang;

export const LANGUAGES: { value: LangSetting; label: string }[] = [
  { value: "system", label: "System" },
  { value: "en", label: "English" },
  { value: "it", label: "Italiano" },
];

const STORAGE_KEY = "language";

/** The system's language when Spacerise has it, else English. */
function systemLang(): Lang {
  return (navigator.language ?? "").toLowerCase().startsWith("it") ? "it" : "en";
}

function resolve(setting: LangSetting): Lang {
  return setting === "system" ? systemLang() : setting;
}

const stored = localStorage.getItem(STORAGE_KEY) as LangSetting | null;
const initial: LangSetting = stored === "en" || stored === "it" || stored === "system" ? stored : "system";

export const i18n = $state({ setting: initial, lang: resolve(initial) });
document.documentElement.lang = i18n.lang;

export function setLanguage(setting: LangSetting) {
  i18n.setting = setting;
  i18n.lang = resolve(setting);
  localStorage.setItem(STORAGE_KEY, setting);
  document.documentElement.lang = i18n.lang;
}

/** BCP 47 locale for dates and numbers. */
export function locale(): string {
  return i18n.lang === "it" ? "it-IT" : "en-US";
}

function fill(text: string, params?: Record<string, string | number>): string {
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (whole, key: string) => (key in params ? String(params[key]) : whole));
}

/** Translates an interface text. */
export function t(text: string, params?: Record<string, string | number>): string {
  const translated = i18n.lang === "it" ? (IT[text] ?? text) : text;
  return fill(translated, params);
}

/** Translates a text that contains HTML markup (only for our own static texts). Parameters
 *  are escaped. */
export function th(text: string, params?: Record<string, string | number>): string {
  const safe = params
    ? Object.fromEntries(Object.entries(params).map(([k, v]) => [k, escapeHtml(String(v))]))
    : undefined;
  return t(text, safe);
}

/** Singular or plural, by count: `tn(n, "{count} file", "{count} files", { count: "3" })`. */
export function tn(count: number, one: string, other: string, params?: Record<string, string | number>): string {
  return t(count === 1 ? one : other, params);
}

function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

/** Translates a text produced by the engine (reasons, notes, errors), when known. */
export function tb(text: string): string {
  if (i18n.lang !== "it" || !text) return text;
  const exact = IT[text] ?? RULE_NAMES_IT.get(text);
  if (exact) return exact;
  for (const [pattern, replacement] of IT_PATTERNS) {
    if (pattern.test(text)) {
      return text.replace(pattern, (...groups: string[]) =>
        replacement.replace(/\$(\d)/g, (_: string, n: string) => tb(groups[Number(n)] ?? "")),
      );
    }
  }
  return text;
}

/** Rule name, description and note in the current language. */
export function ruleText(rule: { id: string; name: string; description: string; note?: string | null }) {
  const tr = i18n.lang === "it" ? RULES_IT[rule.id] : undefined;
  return {
    name: tr?.name ?? rule.name,
    description: tr?.description ?? rule.description,
    note: rule.note ? (tr?.note ?? rule.note) : undefined,
  };
}

/** Why a startup program is suggested, in the current language (keyed by its name). */
export function startupReason(name: string, reason: string): string {
  return (i18n.lang === "it" ? STARTUP_IT[name] : undefined) ?? reason;
}

/** English rule names → Italian, for engine texts that mention a rule (analysis steps). */
const RULE_NAMES_IT = new Map<string, string>(Object.values(RULES_IT).map((r) => [r.en, r.name]));
