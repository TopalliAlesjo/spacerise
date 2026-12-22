// State of the finders (large files, old files, duplicates). It lives here, not in the views,
// so results and selection are still there when the user leaves a page and comes back.
import { SvelteSet } from "svelte/reactivity";
import * as api from "./api";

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
    async run(search: (onProgress: (p: Progress) => void) => Promise<Result>) {
      reset();
      const mine = generation;
      state.running = true;
      try {
        const result = await search((p) => {
          if (mine === generation) state.progress = p;
        });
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
      await api.cancelOperation();
    },
  };
}

export type FilesTab = "large" | "old";

export const filesOptions = $state({
  tab: "large" as FilesTab,
  minLarge: 500e6,
  onlyType: null as api.FileType | null,
  months: 6,
});

/** One finder per tab, so a search always lands under the tab that started it. */
export const fileFinders = {
  large: createFinder<api.FoundFiles, api.ScanProgress>(),
  old: createFinder<api.FoundFiles, api.ScanProgress>(),
};

export function findFiles(tab: FilesTab) {
  const { minLarge, onlyType, months } = filesOptions;
  return fileFinders[tab].run((onProgress) =>
    tab === "large" ? api.largeFiles(minLarge, 500, onlyType, onProgress) : api.oldFiles(months, 1e6),
  );
}

export const duplicateOptions = $state({ root: "", minSize: 1e6 });
export const duplicateFinder = createFinder<api.DuplicateReport, api.DuplicateProgress>();

export function findDuplicates() {
  const { root, minSize } = duplicateOptions;
  return duplicateFinder.run((onProgress) => api.duplicates(root, minSize, onProgress));
}

/** After a clean, none of these results match the disk any more. */
export function resetFinders() {
  fileFinders.large.reset();
  fileFinders.old.reset();
  duplicateFinder.reset();
}
