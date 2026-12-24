// The full check: every search of Spacerise, one after the other, from one button. It only reads.
import * as api from "./api";
import { cancelScan, scan, ui } from "./app.svelte";
import { cancelApps, measureApps } from "./apps.svelte";
import { analyze, cancelAnalysis } from "./clean.svelte";
import { duplicateFinder, duplicateOptions, fileFinders, largeFromScan, searchDuplicates, searchScreenshots } from "./finders.svelte";
import { tasks, whenFree, type Outcome } from "./tasks.svelte";

interface Step {
  label: string;
  run: () => Promise<Outcome>;
  cancel: () => Promise<void>;
}

export const CHECK_STEPS: Step[] = [
  { label: "Caches and other junk", run: analyze, cancel: cancelAnalysis },
  { label: "Applications", run: measureApps, cancel: cancelApps },
  { label: "Your folders and large files", run: checkFolders, cancel: cancelScan },
  { label: "Duplicates in Downloads", run: checkDuplicates, cancel: duplicateFinder.cancel },
  { label: "Old screenshots", run: searchScreenshots, cancel: fileFinders.screenshots.cancel },
];

const STORAGE_KEY = "lastCheck";
const AUTO_KEY = "autoCheck";
/** Opening Spacerise again within this time does not check again. */
const AUTO_PAUSE = 12 * 3600;

export const check = $state({
  running: false,
  step: 0,
  /** Steps that ended with an error in the last check. The page of each says which. */
  failed: [] as string[],
  /** Unix seconds of the last complete check, also from earlier sessions. */
  last: Number(localStorage.getItem(STORAGE_KEY)) || null,
  /** Check when Spacerise opens. Only the user turns it on. */
  auto: localStorage.getItem(AUTO_KEY) === "1",
});

let generation = 0;

async function checkFolders(): Promise<Outcome> {
  if (!ui.home) return "failed";
  const outcome = await scan(ui.home);
  return outcome === "done" ? largeFromScan() : outcome;
}

async function checkDuplicates(): Promise<Outcome> {
  // Downloads is where copies pile up. The whole home folder would take minutes.
  const { downloads } = await api.userFolders();
  if (!downloads) return "done";
  if (tasks.running || tasks.changing) return "cancelled";
  duplicateOptions.root = downloads;
  return searchDuplicates();
}

export function setAutoCheck(on: boolean) {
  check.auto = on;
  localStorage.setItem(AUTO_KEY, on ? "1" : "0");
}

/** When Spacerise opens: checks if the user wants that, and never stops anything for it. */
export function autoCheck() {
  const recent = check.last !== null && Date.now() / 1000 - check.last < AUTO_PAUSE;
  if (check.auto && !recent && !tasks.running && !tasks.changing) run();
}

/** Asks first if that stops something else. */
export function startCheck() {
  whenFree(run);
}

async function run() {
  const mine = ++generation;
  check.running = true;
  check.failed = [];
  for (const [i, step] of CHECK_STEPS.entries()) {
    // Between two steps the user can start something else: the next step would stop it.
    if (i > 0 && (tasks.running || tasks.changing)) {
      check.running = false;
      return;
    }
    check.step = i;
    const outcome = await step.run().catch((): Outcome => "failed");
    if (mine !== generation) return;
    // The user stopped it, or started something else: going on would stop that.
    if (outcome === "cancelled") {
      check.running = false;
      return;
    }
    if (outcome === "failed") check.failed.push(step.label);
  }
  check.running = false;
  check.last = Math.floor(Date.now() / 1000);
  localStorage.setItem(STORAGE_KEY, String(check.last));
}

/** Stops here. What was found so far stays. */
export async function cancelCheck() {
  if (!check.running) return;
  generation++;
  check.running = false;
  await CHECK_STEPS[check.step].cancel();
}
