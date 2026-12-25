import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", async (original) => ({
  errorMessage: (await original<typeof import("./api")>()).errorMessage,
  cancelOperation: vi.fn(async () => {}),
}));

type Tasks = typeof import("./tasks.svelte");
let m: Tasks;

beforeEach(async () => {
  vi.resetModules();
  m = await import("./tasks.svelte");
});

/** Work that ends when the test says so. */
function pending<T = void>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => ((resolve = yes), (reject = no)));
  return { promise, resolve, reject };
}

describe("whenFree", () => {
  it("starts at once when nothing runs", () => {
    const start = vi.fn();
    m.whenFree(start);
    expect(start).toHaveBeenCalledOnce();
    expect(m.tasks.waiting).toBeNull();
  });

  it("keeps the start waiting while a task runs", async () => {
    const work = pending();
    const running = m.runTask("scan", () => work.promise);
    const start = vi.fn();
    m.whenFree(start, "undo");
    expect(m.tasks.waiting?.kind).toBe("undo");
    work.resolve();
    await running;
    // Only the user's answer starts it.
    expect(start).not.toHaveBeenCalled();
    m.tasks.waiting?.start();
    expect(start).toHaveBeenCalledOnce();
  });

  it("keeps the start waiting while files are moved", async () => {
    const work = pending();
    const changing = m.whileChanging("clean", () => work.promise);
    const start = vi.fn();
    m.whenFree(start);
    expect(start).not.toHaveBeenCalled();
    expect(m.tasks.waiting?.kind).toBe("search");
    work.resolve();
    await changing;
  });
});

describe("runTask", () => {
  it("an older task that ends late does not clear a newer one", async () => {
    const older = pending();
    const newer = pending();
    const first = m.runTask("scan", () => older.promise);
    const second = m.runTask("search", () => newer.promise);
    older.reject("cancelled");
    await expect(first).rejects.toBe("cancelled");
    expect(m.tasks.running).toBe("search");
    newer.resolve();
    await second;
    expect(m.tasks.running).toBeNull();
  });

  it("a cancelled task that ends late does not clear the next one", async () => {
    const old = pending();
    const next = pending();
    const first = m.runTask("scan", () => old.promise);
    await m.cancelTask();
    expect(m.tasks.running).toBeNull();
    const second = m.runTask("apps", () => next.promise);
    old.resolve();
    await first;
    expect(m.tasks.running).toBe("apps");
    next.resolve();
    await second;
  });
});

it("whileChanging ends also with an error", async () => {
  const work = pending();
  const changing = m.whileChanging("restore", () => work.promise);
  expect(m.tasks.changing).toBe("restore");
  work.reject("no");
  await expect(changing).rejects.toBe("no");
  expect(m.tasks.changing).toBeNull();
});

describe("whileChanging", () => {
  it("a second one that is refused does not end the first", async () => {
    const undo = pending();
    const first = m.whileChanging("restore", () => undo.promise);
    await expect(m.whileChanging("purge", () => Promise.reject("busy"))).rejects.toBe("busy");
    expect(m.tasks.changing).toBe("restore");
    undo.resolve();
    await first;
    expect(m.tasks.changing).toBeNull();
  });
});
