// Formatting helpers. Sizes use decimal units, like the Rust core and Finder. Numbers and
// dates follow the interface language ("1.2 GB" in English, "1,2 GB" in Italian).
import { i18n, locale, t, tn } from "./i18n.svelte";

/** A decimal number with the interface language's separator. */
function decimal(text: string): string {
  return i18n.lang === "it" ? text.replace(".", ",") : text;
}

const UNITS = ["B", "kB", "MB", "GB", "TB", "PB"];

export function formatBytes(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  let value = bytes;
  let unit = 0;
  // From 999.5 on, rounding would show "1000".
  while (value >= 999.5 && unit < UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${decimal(value >= 100 ? value.toFixed(0) : value.toFixed(1))} ${UNITS[unit]}`;
}

/** A size change with its sign: "+1.2 GB", "−300 MB". */
export function formatSignedBytes(delta: number): string {
  return `${delta < 0 ? "−" : "+"}${formatBytes(Math.abs(delta))}`;
}

/** How long ago a Unix time was: "3 hours ago", "5 days ago", or the bare date when older. It has no
 *  preposition, so it belongs after a colon or in brackets, never after "since". */
export function formatAgo(secs: number, now = Date.now() / 1000): string {
  const s = Math.max(0, now - secs);
  if (s < 3600) return t("less than an hour ago");
  if (s < 86_400) {
    const h = Math.floor(s / 3600);
    return tn(h, "{count} hour ago", "{count} hours ago", { count: h });
  }
  const d = Math.floor(s / 86_400);
  if (d < 30) return d === 1 ? t("yesterday") : t("{count} days ago", { count: d });
  return formatDate(secs);
}

export function formatCount(n: number): string {
  return n.toLocaleString(locale());
}

export function formatPercent(part: number, total: number): string {
  if (total <= 0) return "0%";
  const p = (part / total) * 100;
  return p >= 10 ? `${p.toFixed(0)}%` : `${decimal(p.toFixed(1))}%`;
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const s = ms / 1000;
  if (s < 59.95) return `${decimal(s.toFixed(1))} s`;
  const whole = Math.round(s);
  return `${Math.floor(whole / 60)} min ${whole % 60} s`;
}

// Dates in the interface language ("Sep 11, 2025", "11 set 2025"), in the user's time zone.
/** Unix seconds to a short date. */
export function formatDate(secs: number | null | undefined): string {
  if (secs == null) return "—";
  return new Date(secs * 1000).toLocaleDateString(locale(), {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

/** Unix seconds to a date and time. */
export function formatDateTime(secs: number): string {
  return new Date(secs * 1000).toLocaleString(locale(), {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Last path component, for display. */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : path;
}

/** Replaces the home folder prefix with `~` for display. */
export function shortPath(path: string, home: string | null | undefined): string {
  if (home && (path === home || path.startsWith(home + "/") || path.startsWith(home + "\\"))) {
    return "~" + path.slice(home.length);
  }
  return path;
}

/** A chosen folder, with the home folder by name: a bare "~" says little. */
export function folderName(path: string, home: string | null | undefined): string {
  return path === home ? t("Home folder") : shortPath(path, home);
}

/** Shortens text by cutting the middle, keeping the start and the (more telling) end. */
export function middleEllipsis(text: string, max: number): string {
  if (text.length <= max || max < 5) return text;
  const keep = max - 1;
  const head = Math.floor(keep / 3);
  return text.slice(0, head) + "…" + text.slice(text.length - (keep - head));
}
