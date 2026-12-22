// State of the finders (large files, old files, duplicates). It lives here, not in the views,
// so results and selection are still there when the user leaves a page and comes back.
import { SvelteSet } from "svelte/reactivity";
import * as api from "./api";
import { scanState } from "./app.svelte";
import { cancelTask, runTask, whenFree } from "./tasks.svelte";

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
    async run(search: (onProgress: (p: Progress) => void) => Promise<Result>, stopsOthers = true) {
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
        if (mine === generation) state.result = result;
      } catch (e) {
        const message = api.errorMessage(e);
        if (mine === generation && message !== "cancelled") state.error = message;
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

export type FilesTab = "large" | "old" | "empty";

export const filesOptions = $state({
  tab: "large" as FilesTab,
  minLarge: 500e6,
  onlyType: null as api.FileType | null,
  months: 6,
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
};

export function findFiles(tab: "large" | "old") {
  const { minLarge, onlyType, months } = filesOptions;
  if (tab === "old") return whenFree(() => fileFinders.old.run(() => api.oldFiles(months, 1e6)));
  const search = (onProgress: (p: api.ScanProgress) => void) => api.largeFiles(minLarge, 500, onlyType, onProgress);
  // With a finished scan this only reads its results, so it stops nothing.
  if (scanState.summary) fileFinders.large.run(search, false);
  else whenFree(() => fileFinders.large.run(search));
}

export const duplicateOptions = $state({ root: "", minSize: 1e6 });
export const duplicateFinder = createFinder<api.DuplicateReport, api.DuplicateProgress>();

export function findDuplicates() {
  const { root, minSize } = duplicateOptions;
  whenFree(() => duplicateFinder.run((onProgress) => api.duplicates(root, minSize, onProgress)));
}

/** After a clean, none of these results match the disk any more. */
export function resetFinders() {
  fileFinders.large.reset();
  fileFinders.old.reset();
  emptyFinder.reset();
  duplicateFinder.reset();
}
