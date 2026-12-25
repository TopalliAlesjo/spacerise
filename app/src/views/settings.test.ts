import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import Settings from "./Settings.svelte";

const saved = { protected: [], forceWithoutAsking: false, keepScanHistory: true, settingsFile: null, logFile: null };
const engine = vi.hoisted(() => ({ getSettings: vi.fn(), setKeepScanHistory: vi.fn() }));
vi.mock("../lib/api", async (original) => {
  const { errorMessage } = await original<typeof import("../lib/api")>();
  return { errorMessage, ...engine };
});

let page: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  if (page) await unmount(page);
});

it("shows the history as off when only deleting the old one failed", async () => {
  engine.getSettings.mockResolvedValueOnce(saved).mockResolvedValue({ ...saved, keepScanHistory: false });
  engine.setKeepScanHistory.mockRejectedValue("I/O error at /x: denied");
  page = mount(Settings, { target: document.body });
  const box = () => [...document.querySelectorAll<HTMLInputElement>("input[type=checkbox]")].find((b) => b.closest("label")?.textContent?.includes("scan"));
  await vi.waitFor(() => expect(box()?.checked).toBe(true));
  box()!.click();
  await vi.waitFor(() => expect(document.body.textContent).toContain("I/O error at /x"));
  await vi.waitFor(() => expect(engine.getSettings).toHaveBeenCalledTimes(2));
  flushSync();
  expect(box()?.checked).toBe(false);
});
