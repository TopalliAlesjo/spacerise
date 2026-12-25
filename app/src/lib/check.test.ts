import { beforeEach, describe, expect, it, vi, type Mock } from "vitest";

/** What each command answers; a test can replace any of them. */
const engine = vi.hoisted(() => ({}) as Record<string, Mock<(...args: any[]) => any>>);

vi.mock("./api", async (original) => {
  const { errorMessage } = await original<typeof import("./api")>();
  const command = (name: string) => (...args: unknown[]) => engine[name](...args);
  const names = ["cancelOperation", "analyzeClean", "listApps", "startScan", "currentScan", "largeFiles", "userFolders", "duplicates", "screenshots", "restoreClean"];
  return { errorMessage, ...Object.fromEntries(names.map((n) => [n, command(n)])) };
});
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));

const NOW = Date.UTC(2026, 0, 10, 12) / 1000;
const HOUR = 3600;
const never = () => new Promise<never>(() => {});
const STEPS = ["analyzeClean", "listApps", "startScan", "largeFiles", "duplicates", "screenshots"];

/** The modules as they are when Spacerise opens. */
async function open() {
  vi.resetModules();
  const [check, tasks, app] = await Promise.all([import("./check.svelte"), import("./tasks.svelte"), import("./app.svelte")]);
  app.ui.home = "/home/me";
  return { ...check, ...tasks };
}

const started = () => STEPS.filter((name) => engine[name].mock.calls.length > 0);

beforeEach(() => {
  localStorage.clear();
  vi.spyOn(Date, "now").mockReturnValue(NOW * 1000);
  const found = { roots: [], files: [] };
  Object.assign(engine, {
    cancelOperation: vi.fn(async () => {}),
    analyzeClean: vi.fn(async () => ({ findings: [], total: 0, durationMs: 1, warnings: [] })),
    listApps: vi.fn(async () => []),
    startScan: vi.fn(async (path: string) => ({ root: { id: 0, size: 1 }, rootPath: path, stats: {}, permissionDenied: 0, changes: null })),
    currentScan: vi.fn(async () => null),
    largeFiles: vi.fn(async () => found),
    userFolders: vi.fn(async () => ({ home: "/home/me", downloads: "/home/me/Downloads", desktop: null })),
    duplicates: vi.fn(async () => ({ groups: [] })),
    screenshots: vi.fn(async () => found),
  });
});

describe("autoCheck", () => {
  it("starts nothing when it is off", async () => {
    const m = await open();
    m.autoCheck();
    expect(m.check.running).toBe(false);
    expect(started()).toEqual([]);
  });

  it.each([
    [12 * HOUR - 1, false],
    [12 * HOUR, true],
  ])("%i seconds after the last check: %s", async (age, starts) => {
    localStorage.setItem("autoCheck", "1");
    localStorage.setItem("lastCheck", String(NOW - age));
    engine.analyzeClean.mockImplementation(never);
    const m = await open();
    m.autoCheck();
    expect(m.check.running).toBe(starts);
    expect(started()).toEqual(starts ? ["analyzeClean"] : []);
  });

  it("starts nothing, and asks nothing, while a task runs", async () => {
    localStorage.setItem("autoCheck", "1");
    const m = await open();
    void m.runTask("scan", never);
    m.autoCheck();
    expect(m.check.running).toBe(false);
    expect(m.tasks.waiting).toBeNull();
    expect(started()).toEqual([]);
  });
});

