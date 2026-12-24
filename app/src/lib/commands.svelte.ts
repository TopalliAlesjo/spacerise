// Everything the quick actions palette can do: open a page or start something harmless.
// Nothing here removes files: the closest it gets is opening the page where that is reviewed.
import { open } from "@tauri-apps/plugin-dialog";
import { exportFolder, notice, openChanges, openStartupPage, openTrash, PAGES, scanState, setTheme, startScan, ui, type View } from "./app.svelte";
import * as api from "./api";
import { startCheck } from "./check.svelte";
import { cleanState, runAnalysis } from "./clean.svelte";
import { filesOptions, type FilesTab } from "./finders.svelte";
import { setLanguage, t } from "./i18n.svelte";
import { IT } from "./i18n/it";

/** The DLL file picked from the palette; App shows its details. */
export const lookup = $state({ path: "" });

export interface Command {
  id: string;
  label: string;
  icon: string;
  /** Extra words to find it by, in English and Italian. Never shown. */
  words: string;
  page?: View;
  run: () => void;
}

const PAGE_WORDS: Record<View, string> = {
  overview: "home start disks inizio dischi disco spazio libero",
  scan: "treemap disk usage folders mappa spazio occupato cartelle cosa occupa",
  clean: "cache junk logs free up space clear delete pulire pulizia spazzatura liberare libera spazio cancellare cancella eliminare elimina svuotare svuota",
  apps: "uninstall programs software remove delete disinstallare disinstalla programmi applicazioni rimuovere rimuovi eliminare elimina cancellare cancella",
  large: "big delete videos movies photos pictures empty folders grandi pesanti video film foto immagini vuote cancellare cancella",
  duplicates: "copies delete same identical photos pictures copie doppi doppioni uguali identici foto immagini",
  memory: "ram apps processes startup slow quit processi avvio lento chiudere chiudi",
  history: "undo restore log past cleans annullare annulla ripristinare ripristina recuperare recupera registro pulizie",
  settings: "language theme protected folders preferences lingua tema protette preferenze",
};

/** Opens Smart Clean and analyzes, unless results are already there (or on their way). */
export function freeUpSpace() {
  ui.view = "clean";
  // Asks first when it would stop something else.
  if (cleanState.status === "idle" || cleanState.status === "error") runAnalysis();
}

export async function chooseAndScan() {
  const picked = await open({ directory: true, multiple: false, title: t("Choose a folder to scan") });
  if (typeof picked === "string") startScan(picked);
}

/** Lets the user pick a DLL file, then shows what it is and who uses it. */
async function lookUpLibrary() {
  const picked = await open({
    multiple: false,
    title: t("Choose a DLL file"),
    filters: [{ name: "DLL", extensions: ["dll", "ocx", "sys", "drv", "cpl", "DLL", "OCX", "SYS", "DRV", "CPL"] }],
  });
  if (typeof picked === "string") lookup.path = picked;
}

async function exportCurrent() {
  ui.view = "scan";
  try {
    const listing = await api.listChildren(scanState.currentId, 1);
    await exportFolder(listing.node.id, listing.node.name);
  } catch (e) {
    notice.error = api.errorMessage(e);
  }
}

function openFiles(tab: FilesTab) {
  filesOptions.tab = tab;
  ui.view = "large";
}

