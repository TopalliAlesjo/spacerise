import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppMemory, AppView } from "./api";

const engine = vi.hoisted(() => ({ memoryStatus: vi.fn(), quitApplication: vi.fn() }));
vi.mock("./api", async (original) => ({
  errorMessage: (await original<typeof import("./api")>()).errorMessage,
  ...engine,
}));

import { appsState, canAskToQuit, quitAndWait } from "./apps.svelte";

const app = (name: string, path: string) => ({ id: path, name, path }) as AppView;
const slack = app("Slack for Work", "/Applications/Slack.app");
const open = { name: "Slack", pids: [1, 2], canQuit: true } as AppMemory;
const memory = (...apps: AppMemory[]) => ({ apps });

beforeEach(() => {
  vi.useFakeTimers();
  engine.memoryStatus.mockReset();
  engine.quitApplication.mockReset().mockResolvedValue(undefined);
});
afterEach(() => void vi.useRealTimers());

it("asks the app by the name of its bundle and waits until it is closed", async () => {
  engine.memoryStatus.mockResolvedValueOnce(memory(open)).mockResolvedValueOnce(memory(open)).mockResolvedValue(memory());
  const quit = quitAndWait(slack, () => true);
  await vi.runAllTimersAsync();
  expect(await quit).toBe(true);
  expect(engine.quitApplication).toHaveBeenCalledExactlyOnceWith(open);
  // The default limit leaves out apps that use little memory.
  expect(engine.memoryStatus.mock.calls[0][0]).toBeGreaterThan(10_000);
});

it("gives up on an app that stays open, and asks only once", async () => {
  engine.memoryStatus.mockResolvedValue(memory(open));
  const quit = quitAndWait(slack, () => true);
  await vi.runAllTimersAsync();
  expect(await quit).toBe(false);
  expect(engine.quitApplication).toHaveBeenCalledOnce();
});

it("asks nothing when the user is gone before the app was found", async () => {
  engine.memoryStatus.mockResolvedValue(memory(open));
  expect(await quitAndWait(slack, () => false)).toBe(false);
  expect(engine.quitApplication).not.toHaveBeenCalled();
});

it("stops waiting when the user leaves", async () => {
  engine.memoryStatus.mockResolvedValue(memory(open));
  let wanted = true;
  const quit = quitAndWait(slack, () => wanted);
  await vi.advanceTimersByTimeAsync(1500);
  wanted = false;
  const looks = engine.memoryStatus.mock.calls.length;
  await vi.runAllTimersAsync();
  expect(await quit).toBe(false);
  expect(engine.memoryStatus).toHaveBeenCalledTimes(looks);
});

it("takes a refusal as staying open, and leaves protected apps alone", async () => {
  engine.memoryStatus.mockResolvedValue(memory(open));
  engine.quitApplication.mockRejectedValueOnce("User canceled");
  expect(await quitAndWait(slack, () => true)).toBe(false);
  engine.memoryStatus.mockResolvedValue(memory({ ...open, canQuit: false }));
  expect(await quitAndWait(slack, () => true)).toBe(false);
  expect(engine.quitApplication).toHaveBeenCalledOnce();
});

it("does not offer to quit when two copies share the name", () => {
  appsState.apps = [slack];
  expect(canAskToQuit(slack)).toBe(true);
  appsState.apps = [slack, app("Slack", "/Users/me/Applications/Slack.app")];
  expect(canAskToQuit(slack)).toBe(false);
});
