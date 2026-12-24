// State of the finders (large files, old files, duplicates). It lives here, not in the views,
// so results and selection are still there when the user leaves a page and comes back.
import { SvelteSet } from "svelte/reactivity";
import * as api from "./api";
import { scanState } from "./app.svelte";
import { cancelTask, runTask, whenFree, type Outcome } from "./tasks.svelte";
import { needsVerify } from "./verify";

function createFinder<Result, Progress>() {
  const state = $state({
    result: null as Result | null,
    running: false,
    progress: null as Progress | null,
    error: "",
  });
  const selected = new SvelteSet<string>();
  // Results of a search that was cancelled or replaced are ignored.
  let generation = 0;
  /** Whether the search under way is one the engine would stop for another. */
  let exclusive = true;

  function reset() {
    generation++;
    state.result = null;
    state.running = false;
    state.progress = null;
    state.error = "";
    selected.clear();
  }

  return {
    state,
    selected,
    /** Forgets the results, for example because a clean made them out of date. */
    reset,
    async run(search: (onProgress: (p: Progress) => void) => Promise<Result>, stopsOthers = true): Promise<Outcome> {
      reset();
      exclusive = stopsOthers;
      const mine = generation;
      state.running = true;
      try {
        const start = () =>
          search((p) => {
            if (mine === generation) state.progress = p;
          });
        const result = await (exclusive ? runTask("search", start) : start());
        if (mine !== generation) return "cancelled";
        state.result = result;
        return "done";
      } catch (e) {
        const message = api.errorMessage(e);
        if (mine !== generation || message === "cancelled") return "cancelled";
        state.error = message;
        return "failed";
      } finally {
        if (mine === generation) state.running = false;
      }
    },
    async cancel() {
      reset();
      if (exclusive) await cancelTask();
    },
  };
}

export type FilesTab = "large" | "old" | "screenshots" | "empty";

export const filesOptions = $state({
  tab: "large" as FilesTab,
  minLarge: 500e6,
  onlyType: null as api.FileType | null,
  months: 6,
  /** Screenshots at least this old. */
  shotDays: 30,
  /** Where to look for empty folders; null is the home folder. */
  emptyRoot: null as string | null,
});

export const emptyFinder = createFinder<api.EmptyFolders, never>();

export function findEmptyFolders() {
  whenFree(() => emptyFinder.run(() => api.emptyFolders(filesOptions.emptyRoot)));
}

/** One finder per tab, so a search always lands under the tab that started it. */
export const fileFinders = {
  large: createFinder<api.FoundFiles, api.ScanProgress>(),
  old: createFinder<api.FoundFiles, api.ScanProgress>(),
  screenshots: createFinder<api.FoundFiles, api.ScanProgress>(),
};

/** Large files of the last scan. Only reads its results, so it stops nothing. */
export function largeFromScan(): Promise<Outcome> {
  const { minLarge, onlyType } = filesOptions;
  return fileFinders.large.run((onProgress) => api.largeFiles(minLarge, 500, onlyType, onProgress), false);
}

export const searchScreenshots = () => fileFinders.screenshots.run(() => api.screenshots(filesOptions.shotDays));

export function findFiles(tab: "large" | "old" | "screenshots") {
  const { minLarge, onlyType, months } = filesOptions;
  if (tab === "screenshots") return whenFree(searchScreenshots);
  if (tab === "old") return whenFree(() => fileFinders.old.run(() => api.oldFiles(months, 1e6)));
  if (scanState.summary) largeFromScan();
  else whenFree(() => fileFinders.large.run((onProgress) => api.largeFiles(minLarge, 500, onlyType, onProgress)));
}

/** `searched` is the folder the results are about. */
export const duplicateOptions = $state({ root: "", minSize: 1e6, searched: "" });
export const duplicateFinder = createFinder<api.DuplicateReport, api.DuplicateProgress>();

export function searchDuplicates(): Promise<Outcome> {
  const { root, minSize } = duplicateOptions;
  duplicateOptions.searched = root;
  return duplicateFinder.run((onProgress) => api.duplicates(root, minSize, onProgress));
}

export function findDuplicates() {
  whenFree(searchDuplicates);
}

/** What removing copies could free: one copy always stays, and so does every DLL file. */
export function removableCopies(group: api.DuplicateGroup): number {
  const candidates = group.files.filter((f) => !needsVerify(f.path)).length;
  return Math.min(candidates, group.files.length - 1) * group.size;
}

/** After a clean, none of these results match the disk any more. */
export function resetFinders() {
  fileFinders.large.reset();
  fileFinders.old.reset();
  fileFinders.screenshots.reset();
  emptyFinder.reset();
  duplicateFinder.reset();
}
