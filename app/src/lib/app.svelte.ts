// Global UI state shared by views. Svelte 5 runes in a module.
import * as api from "./api";
import { resetAnalysis } from "./clean.svelte";
import { resetFinders } from "./finders.svelte";
import { t, tb } from "./i18n.svelte";

export type View = "overview" | "scan" | "clean" | "large" | "duplicates" | "memory" | "history" | "settings";
export type Theme = "system" | "light" | "dark";

export const ui = $state({
  view: "overview" as View,
  theme: (localStorage.getItem("theme") as Theme | null) ?? "system",
  os: "" as string,
  version: "" as string,
  home: null as string | null,
});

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
});

// Each scan gets a number; results of a scan the user cancelled are ignored, even if the
// backend is still blocked (for example on a macOS permission prompt).
let generation = 0;

export async function startScan(path: string) {
  const mine = ++generation;
  scanState.status = "scanning";
  scanState.path = path;
  scanState.progress = null;
  scanState.error = "";
  ui.view = "scan";
  try {
    const summary = await api.startScan(path, scanState.crossFilesystems, (p) => {
      if (mine === generation) scanState.progress = p;
    });
    if (mine !== generation) return;
    scanState.summary = summary;
    scanState.currentId = summary.root.id;
    scanState.status = "done";
  } catch (e) {
    if (mine !== generation) return;
    const message = api.errorMessage(e);
    if (message === "cancelled") {
      leaveScan();
    } else {
      scanState.error = message;
      scanState.status = "error";
    }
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
  await api.cancelOperation();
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
  /** Bumped after each real clean so views can refresh. */
  cleans: 0,
});

async function openPreview(build: () => Promise<api.PlanView>) {
  preview.loading = true;
  notice.error = "";
  try {
    preview.plan = await build();
  } catch (e) {
    notice.error = api.errorMessage(e);
  } finally {
    preview.loading = false;
  }
}

export const reviewItems = (ids: number[]) => openPreview(() => api.previewClean(ids));
export const reviewPaths = (paths: string[]) => openPreview(() => api.previewPaths(paths));

export function closePreview() {
  preview.plan = null;
  notice.error = "";
}

export function cleanFinished(report: api.CleanReport) {
  if (report.cleaned === 0 && report.freedBytes === 0) return;
  preview.cleans += 1;
  // Whatever page the clean started from, results shown elsewhere no longer match the disk.
  resetAnalysis();
  resetFinders();
  refreshScanSummary();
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
