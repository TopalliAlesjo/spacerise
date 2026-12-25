import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AnalysisView, CleanReport, FoundFiles, Outcome, PlanView, ScanSummary } from "./api";

const api = vi.hoisted(() => ({
  previewPaths: vi.fn(),
  previewClean: vi.fn(),
  currentScan: vi.fn(),
  startScan: vi.fn(),
  cancelOperation: vi.fn(),
  restoreClean: vi.fn(),
  purgeClean: vi.fn(),
  exportScan: vi.fn(),
}));
const dialog = vi.hoisted(() => ({ save: vi.fn(), open: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);
vi.mock("./api", async (original) => {
  const { errorMessage } = await original<typeof import("./api")>();
  return { errorMessage, ...api };
});

const plan = (planId: number) => ({ planId, entries: [], refused: [] }) as unknown as PlanView;
const scan = (scanId: number, id = 0) => ({ scanId, rootPath: `/${scanId}`, root: { id } }) as ScanSummary;

let app: typeof import("./app.svelte");
let finders: typeof import("./finders.svelte");
let clean: typeof import("./clean.svelte");
beforeEach(async () => {
  vi.resetModules();
  Object.values(api).forEach((mock) => mock.mockReset());
  api.currentScan.mockResolvedValue(null);
  app = await import("./app.svelte");
  finders = await import("./finders.svelte");
  clean = await import("./clean.svelte");
});

describe("a review", () => {
  it("does not take the place of one that is loading or open", async () => {
    let answer = (_: PlanView) => {};
    api.previewPaths.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const first = app.reviewPaths(["/a"], "large");
    await app.reviewPaths(["/b"]);
    expect(app.preview.loading).toBe(true);
    answer(plan(1));
    await first;
    await app.reviewPaths(["/c"]);
    expect(app.preview.plan?.planId).toBe(1);
    expect(api.previewPaths.mock.calls).toEqual([[["/a"], "large"]]);

    app.closePreview();
    api.previewPaths.mockResolvedValueOnce(plan(2));
    await app.reviewPaths(["/c"]);
    expect(api.previewPaths).toHaveBeenLastCalledWith(["/c"], null);
    expect(app.preview.plan?.planId).toBe(2);
  });

  it("says which analysis the items are from", async () => {
    await app.reviewItems([1]);
    expect(api.previewClean).not.toHaveBeenCalled();
    clean.cleanState.analysis = { analysisId: 5, findings: [] } as unknown as AnalysisView;
    api.previewClean.mockResolvedValueOnce(plan(1));
    await app.reviewItems([1, 2]);
    expect(api.previewClean).toHaveBeenCalledWith(5, [1, 2]);
  });
});

describe("stopping a scan", () => {
  beforeEach(async () => {
    api.startScan.mockResolvedValueOnce(scan(1));
    await app.scan("/1");
    app.scanState.currentId = 7;
    api.startScan.mockReturnValueOnce(new Promise(() => {}));
    void app.scan("/2");
  });

  it("goes back to the scan before it", async () => {
    api.currentScan.mockResolvedValue(scan(1));
    await app.cancelScan();
    expect(app.scanState).toMatchObject({ status: "done", currentId: 7, summary: { scanId: 1 } });
  });

  it("shows the new scan when it had just ended", async () => {
    api.currentScan.mockResolvedValue(scan(2, 3));
    await app.cancelScan();
    expect(app.scanState).toMatchObject({ status: "done", path: "/2", currentId: 3, summary: { scanId: 2 } });
  });

  it("does not touch a scan started meanwhile", async () => {
    let answer = (_: ScanSummary) => {};
    api.currentScan.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const stopping = app.cancelScan();
    await vi.waitFor(() => expect(api.currentScan).toHaveBeenCalled());
    api.startScan.mockReturnValueOnce(new Promise(() => {}));
    void app.scan("/3");
    answer(scan(2));
    await stopping;
    expect(app.scanState).toMatchObject({ status: "scanning", path: "/3", summary: { scanId: 1 } });
  });
});

describe("search results", () => {
  const large = () => finders.fileFinders.large;
  const paths = () => large().state.result?.files.map((f) => f.path);
  const result = (path: string, outcome: Outcome, partlyFreed = 0) => ({ label: path, path, size: 1, ruleId: "user", outcome, partlyFreed, restored: false });

  beforeEach(async () => {
    const files = ["/a", "/b", "/c", "/d", "/e"].map((path) => ({ path, size: 1, mtime: 0, lastUsed: 0, fileType: "other" as const }));
    await large().run(async (): Promise<FoundFiles> => ({ roots: ["/"], files }));
  });

  it("lose only what a clean removed", () => {
    const results = [
      result("/a", { status: "trashed" }),
      result("/b", { status: "deleted" }),
      result("/c", { status: "failed", error: "partly removed (1 B), then stopped: x" }, 1),
      result("/d", { status: "skipped", reason: "changed" }),
    ];
    app.cleanFinished({ id: "1", mode: "trash", startedAt: 0, durationMs: 0, freedBytes: 3, cleaned: 2, skipped: 1, failed: 1, results } satisfies CleanReport);
    expect(paths()).toEqual(["/c", "/d", "/e"]);
    expect(app.preview.cleans).toBe(1);
  });

  it("are all forgotten after an undo", async () => {
    api.restoreClean.mockResolvedValueOnce({ restored: 1, failed: 0, bytes: 1, scanOutdated: false, results: [] });
    app.undoClean("1");
    await vi.waitFor(() => expect(paths()).toBeUndefined());
  });
});

it("scanning again can be cancelled while the engine is blocked", async () => {
  api.startScan.mockResolvedValueOnce(scan(1));
  await app.scan("/1");
  api.startScan.mockReturnValueOnce(new Promise(() => {}));
  finders.scanAgain();
  expect(finders.rescan.running).toBe(true);
  await app.cancelScan();
  await vi.waitFor(() => expect(finders.rescan.running).toBe(false));
  expect(app.scanState).toMatchObject({ status: "done", path: "/1" });
});

it.each([[1, null], [0, "kept"]])("freeing %i items of a clean leaves this of the analysis: %s", async (deleted, left) => {
  clean.cleanState.analysis = "kept" as unknown as AnalysisView;
  api.purgeClean.mockResolvedValue({ deleted, bytes: deleted, problems: [] });
  await app.purgeClean("a");
  expect(clean.cleanState.analysis).toBe(left);
});

it("exports from the scan on screen, not from one that ends while the dialog is open", async () => {
  api.startScan.mockResolvedValueOnce(scan(1)).mockResolvedValueOnce(scan(2));
  await app.scan("/1");
  let choose = (_: string) => {};
  dialog.save.mockReturnValueOnce(new Promise((resolve) => (choose = resolve)));
  api.exportScan.mockResolvedValue(3);
  const exported = app.exportFolder(7, "x");
  await app.scan("/2");
  choose("/x.csv");
  await exported;
  expect(api.exportScan).toHaveBeenCalledExactlyOnceWith(1, 7, "/x.csv");
});
