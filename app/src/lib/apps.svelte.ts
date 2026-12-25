// The installed applications. Kept here so the list is still there when the user comes back.
import * as api from "./api";
import { baseName } from "./format";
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

/** The name an app has in the memory list: that of its bundle, which may not be the one shown. */
const bundleName = (app: api.AppView) => (app.path ? baseName(app.path).replace(/\.app$/, "") : "");

/** Only when the name says for sure which app it is: two copies share one. */
export function canAskToQuit(app: api.AppView): boolean {
  const name = bundleName(app);
  return name !== "" && (appsState.apps ?? []).filter((a) => bundleName(a) === name).length === 1;
}

/** More than any computer runs: an app that uses little memory must be found too. */
const EVERY_APP = 100_000;
/** How long an app that agreed to quit may take to close. */
const CLOSING_SECONDS = 20;

/**
 * Asks an app to quit, like choosing Quit in its menu, and waits for it to close. False when it
 * stays open, for example because the user went back to unsaved work. Never forces it.
 * `wanted` tells whether the user is still waiting: nothing more is asked once they are not.
 */
export async function quitAndWait(app: api.AppView, wanted: () => boolean): Promise<boolean> {
  const name = bundleName(app);
  const find = async () => (await api.memoryStatus(EVERY_APP)).apps.find((a) => a.name === name);
  try {
    const open = await find();
    if (!wanted()) return false;
    if (!open) return true;
    if (!open.canQuit) return false;
    await api.quitApplication(open);
    for (let i = 0; i < CLOSING_SECONDS; i++) {
      if (!wanted()) return false;
      if (!(await find())) return true;
      await new Promise((done) => setTimeout(done, 1000));
    }
  } catch {
    // It said no, or did not answer: the user is told that it is still open.
  }
  return false;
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
