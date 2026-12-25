// The Applications page next to other work: the check, a scan, an app that closes.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi, type Mock } from "vitest";
import { QUIT_FIRST, type AppView } from "../lib/api";
import { ui } from "../lib/app.svelte";
import { appsState } from "../lib/apps.svelte";
import { check, startCheck } from "../lib/check.svelte";
import { runTask, tasks } from "../lib/tasks.svelte";
import Applications from "./Applications.svelte";

const engine = vi.hoisted(() => ({}) as Record<string, Mock<(...args: any[]) => any>>);
vi.mock("../lib/api", async (original) => {
  const { errorMessage, QUIT_FIRST } = await original<typeof import("../lib/api")>();
  const names = ["cancelOperation", "analyzeClean", "listApps", "startScan", "currentScan", "largeFiles", "userFolders", "duplicates", "screenshots", "memoryStatus", "quitApplication"];
  return { errorMessage, QUIT_FIRST, ...Object.fromEntries(names.map((n) => [n, (...args: unknown[]) => engine[n](...args)])) };
});

const slack = { id: "slack", name: "Slack", path: "/Applications/Slack.app", publisher: null, version: null, size: 1, dataSize: 0, data: [], dataReason: null, lastUsed: null, removal: "none", reason: QUIT_FIRST, running: true } as unknown as AppView;
const analysis = { findings: [], total: 0, durationMs: 1, warnings: [] };

let page: ReturnType<typeof mount> | undefined;
function show() {
  page = mount(Applications, { target: document.body });
  flushSync();
}
function press(text: string) {
  const found = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim().startsWith(text));
  if (!found) throw new Error(`no button ${text}`);
  found.click();
  flushSync();
}

beforeEach(() => {
  ui.home = "/home/me";
  const found = { roots: [], files: [] };
  Object.assign(engine, {
    cancelOperation: vi.fn(async () => {}),
    analyzeClean: vi.fn(async () => analysis),
    listApps: vi.fn(async () => []),
    startScan: vi.fn(async (path: string) => ({ scanId: 1, root: { id: 0, size: 1 }, rootPath: path, stats: {}, permissionDenied: 0, changes: null })),
    currentScan: vi.fn(async () => null),
    largeFiles: vi.fn(async () => found),
    userFolders: vi.fn(async () => ({ home: "/home/me", downloads: "/home/me/Downloads", desktop: null })),
    duplicates: vi.fn(async () => ({ groups: [] })),
    screenshots: vi.fn(async () => found),
    memoryStatus: vi.fn(async () => ({ apps: [] })),
    quitApplication: vi.fn(async () => {}),
  });
  Object.assign(appsState, { apps: null, stale: false, error: "", loading: false });
});
afterEach(async () => {
  if (page) await unmount(page);
  page = undefined;
});

it("opening it during the check does not end the check", async () => {
  let analysed = (_: unknown) => {};
  engine.analyzeClean.mockReturnValue(new Promise((resolve) => (analysed = resolve)));
  startCheck();
  show();
  expect(engine.listApps).not.toHaveBeenCalled();
  analysed(analysis);
  await vi.waitFor(() => expect(check.running).toBe(false));
  expect(engine.screenshots).toHaveBeenCalledOnce();
  expect(engine.listApps).toHaveBeenCalledOnce();
});

it("says that the app is closed while the new list waits for a scan", async () => {
  engine.memoryStatus.mockResolvedValueOnce({ apps: [{ name: "Slack", pids: [1], canQuit: true }] });
  engine.listApps.mockResolvedValue([slack]);
  show();
  await vi.waitFor(() => expect(document.body.textContent).toContain("Slack"));
  let scanned = () => {};
  const scan = runTask("scan", () => new Promise<void>((resolve) => (scanned = resolve)));
  press("Uninstall");
  press("Quit Slack and continue");
  await vi.waitFor(() => expect(tasks.waiting).not.toBeNull());
  // "Let it finish".
  tasks.waiting = null;
  flushSync();
  expect(document.body.textContent).toContain("Slack is closed. Check again to go on.");
  scanned();
  await scan;
});
