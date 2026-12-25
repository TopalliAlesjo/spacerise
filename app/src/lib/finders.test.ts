import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DuplicateGroup, DuplicateReport, EmptyFolders, FoundFiles } from "./api";

vi.mock("./api", async (original) => {
  const { errorMessage } = await original<typeof import("./api")>();
  return { errorMessage, largeFiles: vi.fn(), oldFiles: vi.fn(), screenshots: vi.fn(), emptyFolders: vi.fn(), duplicates: vi.fn(), cancelOperation: vi.fn() };
});

const group = (hash: string, paths: string[], size = 10): DuplicateGroup => ({
  size,
  hash,
  wasted: size * (paths.length - 1),
  files: paths.map((path, i) => ({ path, mtime: i })),
});
const report = (...groups: DuplicateGroup[]): DuplicateReport => ({ groups, filesConsidered: 9, filesHashed: 9, wasted: groups.reduce((s, g) => s + g.wasted, 0), durationMs: 1 });
const found = (...paths: string[]): FoundFiles => ({ roots: ["/r"], files: paths.map((path) => ({ path, size: 1, mtime: 0, lastUsed: 0, fileType: "other" })) });

let finders: typeof import("./finders.svelte");
beforeEach(async () => {
  vi.resetModules();
  finders = await import("./finders.svelte");
});

describe("which copies can go", () => {
  it("selects all but the oldest, and no DLL file", () => {
    expect(finders.copiesToRemove([group("1", ["/old", "/new", "/newer"]), group("2", ["/a.bin", "/b.DLL", "/c.bin"])])).toEqual(["/new", "/newer", "/c.bin"]);
  });

  it("notices a group with every copy selected", () => {
    const groups = [group("1", ["/a", "/b"]), group("2", ["/c", "/d"])];
    expect(finders.allCopiesSelected(groups, new Set(["/a", "/c"]))).toBe(false);
    expect(finders.allCopiesSelected(groups, new Set(["/a", "/c", "/d"]))).toBe(true);
    expect(finders.allCopiesSelected(groups, new Set(finders.copiesToRemove(groups)))).toBe(false);
    expect(finders.allCopiesSelected([], new Set())).toBe(false);
  });

  it("counts what can be freed: one copy and every DLL file stay", () => {
    expect(finders.removableCopies(group("1", ["/a", "/b", "/c"]))).toBe(20);
    expect(finders.removableCopies(group("1", ["/a.dll", "/b", "/c"]))).toBe(20);
    expect(finders.removableCopies(group("1", ["/a.dll", "/b.dll"]))).toBe(0);
  });
});

describe("after a clean", () => {
  it("drops what is gone, what was inside it, and its selection", async () => {
    const { large, old, screenshots } = finders.fileFinders;
    await large.run(async () => found("/r/a", "/r/dir/b", "/r/directory/c", "/r/d\\e"));
    await old.run(async () => found("C:\\x\\y\\z.zip", "C:\\x\\yy.zip"));
    await screenshots.run(async () => found("/System/Volumes/Data/r/a"));
    await finders.emptyFinder.run(async (): Promise<EmptyFolders> => ({ root: "/r", folders: [{ path: "/r/dir/empty", folders: 0, modified: 0 }, { path: "/r/empty", folders: 0, modified: 0 }], truncated: false }));
    for (const path of ["/r/a", "/r/directory/c"]) large.selected.add(path);

    finders.dropCleaned(["/r/a", "/r/dir", "/r/d", "C:\\x\\y"]);

    expect(large.state.result?.files.map((f) => f.path)).toEqual(["/r/directory/c", "/r/d\\e"]);
    expect([...large.selected]).toEqual(["/r/directory/c"]);
    expect(old.state.result?.files.map((f) => f.path)).toEqual(["C:\\x\\yy.zip"]);
    expect(screenshots.state.result?.files).toEqual([]);
    expect(finders.emptyFinder.state.result?.folders.map((f) => f.path)).toEqual(["/r/empty"]);
  });

  it("offers a new search when nothing is left of a list that was cut", async () => {
    const { large } = finders.fileFinders;
    const { emptyFinder } = finders;
    const empty = (truncated: boolean) => async (): Promise<EmptyFolders> => ({ root: "/r", folders: [{ path: "/r/a", folders: 0, modified: 0 }], truncated });
    const files = Array.from({ length: 500 }, (_, i) => `/r/${i}`);
    await large.run(async () => found(...files));
    await emptyFinder.run(empty(true));
    finders.dropCleaned(files.slice(1));
    expect(large.state.result?.files).toHaveLength(1);
    finders.dropCleaned(["/r/0", "/r/a"]);
    expect(large.state.result).toBeNull();
    expect(emptyFinder.state.result).toBeNull();

    await emptyFinder.run(empty(false));
    finders.dropCleaned(["/r/a"]);
    expect(emptyFinder.state.result?.folders).toEqual([]);
  });

  it("drops groups left with one copy", async () => {
    const { duplicateFinder } = finders;
    await duplicateFinder.run(async () => report(group("1", ["/a", "/b"]), group("2", ["/c", "/d", "/e"]), group("3", ["/f", "/g"])));
    for (const path of ["/a", "/b", "/d", "/e"]) duplicateFinder.selected.add(path);

    finders.dropCleaned(["/b", "/e"]);

    const { result } = duplicateFinder.state;
    expect(result?.groups.map((g) => [g.hash, g.files.length, g.wasted])).toEqual([["2", 2, 10], ["3", 2, 10]]);
    expect(result?.wasted).toBe(20);
    expect([...duplicateFinder.selected]).toEqual(["/d"]);
  });

  it("ignores a search that was still looking", async () => {
    const { large } = finders.fileFinders;
    let answer = (_: FoundFiles) => {};
    const search = large.run(() => new Promise((resolve) => (answer = resolve)));
    finders.dropCleaned(["/r/a"]);
    answer(found("/r/a"));
    expect(await search).toBe("cancelled");
    expect(large.state).toMatchObject({ result: null, running: false });
  });
});
