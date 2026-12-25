import { beforeEach, expect, it, vi } from "vitest";
import type { AnalysisView, CleanItem, Finding } from "./api";

const analyzeClean = vi.hoisted(() => vi.fn());
vi.mock("./api", async (original) => {
  const { errorMessage } = await original<typeof import("./api")>();
  return { errorMessage, analyzeClean, cancelOperation: vi.fn() };
});

const item = (id: number, extra: Partial<CleanItem> = {}) => ({ id, label: `/${id}`, risk: "safe", permanent: false, size: 1, ...extra }) as CleanItem;
const analysis = (analysisId: number, ...items: CleanItem[]): AnalysisView => ({
  analysisId,
  findings: [{ items, toVerify: [] } as unknown as Finding],
  total: 1,
  durationMs: 1,
  warnings: [],
});

let clean: typeof import("./clean.svelte");
beforeEach(async () => {
  vi.resetModules();
  analyzeClean.mockReset();
  clean = await import("./clean.svelte");
});

it("selects only items that are Safe and not permanent", async () => {
  analyzeClean.mockResolvedValue(analysis(1, item(0), item(1, { risk: "review" }), item(2, { risk: "caution" }), item(3, { permanent: true }), item(4)));
  expect(await clean.analyze()).toBe("done");
  expect([...clean.cleanState.selected]).toEqual([0, 4]);
  expect(clean.selectedItems().map((i) => i.id)).toEqual([0, 4]);
});

it.each([
  ["cancelled", "cancelled", "done", ""],
  ["disk on fire", "failed", "error", "disk on fire"],
])("keeps the old analysis and selection when the next one ends with %j", async (answer, outcome, status, error) => {
  analyzeClean.mockResolvedValueOnce(analysis(1, item(0), item(1)));
  await clean.analyze();
  clean.cleanState.selected.delete(1);
  analyzeClean.mockRejectedValueOnce(answer);
  expect(await clean.analyze()).toBe(outcome);
  expect(clean.cleanState).toMatchObject({ status, error });
  expect(clean.cleanState.analysis?.analysisId).toBe(1);
  expect([...clean.cleanState.selected]).toEqual([0]);
});

it("ignores an analysis that ends after it was stopped", async () => {
  analyzeClean.mockResolvedValueOnce(analysis(1, item(0), item(1)));
  await clean.analyze();
  clean.cleanState.selected.delete(0);
  let answer = (_: AnalysisView) => {};
  analyzeClean.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
  const second = clean.analyze();
  await clean.cancelAnalysis();
  answer(analysis(2, item(0), item(1)));
  expect(await second).toBe("cancelled");
  expect(clean.cleanState.status).toBe("done");
  expect(clean.cleanState.analysis?.analysisId).toBe(1);
  expect([...clean.cleanState.selected]).toEqual([1]);
});
