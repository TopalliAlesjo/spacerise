// The installed applications. Kept here so the list is still there when the user comes back.
import * as api from "./api";
import { cancelTask, runTask, whenFree, type Outcome } from "./tasks.svelte";

export const appsState = $state({
  apps: null as api.AppView[] | null,
  loading: false,
  error: "",
  /** Something was cleaned or put back: read the list again when the page is shown. */
  stale: false,
  /** The user, or another search, stopped the last load: do not start again by itself. */
  paused: false,
});

let generation = 0;

/** Reads the list; asks first if that stops something else. */
export function loadApps() {
  whenFree(measureApps);
}

/** Without asking: for a caller that already did. */
export async function measureApps(): Promise<Outcome> {
  const mine = ++generation;
  appsState.loading = true;
  appsState.error = "";
  appsState.paused = false;
  try {
    const apps = await runTask("apps", api.listApps);
    if (mine !== generation) return "cancelled";
    appsState.apps = apps;
    appsState.stale = false;
    return "done";
  } catch (e) {
    if (mine !== generation) return "cancelled";
    const message = api.errorMessage(e);
    if (message === "cancelled") appsState.paused = true;
    else appsState.error = message;
    return message === "cancelled" ? "cancelled" : "failed";
  } finally {
    if (mine === generation) appsState.loading = false;
  }
}

export async function cancelApps() {
  generation++;
  appsState.loading = false;
  appsState.paused = true;
  await cancelTask();
}

/** This app was uninstalled: take it off the list without measuring the others again. */
export function appGone(id: string) {
  if (appsState.apps) appsState.apps = appsState.apps.filter((a) => a.id !== id);
}

/** Paths went to the trash (or came back): drop the apps among them at once, then reload. */
export function appsChanged(removed: string[]) {
  if (!appsState.apps) return;
  const gone = new Set(removed);
  appsState.apps = appsState.apps.filter((a) => !a.path || !gone.has(a.path));
  appsState.stale = true;
  // The change itself may have stopped a load that was under way.
  appsState.paused = false;
}
