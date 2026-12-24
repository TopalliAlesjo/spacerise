// Smart Clean state: the last analysis and what the user selected.
import { SvelteSet } from "svelte/reactivity";
import * as api from "./api";
import { cancelTask, runTask, whenFree, type Outcome } from "./tasks.svelte";

export type CleanStatus = "idle" | "running" | "done" | "error";

export const cleanState = $state({
  status: "idle" as CleanStatus,
  progress: null as api.AnalyzeProgress | null,
  analysis: null as api.AnalysisView | null,
  error: "",
  selected: new SvelteSet<number>(),
});

let generation = 0;

/** Items that are pre-selected: safe and not permanent. Review/Caution items never are. */
export function defaultSelected(item: api.CleanItem): boolean {
  return item.risk === "safe" && !item.permanent;
}

/** Looks for what can be cleaned; asks first if that stops something else. */
export function runAnalysis() {
  whenFree(analyze);
}

/** Without asking: for a caller that already did. */
export async function analyze(): Promise<Outcome> {
  const mine = ++generation;
  cleanState.status = "running";
  cleanState.progress = null;
  cleanState.error = "";
  try {
    const analysis = await runTask("analysis", () =>
      api.analyzeClean([], (p) => {
        if (mine === generation) cleanState.progress = p;
      }),
    );
    if (mine !== generation) return "cancelled";
    cleanState.analysis = analysis;
    cleanState.selected.clear();
    for (const finding of analysis.findings) {
      for (const item of finding.items) {
        if (defaultSelected(item)) cleanState.selected.add(item.id);
      }
    }
    cleanState.status = "done";
    return "done";
  } catch (e) {
    if (mine !== generation) return "cancelled";
    const message = api.errorMessage(e);
    cleanState.status = message === "cancelled" ? (cleanState.analysis ? "done" : "idle") : "error";
    cleanState.error = message === "cancelled" ? "" : message;
    return message === "cancelled" ? "cancelled" : "failed";
  }
}

export async function cancelAnalysis() {
  generation++;
  cleanState.status = cleanState.analysis ? "done" : "idle";
  await cancelTask();
}

/** Forgets the analysis: after a clean it no longer matches the disk. */
export function resetAnalysis() {
  generation++;
  cleanState.status = "idle";
  cleanState.progress = null;
  cleanState.analysis = null;
  cleanState.error = "";
  cleanState.selected.clear();
}

export function allItems(): api.CleanItem[] {
  return cleanState.analysis?.findings.flatMap((f) => f.items) ?? [];
}

export function selectedItems(): api.CleanItem[] {
  return allItems().filter((i) => cleanState.selected.has(i.id));
}
