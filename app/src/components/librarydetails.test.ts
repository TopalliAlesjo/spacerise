import { mount, unmount } from "svelte";
import { expect, it, vi } from "vitest";
import LibraryDetails from "./LibraryDetails.svelte";

const inspectLibrary = vi.hoisted(() => vi.fn());
vi.mock("../lib/api", async (original) => {
  const { errorMessage } = await original<typeof import("../lib/api")>();
  return { errorMessage, inspectLibrary };
});

const info = { path: "/a.dll", size: 1, modified: null, description: null, company: null, product: null, version: null, originalName: null, architecture: "x64", signed: "none", ownerApp: null, hint: "unknown" };

it.each([
  [false, false],
  [true, true],
])("with usedByChecked %s it says that no program names it: %s", async (usedByChecked, says) => {
  inspectLibrary.mockResolvedValue({ ...info, usedBy: [], usedByChecked });
  const page = mount(LibraryDetails, { target: document.body, props: { paths: ["/a.dll"] } });
  await vi.waitFor(() => expect(document.body.textContent).toContain("Signature"));
  expect(document.body.textContent?.includes("No program next to it names it")).toBe(says);
  await unmount(page);
});