describe("the check", () => {
  it("runs every step and remembers when", async () => {
    const m = await open();
    m.startCheck();
    await vi.waitFor(() => expect(m.check.running).toBe(false));
    expect(started()).toEqual(STEPS);
    expect(m.check.failed).toEqual([]);
    expect(m.check.last).toBe(NOW);
    expect(localStorage.getItem("lastCheck")).toBe(String(NOW));
  });

  it("notes a failed step and goes on with the next", async () => {
    engine.listApps.mockRejectedValue("no");
    const m = await open();
    m.startCheck();
    await vi.waitFor(() => expect(m.check.running).toBe(false));
    expect(m.check.failed).toEqual(["Applications"]);
    expect(started()).toEqual(STEPS);
    expect(m.check.last).toBe(NOW);
  });

  it("stops at a cancelled step and leaves the last result as it was", async () => {
    const before = NOW - 48 * HOUR;
    localStorage.setItem("lastCheck", String(before));
    engine.listApps.mockRejectedValue("cancelled");
    const m = await open();
    m.startCheck();
    await vi.waitFor(() => expect(m.check.running).toBe(false));
    expect(started()).toEqual(["analyzeClean", "listApps"]);
    expect(m.check.failed).toEqual([]);
    expect(m.check.last).toBe(before);
    expect(localStorage.getItem("lastCheck")).toBe(String(before));
  });

  it("cancelCheck cancels only the current step", async () => {
    engine.listApps.mockImplementation(never);
    const m = await open();
    const cancels = m.CHECK_STEPS.map((step) => vi.spyOn(step, "cancel"));
    m.startCheck();
    await vi.waitFor(() => expect(engine.listApps).toHaveBeenCalled());
    await m.cancelCheck();
    expect(cancels.map((c) => c.mock.calls.length)).toEqual([0, 1, 0, 0, 0]);
    expect(engine.cancelOperation).toHaveBeenCalledOnce();
    expect(m.check.running).toBe(false);
    expect(m.check.last).toBeNull();
    expect(started()).toEqual(["analyzeClean", "listApps"]);

    // Nothing runs any more: nothing to cancel.
    await m.cancelCheck();
    expect(engine.cancelOperation).toHaveBeenCalledOnce();
  });
});

describe("large files", () => {
  const summary = (path: string) => ({ root: { id: 0, size: 1 }, rootPath: path, stats: {}, permissionDenied: 0, changes: null });

  it("shows the scan that a search made, with its age", async () => {
    await open();
    const [{ scanState }, { findFiles }] = await Promise.all([import("./app.svelte"), import("./finders.svelte")]);
    engine.largeFiles.mockImplementation(async (_min, _limit, _type, onProgress) => (onProgress({ files: 1 }), { roots: [], files: [] }));
    engine.currentScan.mockResolvedValue(summary("/home/me"));
    findFiles("large");
    await vi.waitFor(() => expect(scanState.status).toBe("done"));
    expect(scanState.summary?.rootPath).toBe("/home/me");
    expect(scanState.scannedAt).toBe(NOW);
  });

  it("scans the same folder again, then lists its files", async () => {
    await open();
    const [{ scan, scanState }, { scanAgain, rescan }] = await Promise.all([import("./app.svelte"), import("./finders.svelte")]);
    await scan("/data");
    scanAgain();
    expect(rescan.running).toBe(true);
    await vi.waitFor(() => expect(rescan.running).toBe(false));
    expect(engine.startScan.mock.calls.map((c) => c[0])).toEqual(["/data", "/data"]);
    expect(engine.largeFiles).toHaveBeenCalledOnce();
    expect(scanState.status).toBe("done");
  });
});

it("an undo asks before it stops a scan", async () => {
  const m = await open();
  const { restores, undoClean } = await import("./app.svelte");
  engine.restoreClean = vi.fn(async () => ({ restored: 0, failed: 0, bytes: 0, scanOutdated: false, results: [] }));
  void m.runTask("scan", never);
  undoClean("clean-1");
  expect(engine.restoreClean).not.toHaveBeenCalled();
  expect(m.tasks.waiting?.kind).toBe("undo");
  m.tasks.waiting?.start();
  await vi.waitFor(() => expect(restores["clean-1"].running).toBe(false));
  expect(engine.restoreClean).toHaveBeenCalledExactlyOnceWith("clean-1");
});

it("“Undo a clean” opens the list of cleans, whatever tab was open", async () => {
  await open();
  const [{ historyOptions, openChanges, ui }, { commands }] = await Promise.all([import("./app.svelte"), import("./commands.svelte")]);
  openChanges();
  ui.view = "overview";
  commands().find((c) => c.id === "undo")?.run();
  expect(ui.view).toBe("history");
  expect(historyOptions.tab).toBe("cleans");
});
