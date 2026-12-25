// How the free space of a disk changed, in words and as a series to draw.
import type { DiskInfo, DiskPoint } from "./api";
import { formatBytes } from "./format";
import { t, tb, tn } from "./i18n.svelte";

const DAY = 86_400;
const WINDOW_DAYS = 30;

/** Points of the last 30 days, starting from the last one before them when there is one. */
export function recentPoints(points: DiskPoint[]): DiskPoint[] {
  const sorted = [...points].sort((a, b) => a.time - b.time);
  const last = sorted.at(-1);
  if (!last) return [];
  const start = last.time - WINDOW_DAYS * DAY;
  const older = sorted.filter((p) => p.time <= start).length;
  return sorted.slice(Math.max(0, older - 1));
}

/** "12 GB less than 30 days ago" */
export function trendText(points: DiskPoint[]): string {
  const first = points[0];
  const last = points[points.length - 1];
  const days = Math.round((last.time - first.time) / DAY);
  const when = days < 1 ? t("a few hours ago") : days === 1 ? t("yesterday") : tn(days, "{count} day ago", "{count} days ago", { count: days });
  const delta = last.available - first.available;
  if (Math.abs(delta) < Math.max(100e6, last.total * 0.002)) return t("About the same as {when}", { when });
  return t(delta < 0 ? "{size} less than {when}" : "{size} more than {when}", { size: formatBytes(Math.abs(delta)), when });
}

/** The name the user gave a disk stays as it is; without one the engine makes it up. */
export const diskName = (disk: DiskInfo) => (disk.name.trim() ? disk.label : tb(disk.label));

/** Under 10% free. */
export const almostFull = (disk: DiskInfo) => disk.total > 0 && disk.available / disk.total < 0.1;