export function commands(): Command[] {
  const pages: Command[] = PAGES.map((p) => ({ id: p.view, label: p.label, icon: p.icon, words: PAGE_WORDS[p.view], page: p.view, run: () => (ui.view = p.view) }));
  const scanning = scanState.status === "scanning";
  const actions: (Command | false)[] = [
    {
      id: "check",
      label: "Check everything",
      icon: "sparkles",
      words: "full check scan computer analyze all controllo completo controllare controlla analizzare analizza computer pulizia",
      run: () => {
        ui.view = "overview";
        startCheck();
      },
    },
    { id: "free", label: "Find what can be cleaned", icon: "sparkles", words: "free up space analyze cache junk clear delete liberare libera spazio analizzare analizza pulizia pulire pulisci cancellare cancella eliminare elimina svuotare svuota", run: freeUpSpace },
    !scanning && { id: "scan-folder", label: "Scan a folder…", icon: "folder", words: "choose space map analyze scegliere scegli mappa analizzare analizza spazio", run: chooseAndScan },
    !scanning && ui.home !== null && { id: "scan-home", label: "Scan your home folder", icon: "scan", words: "space map user mappa utente personale spazio analizzare", run: () => ui.home && startScan(ui.home) },
    { id: "uninstall", label: "Uninstall an app", icon: "apps", words: "remove program software delete application programmi programma disinstallare rimuovere rimuovi eliminare elimina cancellare cancella applicazione", run: () => (ui.view = "apps") },
    { id: "large-files", label: "Find large files", icon: "file", words: "big size delete videos movies photos pictures grossi grandi pesanti dimensione video film foto immagini cancellare cancella", run: () => openFiles("large") },
    { id: "old-files", label: "Find old files", icon: "history", words: "unused delete downloads not used inutilizzati scaricati usati cancellare cancella", run: () => openFiles("old") },
    { id: "screenshots", label: "Find old screenshots", icon: "image", words: "screen shots pictures desktop schermate schermata immagini scrivania cancellare cancella", run: () => openFiles("screenshots") },
    { id: "empty-folders", label: "Find empty folders", icon: "folder", words: "directories directory cancellare cancella vuote", run: () => openFiles("empty") },
    { id: "duplicates-find", label: "Find duplicate files", icon: "copy", words: "copies same identical photos pictures delete copie doppi doppioni uguali foto immagini cancellare cancella", run: () => (ui.view = "duplicates") },
    { id: "dll", label: "Who uses a DLL file?", icon: "question", words: "dlls library driver ocx sys verify which program libreria verificare verifica quale programma serve", run: lookUpLibrary },
    {
      id: "startup",
      label: "Programs that start by themselves",
      icon: "memory",
      words: "startup background login autostart boot slow avvio automatico accesso accensione lento background",
      run: openStartupPage,
    },
    { id: "changes", label: "What changed on this computer", icon: "trend", words: "installed updated removed apps grew new recent novita installate aggiornate rimosse cresciute recenti cambiato", run: openChanges },
    { id: "undo", label: "Undo a clean", icon: "undo", words: "restore put back history recover ripristinare ripristina recuperare recupera annullare cronologia", run: () => (ui.view = "history") },
    scanState.status === "done" && { id: "export", label: "Export the space map as CSV…", icon: "export", words: "excel spreadsheet save table foglio salva tabella", run: exportCurrent },
    { id: "trash", label: "Open Trash", icon: "trash", words: "bin recycle empty cestino svuotare svuota", run: openTrash },
    { id: "theme-light", label: "Light theme", icon: "sun", words: "appearance white aspetto bianco", run: () => setTheme("light") },
    { id: "theme-dark", label: "Dark theme", icon: "moon", words: "appearance black night aspetto nero notte", run: () => setTheme("dark") },
    { id: "theme-system", label: "System theme", icon: "monitor", words: "appearance automatic aspetto automatico", run: () => setTheme("system") },
    { id: "lang-en", label: "Interface in English", icon: "settings", words: "language lingua inglese", run: () => setLanguage("en") },
    { id: "lang-it", label: "Interface in Italian", icon: "settings", words: "language lingua italiano", run: () => setLanguage("it") },
  ];
  return [...pages, ...actions.filter((a): a is Command => a !== false)];
}

const plain = (text: string) =>
  text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase();

const FILLERS = new Set("the a an my of to il lo la i gli le l un una uno di del della dei le mie miei da".split(" "));

/** Commands matching every word typed, in either language; those whose name matches first. */
export function searchCommands(all: Command[], query: string): Command[] {
  const typed = plain(query).split(/[\s?!.,]+/).filter(Boolean);
  // "Empty the trash" and "svuota il cestino" are found by the words that matter.
  const telling = typed.filter((w) => !FILLERS.has(w));
  const words = telling.length > 0 ? telling : typed;
  if (words.length === 0) return all;
  return all
    .map((command) => {
      const names = [plain(command.label), plain(IT[command.label] ?? "")];
      const haystack = names.map((n) => " " + n).join(" ") + " " + command.words;
      if (!words.every((w) => haystack.includes(w))) return { command, rank: -1 };
      const phrase = words.join(" ");
      const rank = names.some((n) => n.startsWith(phrase)) ? 3 : names.some((n) => words.every((w) => (" " + n).includes(" " + w))) ? 2 : words.every((w) => haystack.includes(" " + w)) ? 1 : 0;
      return { command, rank };
    })
    .filter((r) => r.rank >= 0)
    .sort((a, b) => b.rank - a.rank)
    .map((r) => r.command);
}
