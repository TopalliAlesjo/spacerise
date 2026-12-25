// State of the finders (large files, old files, duplicates). It lives here, not in the views,
// so results and selection are still there when the user leaves a page and comes back.
import { SvelteSet } from "svelte/reactivity";
import * as api from "./api";
import { restoreScan, scan, scanState } from "./app.svelte";
import { cancelTask, runTask, whenFree, type Outcome } from "./tasks.svelte";
import { needsVerify } from "./verify";

/**
 * `pathsOf` lists what can be selected in a result. `mayMiss` tells whether a search left some out,
 * because it lists only so many.
 */
function createFinder<Result, Progress>(pathsOf: (result: Result) => string[], mayMiss: (result: Result) => boolean = () => false) {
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
  let cut = false;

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
    /**
     * Replaces the results with what is left of them, and forgets the selection of the rest. When
     * nothing is left of a list that was cut, there is more to find: the page offers a new search.
     */
    update(change: (result: Result) => Result) {
      // A search under way may have seen what is gone.
      if (state.running) return reset();
      if (!state.result) return;
      const result = change(state.result);
      const left = new Set(pathsOf(result));
      if (cut && left.size === 0) return reset();
      state.result = result;
      for (const path of [...selected]) if (!left.has(path)) selected.delete(path);
    },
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
        cut = mayMiss(result);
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

export const emptyFinder = createFinder<api.EmptyFolders, never>(
  (r) => r.folders.map((f) => f.path),
  (r) => r.truncated,
);

export function findEmptyFolders() {
  whenFree(() => emptyFinder.run(() => api.emptyFolders(filesOptions.emptyRoot)));
}

/** Large files listed at once. */
const MAX_LARGE = 500;
const filePaths = (r: api.FoundFiles) => r.files.map((f) => f.path);

/** One finder per tab, so a search always lands under the tab that started it. */
export const fileFinders = {
  large: createFinder<api.FoundFiles, api.ScanProgress>(filePaths, (r) => r.files.length >= MAX_LARGE),
  old: createFinder<api.FoundFiles, api.ScanProgress>(filePaths),
  screenshots: createFinder<api.FoundFiles, api.ScanProgress>(filePaths),
};

/** Large files of the last scan. Only reads its results, so it stops nothing. */
export function largeFromScan(): Promise<Outcome> {
  const { minLarge, onlyType } = filesOptions;
  return fileFinders.large.run((onProgress) => api.largeFiles(minLarge, MAX_LARGE, onlyType, onProgress), false);
}

export const searchScreenshots = () => fileFinders.screenshots.run(() => api.screenshots(filesOptions.shotDays));

export function findFiles(tab: "large" | "old" | "screenshots") {
  const { months } = filesOptions;
  if (tab === "screenshots") return whenFree(searchScreenshots);
  if (tab === "old") return whenFree(() => fileFinders.old.run(() => api.oldFiles(months, 1e6)));
  if (scanState.summary) largeFromScan();
  else whenFree(largeWithScan);
}

/** Without a scan the engine makes one of the home folder: the space map shows it too. */
async function largeWithScan() {
  const { minLarge, onlyType } = filesOptions;
  const { large } = fileFinders;
  const outcome = await large.run((onProgress) => api.largeFiles(minLarge, MAX_LARGE, onlyType, onProgress));
  // Without progress the engine had a scan already, of unknown age.
  if (outcome === "done") await restoreScan(large.state.progress ? Date.now() / 1000 : null).catch(() => {});
}

/** The scan behind the large files is being made again. */
export const rescan = $state({ running: false });

/** Scans the same folder again, then lists its large files. */
export function scanAgain() {
  const path = scanState.summary?.rootPath;
  if (!path) return;
  whenFree(async () => {
    rescan.running = true;
    try {
      const outcome = await scan(path);
      if (outcome === "done") await largeFromScan();
      else if (outcome === "failed") {
        fileFinders.large.reset();
        fileFinders.large.state.error = scanState.error;
      }
    } finally {
      rescan.running = false;
    }
  });
}

/** `searched` is the folder the results are about. */
export const duplicateOptions = $state({ root: "", minSize: 1e6, searched: "" });
export const duplicateFinder = createFinder<api.DuplicateReport, api.DuplicateProgress>((r) => r.groups.flatMap((g) => g.files.map((f) => f.path)));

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

/** Every copy except the oldest of each group. DLL files are never selected. */
export function copiesToRemove(groups: api.DuplicateGroup[]): string[] {
  return groups.flatMap((g) => g.files.slice(1).map((f) => f.path)).filter((path) => !needsVerify(path));
}

/** Whether no copy of some group would stay. The engine refuses that too. */
export function allCopiesSelected(groups: api.DuplicateGroup[], selected: { has(path: string): boolean }): boolean {
  return groups.some((g) => g.files.every((f) => selected.has(f.path)));
}

/** Tells whether a path is one of these or inside one. */
function insideAny(paths: string[]): (path: string) => boolean {
  // A scan of the whole disk on macOS has another name for the same files.
  const usual = (path: string) => path.replace(/^\/System\/Volumes\/Data(?=\/)/, "");
  const all = new Set(paths.map(usual));
  return (path) => {
    const separator = path.startsWith("/") ? "/" : "\\";
    for (let p = usual(path); p; p = p.slice(0, Math.max(0, p.lastIndexOf(separator)))) {
      if (all.has(p)) return true;
    }
    return false;
  };
}

/** Takes what a clean removed out of the results. The rest can still be chosen from. */
export function dropCleaned(paths: string[]) {
  const gone = insideAny(paths);
  for (const finder of Object.values(fileFinders)) {
    finder.update((r) => ({ ...r, files: r.files.filter((f) => !gone(f.path)) }));
  }
  emptyFinder.update((r) => ({ ...r, folders: r.folders.filter((f) => !gone(f.path)) }));
  duplicateFinder.update((r) => {
    const groups = r.groups
      .map((g) => ({ ...g, files: g.files.filter((f) => !gone(f.path)) }))
      // The last copy is not a duplicate.
      .filter((g) => g.files.length > 1)
      .map((g) => ({ ...g, wasted: g.size * (g.files.length - 1) }));
    return { ...r, groups, wasted: groups.reduce((sum, g) => sum + g.wasted, 0) };
  });
}

/** After an undo, these results miss what is back. */
export function resetFinders() {
  fileFinders.large.reset();
  fileFinders.old.reset();
  fileFinders.screenshots.reset();
  emptyFinder.reset();
  duplicateFinder.reset();
}
