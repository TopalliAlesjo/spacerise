// Global UI state shared by views. Svelte 5 runes in a module.
import { save } from "@tauri-apps/plugin-dialog";
import * as api from "./api";
import { appsChanged } from "./apps.svelte";
import { resetAnalysis } from "./clean.svelte";
import { resetFinders } from "./finders.svelte";
import { cancelTask, runTask, whenFree, whileChanging, type Outcome } from "./tasks.svelte";
import { t, tb } from "./i18n.svelte";

export type View = "overview" | "scan" | "clean" | "apps" | "large" | "duplicates" | "memory" | "history" | "settings";
export type Theme = "system" | "light" | "dark";

/** Pages in sidebar order (also Cmd/Ctrl+1 to 9), grouped so it is clear where to start. */
export const NAV_GROUPS: { label: string; items: { view: View; label: string; icon: string }[] }[] = [
  { label: "", items: [{ view: "overview", label: "Overview", icon: "disk" }] },
  {
    label: "Clean",
    items: [
      { view: "clean", label: "Smart Clean", icon: "sparkles" },
      { view: "apps", label: "Applications", icon: "apps" },
    ],
  },
  {
    label: "Explore",
    items: [
      { view: "scan", label: "Space map", icon: "scan" },
      { view: "large", label: "Large & old files", icon: "file" },
      { view: "duplicates", label: "Duplicates", icon: "copy" },
    ],
  },
  {
    label: "System",
    items: [
      { view: "memory", label: "Memory", icon: "memory" },
      { view: "history", label: "History", icon: "history" },
      { view: "settings", label: "Settings", icon: "settings" },
    ],
  },
];

export const PAGES = NAV_GROUPS.flatMap((g) => g.items);


export const ui = $state({
  view: "overview" as View,
  theme: (localStorage.getItem("theme") as Theme | null) ?? "system",
  os: "" as string,
  version: "" as string,
  home: null as string | null,
});

/** Which tab the Memory page shows. */
export const memoryOptions = $state({ tab: "apps" as "apps" | "startup" });

export function openStartupPage() {
  memoryOptions.tab = "startup";
  ui.view = "memory";
}

/** Which tab the History page shows. */
export const historyOptions = $state({ tab: "cleans" as "cleans" | "changes" });

export function openChanges() {
  historyOptions.tab = "changes";
  ui.view = "history";
}

/** "Show in Finder" / "Show in Explorer" / "Show in folder", depending on the OS. */
export function revealLabel(): string {
  if (ui.os === "macos") return t("Show in Finder");
  if (ui.os === "windows") return t("Show in Explorer");
  return t("Show in folder");
}

/** Error of the last small action or preview, shown as a toast (or inside an open dialog). */
export const notice = $state({ error: "" });

/** Shows a file or folder in the system's file manager and reports a failure. */
export async function showInFileManager(path: string | Promise<string>) {
  notice.error = "";
  try {
    await api.revealPath(await path);
  } catch (e) {
    notice.error = t("Could not show this item: {error}", { error: tb(api.errorMessage(e)) });
  }
}

export async function openTrash() {
  notice.error = "";
  try {
    await api.openTrash();
  } catch (e) {
    notice.error = t("Could not open the Trash: {error}", { error: tb(api.errorMessage(e)) });
  }
}

export function setTheme(theme: Theme) {
  ui.theme = theme;
  localStorage.setItem("theme", theme);
  document.documentElement.dataset.theme = theme;
}

export type ScanStatus = "idle" | "scanning" | "done" | "error";

export const scanState = $state({
  status: "idle" as ScanStatus,
  path: "",
  progress: null as api.ScanProgress | null,
  summary: null as api.ScanSummary | null,
  error: "",
  /** Node shown in the scan view. */
  currentId: 0,
  crossFilesystems: false,
  /** Items were put back after this scan: its totals miss them. */
  outdated: false,
});

// Each scan gets a number; results of a scan the user cancelled are ignored, even if the
// backend is still blocked (for example on a macOS permission prompt).
let generation = 0;

/** Scans a folder; asks first if that stops something else. */
export function startScan(path: string) {
  whenFree(() => {
    ui.view = "scan";
    scan(path);
  });
}

/** Without asking, and without leaving the page: for a caller that already asked. */
export async function scan(path: string): Promise<Outcome> {
  const mine = ++generation;
  scanState.status = "scanning";
  scanState.path = path;
  scanState.progress = null;
  scanState.error = "";
  try {
    const summary = await runTask("scan", () =>
      api.startScan(path, scanState.crossFilesystems, (p) => {
        if (mine === generation) scanState.progress = p;
      }),
    );
    if (mine !== generation) return "cancelled";
    scanState.summary = summary;
    scanState.currentId = summary.root.id;
    scanState.status = "done";
    scanState.outdated = false;
    return "done";
  } catch (e) {
    if (mine !== generation) return "cancelled";
    const message = api.errorMessage(e);
    if (message === "cancelled") {
      leaveScan();
      return "cancelled";
    }
    scanState.error = message;
    scanState.status = "error";
    return "failed";
  }
}

function leaveScan() {
  scanState.status = scanState.summary ? "done" : "idle";
  // Starting another search cancels a scan too: do not take the user away from that page.
  if (!scanState.summary && ui.view === "scan") ui.view = "overview";
}

