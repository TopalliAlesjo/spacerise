import { expect, it } from "vitest";
import type { DiskInfo } from "./api";
import { diskName } from "./disks";
import { i18n, tb } from "./i18n.svelte";

it.each([
  ["/a/b.txt no longer exists", "/a/b.txt non esiste più"],
  ["/a/b is not a folder", "/a/b non è una cartella"],
  ["docker: Docker is installed but not responding (is it running?): x", "docker: Docker è installato ma non risponde (è in esecuzione?): x"],
  ["trash: the Trash cannot be read without Full Disk Access", "il Cestino non si può leggere senza l'Accesso completo al disco"],
  ["launchctl: could not start: Permission denied (os error 13)", "launchctl: impossibile avviarlo: permesso negato"],
  ["Local Disk (C:)", "Disco locale (C:)"],
])("translates %s", (text, italian) => {
  i18n.lang = "it";
  expect(tb(text)).toBe(italian);
});

it("translates the name of a disk only when the user gave it none", () => {
  i18n.lang = "it";
  expect(diskName({ name: "Data", label: "Data" } as DiskInfo)).toBe("Data");
  expect(diskName({ name: "", label: "Local Disk (C:)" } as DiskInfo)).toBe("Disco locale (C:)");
});
