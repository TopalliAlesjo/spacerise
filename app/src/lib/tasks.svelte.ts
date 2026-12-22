// The engine runs one long task at a time: starting another stops the one before. This is
// where every scan and search goes through, so that the user is asked before that happens.
import * as api from "./api";

export type Task = "scan" | "analysis" | "apps" | "search";

export const tasks = $state({
  running: null as Task | null,
  /** Files are being moved: nothing else may start until it ends. */
  changing: null as "clean" | "restore" | null,
  /** A start that waits for the user's answer. */
  waiting: null as { start: () => void } | null,
});

let current = 0;

/** Marks a long task as running until it ends or another takes its place. */
export async function runTask<T>(task: Task, work: () => Promise<T>): Promise<T> {
  const mine = ++current;
  tasks.running = task;
  try {
    return await work();
  } finally {
    if (mine === current) tasks.running = null;
  }
}

export async function cancelTask() {
  current++;
  tasks.running = null;
  await api.cancelOperation();
}

/** Starts at once when nothing is running; otherwise asks first. */
export function whenFree(start: () => void) {
  if (tasks.running || tasks.changing) tasks.waiting = { start };
  else start();
}

/** Marks a clean or an undo as under way. */
export async function whileChanging<T>(kind: "clean" | "restore", work: () => Promise<T>): Promise<T> {
  tasks.changing = kind;
  try {
    return await work();
  } finally {
    tasks.changing = null;
  }
}