export async function cancelScan() {
  generation++;
  leaveScan();
  await cancelTask();
}

/** Restores the last scan after a window reload. */
export async function restoreScan() {
  const summary = await api.currentScan();
  if (summary) {
    scanState.summary = summary;
    scanState.path = summary.rootPath;
    scanState.currentId = summary.root.id;
    scanState.status = "done";
  }
}

// ── Clean preview (shared by every view that can clean) ───────────────────────

export const preview = $state({
  plan: null as api.PlanView | null,
  loading: false,
  /** The app being uninstalled, when that is what the plan is for. */
  app: null as { name: string; path: string | null } | null,
  /** Bumped after each real clean or undo so views can refresh. */
  cleans: 0,
});

async function openPreview(build: () => Promise<api.PlanView | null>, app: api.AppView | null = null) {
  preview.loading = true;
  notice.error = "";
  try {
    const plan = await build();
    preview.app = app && { name: app.name, path: app.path };
    preview.plan = plan;
  } catch (e) {
    // The advice that ends some engine texts is already in the sentence around them.
    const error = api.errorMessage(e).replace(/: list them again$|\.$/, "");
    notice.error = app ? t("Could not prepare to uninstall {name}: {error}. Refresh the list.", { name: app.name, error: tb(error) }) : api.errorMessage(e);
  } finally {
    preview.loading = false;
  }
}

export const reviewItems = (ids: number[]) => openPreview(() => api.previewClean(ids));
export const reviewPaths = (paths: string[]) => openPreview(() => api.previewPaths(paths));
export const reviewUninstall = (app: api.AppView, includeData: boolean) =>
  openPreview(() => api.previewUninstall(app.id, includeData), app);

export const reviewLeftBehind = (id: string) => openPreview(() => api.previewLeftBehind(id));

export function closePreview() {
  preview.plan = null;
  preview.app = null;
  notice.error = "";
}

export function cleanFinished(report: api.CleanReport) {
  if (report.cleaned === 0 && report.freedBytes === 0) return;
  appsChanged(report.results.flatMap((r) => (r.path && r.outcome.status === "trashed" ? [r.path] : [])));
  diskChanged();
  refreshScanSummary();
}

/** Whatever page the change started from, results shown elsewhere no longer match the disk. */
function diskChanged() {
  preview.cleans += 1;
  resetAnalysis();
  resetFinders();
}

// ── Undo a clean ──────────────────────────────────────────────────────────────

export interface Restore {
  running: boolean;
  report: api.RestoreReport | null;
  error: string;
}

/** Undo results by clean, so they stay in sight in History as well as in the dialog. */
export const restores = $state<Record<string, Restore>>({});

export async function undoClean(id: string) {
  if (restores[id]?.running) return;
  restores[id] = { running: true, report: null, error: "" };
  try {
    const report = await whileChanging("restore", () => api.restoreClean(id));
    restores[id] = { running: false, report, error: "" };
    if (report.restored > 0) {
      if (scanState.summary && report.scanOutdated) scanState.outdated = true;
      appsChanged([]);
      diskChanged();
    }
  } catch (e) {
    restores[id] = { running: false, report: null, error: api.errorMessage(e) };
  }
}

// ── Free the space of a clean ─────────────────────────────────────────────────

/** The clean whose space the user is asked about. */
export const purging = $state({ ask: null as { id: string; count: number; size: number } | null });

/** Results by clean, like those of an undo. */
export const purges = $state<Record<string, { running: boolean; report: api.PurgeReport | null; error: string }>>({});

export async function purgeClean(id: string) {
  if (purges[id]?.running) return;
  purges[id] = { running: true, report: null, error: "" };
  try {
    const report = await whileChanging("purge", () => api.purgeClean(id));
    purges[id] = { running: false, report, error: "" };
    // The trash is not part of any result on screen, but the disks and the history are.
    preview.cleans += 1;
  } catch (e) {
    purges[id] = { running: false, report: null, error: api.errorMessage(e) };
  }
}

// ── Export the space map ──────────────────────────────────────────────────────

export const exporting = $state({
  running: false,
  done: null as { rows: number; path: string } | null,
  error: "",
});

/** Asks where to save, then writes the folder shown in the space map as CSV. */
export async function exportFolder(id: number, name: string) {
  if (exporting.running) return;
  exporting.running = true;
  exporting.done = null;
  exporting.error = "";
  try {
    const safeName = name.replace(/[\\/:*?"<>|]+/g, " ").trim() || "scan";
    const path = await save({
      title: t("Save as CSV"),
      defaultPath: `Spacerise ${safeName}.csv`,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (path) exporting.done = { rows: await api.exportScan(id, path), path };
  } catch (e) {
    exporting.error = api.errorMessage(e);
  } finally {
    exporting.running = false;
  }
}

/** The backend already took the cleaned items out of the scan: read the new totals. */
async function refreshScanSummary() {
  if (!scanState.summary) return;
  const mine = generation;
  try {
    const summary = await api.currentScan();
    if (summary && mine === generation) scanState.summary = summary;
  } catch {
    // The old totals stay until the next scan.
  }
}
