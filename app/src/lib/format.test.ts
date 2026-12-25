import { afterEach, describe, expect, it } from "vitest";
import { setLanguage, t } from "./i18n.svelte";
import { formatAgo, formatBytes, formatDuration, middleEllipsis, shortPath } from "./format";

describe("formatBytes", () => {
  it.each([
    [0, "0 B"],
    [999, "999 B"],
    [1000, "1.0 kB"],
    [999_400, "999 kB"],
    [999_500, "1.0 MB"],
    [999_950, "1.0 MB"],
    [1_250_000_000, "1.3 GB"],
  ])("%i", (bytes, text) => expect(formatBytes(bytes)).toBe(text));
});

describe("formatDuration", () => {
  it.each([
    [999, "999 ms"],
    [1500, "1.5 s"],
    [59_949, "59.9 s"],
    [59_960, "1 min 0 s"],
    [119_600, "2 min 0 s"],
    [125_000, "2 min 5 s"],
  ])("%i", (ms, text) => expect(formatDuration(ms)).toBe(text));
});

it("shortens the home folder only at a folder boundary", () => {
  expect(shortPath("/home/me/a", "/home/me")).toBe("~/a");
  expect(shortPath("/home/meg/a", "/home/me")).toBe("/home/meg/a");
});

it("keeps the end of a long text", () => {
  expect(middleEllipsis("abcdefghij", 7)).toBe("ab…ghij");
});

describe("formatAgo", () => {
  const now = Date.UTC(2026, 0, 10, 12) / 1000;
  const HOUR = 3600;
  const DAY = 24 * HOUR;
  afterEach(() => setLanguage("en"));

  it.each([
    [-5, "less than an hour ago", "meno di un'ora fa"],
    [HOUR, "1 hour ago", "1 ora fa"],
    [5 * HOUR, "5 hours ago", "5 ore fa"],
    [DAY, "yesterday", "ieri"],
    [29 * DAY, "29 days ago", "29 giorni fa"],
    // From 30 days on, the date alone: no "on" or "al" to clash with the words before it.
    [30 * DAY, "Dec 11, 2025", "11 dic 2025"],
    [121 * DAY, "Sep 11, 2025", "11 set 2025"],
  ])("%i seconds", (age, english, italian) => {
    setLanguage("en");
    expect(formatAgo(now - age, now)).toBe(english);
    setLanguage("it");
    expect(formatAgo(now - age, now)).toBe(italian);
  });

  it("reads naturally in the texts around it", () => {
    const when = () => formatAgo(now - 121 * DAY, now);
    const since = "{delta} since the previous scan ({when})";
    setLanguage("en");
    expect(t(since, { delta: "+1.0 GB", when: when() })).toBe("+1.0 GB since the previous scan (Sep 11, 2025)");
    expect(t("Last check: {when}", { when: when() })).toBe("Last check: Sep 11, 2025");
    setLanguage("it");
    expect(t(since, { delta: "+1,0 GB", when: when() })).toBe("+1,0 GB dall'analisi precedente (11 set 2025)");
    expect(t("Last check: {when}", { when: when() })).toBe("Ultimo controllo: 11 set 2025");
  });
});
