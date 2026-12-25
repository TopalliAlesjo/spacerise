import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import type { PlanView } from "../lib/api";
import { i18n } from "../lib/i18n.svelte";
import { purges } from "../lib/app.svelte";
import CleanPreview from "./CleanPreview.svelte";

const engine = vi.hoisted(() => ({
  getSettings: vi.fn(async () => ({ forceWithoutAsking: true })),
  forcePlan: vi.fn(),
  planFiles: vi.fn(async () => ({ files: ["/a/x"], truncated: false })),
  executeClean: vi.fn((..._: any[]) => new Promise(() => {})),
  cancelOperation: vi.fn(async () => {}),
}));
vi.mock("../lib/api", async (original) => {
  const { errorMessage } = await original<typeof import("../lib/api")>();
  return { errorMessage, ...engine };
});

let page: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  if (page) await unmount(page);
  page = undefined;
  i18n.lang = "en";
  vi.clearAllMocks();
});

const plan = { planId: 1, entries: [], refused: [{ label: "/w", path: "/w", size: 1, reason: { kind: "git", detail: "" }, message: "git", overridable: true, verify: null }], totalBytes: 0, trashBytes: 0, permanentBytes: 0, trashOnly: false } as unknown as PlanView;

const find = (text: string) => [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === text);
function press(text: string) {
  const button = find(text);
  if (!button) throw new Error(`no button ${text}`);
  button.click();
  flushSync();
}

/** Presses "Clean anyway"; the engine answers when the test says so. */
async function force() {
  let answer = (_: PlanView) => {};
  engine.forcePlan.mockReturnValue(new Promise((resolve) => (answer = resolve)));
  page = mount(CleanPreview, { target: document.body, props: { plan, onClose: () => {}, onDone: () => {} } });
  flushSync();
  await vi.waitFor(() => expect(engine.getSettings).toHaveBeenCalled());
  await new Promise((resolve) => setTimeout(resolve));
  press("Clean anyway");
  expect(engine.forcePlan).toHaveBeenCalledExactlyOnceWith(1);
  return () => answer({ ...plan, planId: 2 });
}

it("cleans once the forced items are checked", async () => {
  (await force())();
  await vi.waitFor(() => expect(engine.executeClean).toHaveBeenCalledOnce());
});

it("cleans nothing when stopped before that", async () => {
  const answer = await force();
  press("Stop");
  answer();
  await vi.waitFor(() => expect(find("Stop")).toBeUndefined());
  expect(engine.executeClean).not.toHaveBeenCalled();
  expect(find("Cancel")?.disabled).toBe(false);
});

const trash = { index: 0, id: 0, label: "Empty the trash (3 items)", action: { type: "emptyTrash" }, size: 5, risk: "safe", permanent: true, forced: false };
const mixed = { ...plan, entries: [trash], totalBytes: 5, permanentBytes: 5 } as unknown as PlanView;
const show = (shown = mixed) => {
  page = mount(CleanPreview, { target: document.body, props: { plan: shown, onClose: () => {}, onDone: () => {} } });
  flushSync();
};
function type(word: string) {
  const input = document.querySelector<HTMLInputElement>(".confirm input")!;
  input.value = word;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}
const question = () => document.querySelector(".confirm-dialog")?.textContent ?? "";

it("does not promise that permanent actions can be restored", () => {
  show();
  press("1 item will be skipped for safety");
  press("Clean anyway");
  expect(question()).toContain("of permanent actions would be skipped");
  expect(question()).not.toContain("Everything in this review");
  type("DELETE");
  expect(question()).toContain("they cannot be undone");
  expect(question()).not.toContain("Move to Trash anyway");
});

it("names what is being cleaned in the language of the interface", () => {
  i18n.lang = "it";
  engine.executeClean.mockImplementation((_plan, _mode, _confirm, onProgress) => {
    onProgress({ done: 0, total: 1, current: trash.label });
    return new Promise(() => {});
  });
  show();
  type("ELIMINA");
  press("Sposta nel Cestino");
  expect(document.querySelector(".progress")?.textContent).toContain("Svuota il Cestino (3 elementi)");
});

it("asks for the word also when emptying the trash frees nothing", () => {
  show({ ...mixed, entries: [{ ...trash, size: 0 }], totalBytes: 0, permanentBytes: 0 } as unknown as PlanView);
  expect(document.querySelector(".confirm input")).not.toBeNull();
  press("1 item will be skipped for safety");
  press("Clean anyway");
  expect(question()).not.toContain("Everything in this review");
});

it("closes the list of files when a forced plan numbers the entries again", async () => {
  const entry = (index: number, path: string) => ({ index, id: index, label: path, action: { type: "delete", path }, size: 1, risk: "safe", permanent: false, forced: false });
  let answer = (_: PlanView) => {};
  engine.forcePlan.mockReturnValue(new Promise((resolve) => (answer = resolve)));
  show({ ...plan, entries: [entry(0, "/a")] } as unknown as PlanView);
  await new Promise((resolve) => setTimeout(resolve));
  press("Show files");
  await vi.waitFor(() => expect(document.body.textContent).toContain("/a/x"));
  press("1 item will be skipped for safety");
  press("Clean anyway");
  press("Stop");
  answer({ ...plan, planId: 2, refused: [], entries: [entry(0, "/b"), entry(1, "/a")] } as unknown as PlanView);
  await vi.waitFor(() => expect(document.body.textContent).toContain("/b"));
  expect(document.body.textContent).not.toContain("/a/x");
});

it("counts freed space once after “Free now”", async () => {
  const result = (path: string, status: string, size: number) => ({ label: path, path, size, ruleId: "", outcome: { status }, partlyFreed: 0, restored: false });
  engine.executeClean.mockResolvedValue({ id: "c", mode: "trash", startedAt: 0, durationMs: 1, cleaned: 2, failed: 0, freedBytes: 5000, trashedBytes: 10000, results: [result("/a", "trashed", 10000), result("/b", "deleted", 5000)] });
  show({ ...plan, entries: mixed.entries } as unknown as PlanView);
  type("DELETE");
  press("Move to Trash");
  await vi.waitFor(() => expect(document.body.textContent).toContain("Another"));
  purges.c = { running: false, report: { deleted: 1, bytes: 10000, problems: [] } as never, error: "" };
  flushSync();
  expect(document.body.textContent).toContain("15.0 kB freed");
  expect(document.body.textContent).not.toContain("Another");
});
