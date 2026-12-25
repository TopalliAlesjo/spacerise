// Pages with results of a search: what they draw, and when their review button works.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AnalysisView, DuplicateReport } from "../lib/api";
import { preview } from "../lib/app.svelte";
import { cleanState } from "../lib/clean.svelte";
import { duplicateFinder, emptyFinder, fileFinders, filesOptions } from "../lib/finders.svelte";
import Duplicates from "./Duplicates.svelte";
import Files from "./Files.svelte";
import SmartClean from "./SmartClean.svelte";

vi.mock("../lib/api", async (original) => {
  const { CATEGORY_LABELS, FILE_TYPES, errorMessage } = await original<typeof import("../lib/api")>();
  return { CATEGORY_LABELS, FILE_TYPES, errorMessage };
});

let page: ReturnType<typeof mount> | undefined;
function show(component: Component, props = {}) {
  page = mount(component, { target: document.body, props });
  flushSync();
}
function button(text: string): HTMLButtonElement {
  const found = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim().startsWith(text));
  if (!found) throw new Error(`no button ${text}`);
  return found;
}

const copies = (count: number): DuplicateReport => ({
  groups: Array.from({ length: count }, (_, i) => ({ size: 1000, hash: `${i}`, wasted: 1000, files: [{ path: `/${i}/old`, mtime: 1 }, { path: `/${i}/new`, mtime: 2 }] })),
  filesConsidered: 1,
  filesHashed: 1,
  wasted: count * 1000,
  durationMs: 1,
});

beforeEach(() => {
  preview.loading = false;
});
afterEach(async () => {
  if (page) await unmount(page);
  page = undefined;
});

it("draws 200 groups of duplicates at a time, and counts them all", async () => {
  await duplicateFinder.run(async () => copies(450));
  show(Duplicates);
  const drawn = () => document.querySelectorAll(".group").length;
  expect(drawn()).toBe(200);
  expect(document.body.textContent).toContain("250 more groups are not shown.");
  expect(document.body.textContent).toContain("450 kB could be freed");
  button("Select all but the oldest").click();
  expect(duplicateFinder.selected.size).toBe(450);
  button("Show more").click();
  flushSync();
  expect(drawn()).toBe(400);
  button("Show more").click();
  flushSync();
  expect(drawn()).toBe(450);
  expect(document.body.textContent).not.toContain("not shown");
});

describe("the review button waits for a review being prepared", () => {
  function check(text: string) {
    expect(button(text).disabled).toBe(false);
    preview.loading = true;
    flushSync();
    expect(button(text).disabled).toBe(true);
  }

  it("in Duplicates", async () => {
    await duplicateFinder.run(async () => copies(1));
    duplicateFinder.selected.add("/0/new");
    show(Duplicates);
    check("Review & remove");
  });

  it("in Large files", async () => {
    await fileFinders.large.run(async () => ({ roots: ["/"], files: [{ path: "/a", size: 1, mtime: 0, lastUsed: 0, fileType: "other" }] }));
    fileFinders.large.selected.add("/a");
    show(Files);
    check("Review & remove");
  });

  it("in Empty folders", async () => {
    await emptyFinder.run(async () => ({ root: "/", folders: [{ path: "/a", folders: 0, modified: 0 }], truncated: false }));
    emptyFinder.selected.add("/a");
    filesOptions.tab = "empty";
    show(Files);
    check("Review & remove");
  });

  it("in Smart Clean", () => {
    const item = { id: 0, label: "/a", action: { type: "delete", path: "/a" }, size: 1, risk: "safe" };
    const rule = { id: "t", name: "T", description: "", category: "system-cache", risk: "safe" };
    cleanState.analysis = { analysisId: 1, findings: [{ rule, items: [item], size: 1, error: null, toVerify: [] }], total: 1, durationMs: 1, warnings: [] } as unknown as AnalysisView;
    cleanState.status = "done";
    cleanState.selected.add(0);
    show(SmartClean, { onReview: () => {} });
    check("Review & clean");
  });
});
