import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it, vi } from "vitest";
import { ui } from "../lib/app.svelte";
import { i18n } from "../lib/i18n.svelte";
import History from "./History.svelte";

const result = (label: string, path: string | null) => ({ label, path, size: 1, ruleId: "", outcome: { status: "deleted" }, partlyFreed: 0, restored: false });
vi.mock("../lib/api", async (original) => {
  const { errorMessage } = await original<typeof import("../lib/api")>();
  return { errorMessage, cleanHistory: vi.fn(async () => [record]) };
});
const record = { id: "a", mode: "permanent", startedAt: 0, source: "app", version: 1, cleaned: 2, failed: 0, restorable: 0, results: [result("Empty the trash (2 items)", null), result("/home/me/Empty the trash (2 items)", "/home/me/Empty the trash (2 items)")] };

let page: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  if (page) await unmount(page);
});

it("names what was cleaned in the language of the interface, and leaves paths alone", async () => {
  i18n.lang = "it";
  ui.home = "/home/me";
  page = mount(History, { target: document.body });
  await vi.waitFor(() => expect(document.querySelector(".summary")).not.toBeNull());
  document.querySelector<HTMLButtonElement>(".summary")?.click();
  flushSync();
  const names = [...document.querySelectorAll(".items .path")].map((e) => e.textContent);
  expect(names).toEqual(["Svuota il Cestino (2 elementi)", "~/Empty the trash (2 items)"]);
});
