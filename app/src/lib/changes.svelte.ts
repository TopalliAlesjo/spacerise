// What changed on this computer. The engine compares each list of apps and startup programs with
// the one before; this reads the result.
import * as api from "./api";
import { appsState, measureApps } from "./apps.svelte";
import { formatBytes } from "./format";
import { t } from "./i18n.svelte";
import { whenFree } from "./tasks.svelte";

export const changes = $state({
  recent: null as api.RecentChanges | null,
  looking: false,
  error: "",
});

export async function readChanges() {
  try {
    changes.recent = await api.recentChanges();
    changes.error = "";
  } catch (e) {
    changes.error = api.errorMessage(e);
  }
}

/** Lists apps and startup programs again, which is when changes are noticed. */
export function lookForChanges() {
  whenFree(async () => {
    changes.looking = true;
    try {
      const [outcome] = await Promise.all([measureApps(), api.startupItems()]);
      await readChanges();
      if (outcome === "failed") changes.error = appsState.error;
    } catch (e) {
      changes.error = api.errorMessage(e);
    } finally {
      changes.looking = false;
    }
  });
}

export const CHANGE_ICONS: Record<api.ChangeEvent["kind"], string> = {
  installed: "plus",
  updated: "up",
  removed: "trash",
  grew: "trend",
  startsItself: "memory",
};

/** What happened, in a few words: "Installed", "2.0 → 2.1", "+1.2 GB". */
export function changeText(e: api.ChangeEvent): string {
  switch (e.kind) {
    case "installed":
      return t("Installed");
    case "updated":
      return `${e.from} → ${e.to}`;
    case "removed":
      return t("Removed");
    case "grew":
      return `+${formatBytes(e.bytes)}`;
    case "startsItself":
      return t("Starts by itself");
  }
}

export const lastWeek = (events: api.ChangeEvent[]) => events.filter((e) => e.time > Date.now() / 1000 - 7 * 86_400);
