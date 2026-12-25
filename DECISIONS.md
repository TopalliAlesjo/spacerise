# Design decisions

A log of choices that were ambiguous, with the reason behind each one.
When in doubt, Spacerise picks the **safest** and **simplest** option.

## D1 — Workspace layout

`core/` (library, no UI), `cli/` (binary `spacerise`), `app/` (Svelte frontend) with
`app/src-tauri/` (Tauri crate). `default-members` are `core` and `cli`, so a plain
`cargo build` does not need the frontend or WebKitGTK; CI uses `--workspace`.

## D2 — Directory walker: `ignore` instead of `jwalk`

The brief suggested `jwalk` or `ignore`. As of August 2026 `jwalk` is deprecated by its
author in favour of `dua-core`, which shipped seven major versions in four months.
Starting a new project on a deprecated crate, or on one whose API is still moving that fast,
is the riskier choice.

`ignore` (the walker behind ripgrep) is mature and widely used, and provides
`WalkParallel` with: no symlink following by default, `same_file_system`, pruning through
`filter_entry`, and early stop through `WalkState::Quit` (used for cancellation).
All of its filters (gitignore, hidden files) are switched off for disk scanning.
Its `gitignore` matcher is reused by the safety guard to decide whether a file inside a
git repository is ignored, so it costs no extra dependency.

The walker sits behind an internal interface in `core::scan`, so `dua-core` can be
benchmarked and adopted later without touching callers.

## D3 — Package manager: npm

`pnpm` is not installed on the development machine and npm ships with Node.
The Tauri CLI is a dev dependency (`@tauri-apps/cli`), so nothing is installed globally.

## D4 — Plain Svelte 5 + Vite, no SvelteKit

The app is a single window with client-side views. SvelteKit adds routing and an adapter
that a desktop app does not need.

## D5 — TypeScript 6

TypeScript 7 is the latest release, but `svelte-check` 4.8 supports TypeScript 5, 6 or
7.1+, so TypeScript is pinned to `~6.0`.

## D6 — Bundle identifier `dev.spacerise.desktop`

Tauri uses the identifier for the app data folder, so it should not change later.
It does not end in `.app`, which clashes with the macOS bundle extension.

## D7 — Lints

`unsafe_code` is denied workspace-wide. `clippy::unwrap_used` and `clippy::expect_used`
warn (and CI turns warnings into errors) outside tests.

## D8 — Minimum OS versions

macOS 11+, Windows 10+, Linux distributions with WebKitGTK 4.1 (for example Ubuntu 22.04+):
these are the Tauri v2 requirements.

## D9 — Repository

The project lives in the public repository `TopalliAlesjo/spacerise`. How to publish the
package-manager manifests is in `packaging/README.md`.

## D10 — What sizes mean

"Size" is the space allocated on disk (`st_blocks × 512` on macOS and Linux), so sparse
files, cloud placeholders and APFS clones are not over-counted. "Logical size" counts file
contents only; a directory entry adds no logical size. Windows shows the logical size,
because stable Rust has no cheap way to read the allocation size there.
Sizes are shown in decimal units (1 GB = 10⁹ bytes), like Finder.

## D11 — Hard links

Files with more than one hard link are de-duplicated by `(device, inode)`: the link whose
path sorts first keeps the size, the others count as zero and are flagged. On Windows,
stable Rust exposes no file id without opening each file, so hard links are counted per
link. Most Windows hard links live in `C:\Windows`, which Spacerise never cleans.

## D12 — Cloud files are never downloaded

The scanner only reads metadata. Cloud placeholders are detected with `SF_DATALESS` on
macOS and the `RECALL_ON_DATA_ACCESS` / `RECALL_ON_OPEN` / `OFFLINE` attributes on Windows,
and count as zero bytes on disk. On macOS a cloud-only *directory* is not even listed,
because listing it can make the File Provider fetch its contents; this costs one extra
`lstat` per directory on macOS. Linux has no standard placeholder flag.

## D13 — Other file systems and the macOS data volume

Scans stay on the root's file system; mount points below it are shown but not entered.
On macOS the startup disk "/" is a read-only system volume and user data lives on
`/System/Volumes/Data` (joined through firmlinks), so the disk list scans that volume
when the user picks the startup disk.

## D14 — Scan memory

A 1,000,000-file scan peaks around 200 MB (480 MB in the first version); the finished tree
holds about 80 MB.
See [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

## D15 — Treemap only, drawn on canvas

The space map is a squarified treemap (`d3-hierarchy` for layout only) drawn on a
`<canvas>`, two levels deep, with the largest 120 entries per level and the rest merged
into one block. One view done well beats two; a sunburst can come later. The list beside
the map is the keyboard- and screen-reader-accessible view of the same data, and the map
itself is a listbox (hidden options with `aria-activedescendant`) navigable with the arrows.

## D16 — Mock backend for UI work

`npm run dev:mock` runs the frontend in a normal browser against fake data
(`app/src/dev/mock.ts`, via `@tauri-apps/api/mocks`). It lets contributors work on the UI
without touching real files or triggering OS permission prompts. It is only loaded in
`--mode mock` and is not part of release builds.

## D17 — Cancelling a scan blocked by the OS

On macOS, reading a protected folder for the first time can block until the user answers a
permission prompt. Cancel returns the UI immediately and the late result is discarded; the
backend thread finishes on its own once the OS call returns.

## D18 — Rules are data; providers are code

Rule files (`core/rules/*.toml`) can only describe *where* to look (`paths` with a leading
variable and at most one wildcard folder, see D61, or a `dir_name` with marker files) and *how risky* it is. Unknown fields are
rejected, so a rule cannot smuggle in a command. The three things that need an external
tool (Docker, emptying the trash, deleting unavailable iOS simulators) are built-in
providers that a rule can only name. Rule files live in `core/rules/` so the core crate
stays self-contained; users can add files in `<config dir>/rules/`, and a user rule can
never replace a bundled rule id.

## D19 — Overlapping rules

When two rules find the same folder (for example `{cache}/*` and `{cache}/pip`) or one
folder inside another, the more specific rule keeps it: providers, then exact paths, then
project folders, then wildcard paths. Nothing is counted twice.

## D20 — Searching for developer artifacts

One parallel walk over the home folder finds every `dir_name` rule at once. It skips app
data, caches, the trash, hidden tool folders directly in the home folder (`.rustup`,
`.npm`, ...), `.git`, the inside of `node_modules`, and cloud-only folders. A matched folder
is not entered. Items modified more recently than the rule's `min_age_days` are not offered.

## D21 — What is selected by default

Only items marked Safe that go to the trash are pre-selected. Review and Caution items, and
anything permanent (Docker, emptying the trash, simulators), must be ticked by hand.
Only files owned by the current user are ever offered (Unix), which keeps shared folders
like `/tmp` safe.

## D22 — Trash by default, and how

Files and folders go to the system trash through the `trash` crate. On macOS it uses
`NSFileManager` instead of asking Finder via AppleScript: no "Spacerise wants to control
Finder" prompt. Finder's "Put Back" may not work for such items, but Spacerise notes where each
one landed and can put it back itself (D55). Permanent deletion needs both the `Permanent` mode and an explicit confirmation
(typing `delete` in the CLI, `DELETE` in the app). Actions that can never go to the trash
(Docker prune, emptying the trash, deleting simulators) are always marked permanent and
need the same confirmation. On macOS, emptying the trash removes the contents of `~/.Trash`
(Full Disk Access needed); trashes on other volumes are not touched.

On Linux a link is refused when its disk has no usable trash of its own: the `trash` crate would
copy what it leads to, and with a folder it never ends.

## D23 — The safety guard and the `Approved` type

Every deletion goes through `SafetyGuard::approve`, which returns an `Approved` value that
nothing else can construct; the cleaner only accepts `Approved` paths, and re-runs the guard
immediately before touching each one. Paths are checked both as given and with their parent
folders' symlinks resolved, so a symlinked folder cannot smuggle in a system path. A symlink
item is removed as a link; its target is never touched. Items proposed by a rule may clean
inside app-data folders (`~/Library`, `AppData`, `~/.config`) that the rule targets; paths the
user picks by hand may not. An app being uninstalled, and its own data, have an origin of their
own (D58).

## D24 — Git repositories

Inside a git work tree only paths ignored by `.gitignore` (and `.git/info/exclude`) can be
cleaned. Untracked files that are not ignored are protected too: they are likely work in
progress. The global git excludes file is not read, so fewer things count as ignored, which
is the safer error. `.git` folders, repository roots, and (for folders picked by hand) any
folder that contains a repository are refused. Spacerise does not run `git`.

## D25 — "Databases of apps in use"

Detecting open files portably needs elevated privileges on some systems. Instead, app data
folders (where app databases live) are off-limits except for the specific cache folders that
rules target, and the UI tells users to quit apps before cleaning their caches. Files a
running app holds open on Windows simply fail to move and are reported.

## D26 — The preview lists items, and files on request

The preview lists every item (folder or file) with its exact path and size; any folder can
be expanded to list its files (first 500 in the app, all of them with `--list-files` in the
CLI). Listing every file of 50 `node_modules` folders up front would make the preview
unusable without making it safer.

## D27 — Changes between preview and clean

Each item's kind, length and modification time are recorded when it is analysed and checked
again just before cleaning. Contents are compared too (see D50). Anything that changed in between is skipped and reported.
Cloud-only placeholders are refused: deleting one deletes the file in the cloud.

## D28 — Duplicates

Size first, then a BLAKE3 hash of the first and last 16 kB, then a full BLAKE3 hash, so
most files are never opened. Files are read in chunks instead of memory-mapped: a file
truncated while being read then fails cleanly instead of crashing. Hard links to the same
file and cloud-only files are never reported. Files under 1 MB are skipped by default. The
oldest copy is suggested to keep, and the app never lets every copy of a group be selected; D71 is
how the engine makes sure that one stays.

The trash is left out, also that of other disks and of iCloud Drive, unless it is what the user chose
to search.

## D29 — Old files

"Last used" is the later of the access and modification times. Access times are often
updated lazily (`relatime`) or not at all (`noatime`, some macOS volumes), which can only
make a file look older than it is, never newer; so old files are never pre-selected.

## D30 — First-run onboarding

On first launch the app explains the three promises (offline, trash first with preview,
protected folders) and, on macOS, the optional Full Disk Access step with a live status that
re-checks when the window regains focus (that is, when the user comes back from System
Settings). Spacerise never asks for administrator rights on any OS.

## D31 — Releases are drafts; manifests are attached, not pushed

A `v*` tag builds every package and attaches it, with rendered Homebrew/winget/Scoop
manifests and checksums, to a **draft** release. A final job publishes it only when CI passed on
that commit, every build succeeded and the macOS signatures are complete. A person then copies the manifests to the tap, bucket and winget-pkgs. The workflow needs no tokens for
other repositories, which keeps the release pipeline simple and safe.

Only one run per tag works at a time, and it stops when the tag is deleted or moved to another
commit, so a release holds only what was built from its tag. A draft left by an earlier run is
replaced; a published release never is.

## D32 — Code signing is optional

Signing needs a paid Apple Developer account and a Windows certificate. The workflow signs
and notarizes on macOS when the `APPLE_*` secrets exist. Otherwise the app gets an ad-hoc
signature (`signingIdentity: "-"`): with only the one the linker puts on the executable, macOS calls a
downloaded app damaged, as happened up to 0.6.0. `scripts/check-macos-app.sh` checks this in CI and
before a release is published. The README explains the first launch. Signing turns on the hardened runtime,
so the app declares that it sends Apple Events, which it uses to ask an app to quit. Because `homebrew/cask`
does not take apps that are not notarized, the cask lives in a project tap. Scoop ships the CLI only (Scoop favours portable
command-line tools); the app is available on Windows through winget.

## D33 — Stable download names

The packaging job also uploads copies under version-free names
(`Spacerise_linux_amd64.AppImage`, ...), so the README's one-line installs can use
`releases/latest/download/<name>`.

## D34 — Letter case and the macOS data volume (review fixes)

macOS and Windows file systems ignore letter case by default, so the guard compares paths
case-insensitively there (`~/.SSH` is `~/.ssh`) and checks the item's fully resolved path,
which carries the real letter case. On macOS a whole-disk scan names user files
`/System/Volumes/Data/Users/...`; the guard checks them under their usual name `/Users/...`
when both names point to the same file, so the protected list applies normally and is never
bypassed through the alias.

## D35 — The space map follows cleans

After a clean, cleaned paths are taken out of the scan tree and their size is subtracted
from every folder above them, so the space map stays truthful without a new scan.

## D36 — Linux app data

`~/.mozilla`, `~/.thunderbird`, `~/snap` and `~/.var/app` (Flatpak) hold browser and app
profiles, so they count as app data: only rules may clean inside them.

## D37 — Dates in the interface language

Dates are formatted in the language of the interface ("Sep 11, 2025" in English), in the user's
time zone, instead of mixing the system language into the text.

## D38 — Memory: show and quit, never "purge"

"RAM cleaners" either need administrator rights (`purge` on macOS, dropping caches on Linux)
or only make the next minutes slower: systems use free RAM as a cache on purpose. What
really frees memory is quitting apps, so the Memory view shows RAM and swap use and the apps
using the most, grouped by app (macOS helpers count under their `.app`). Quitting is always
graceful, like choosing Quit in the app's menu, so unsaved work is never lost: an Apple Event
on macOS (`osascript`, the app name passed as an argument, never pasted into the script) and
`taskkill` without `/F` on Windows. Linux has no portable graceful quit, so it only shows the
data. System processes, other users' processes, background processes (macOS), Spacerise and
the programs that started it are never offered. Each request is checked again against the
live process list before anything is sent.

An open app cannot be uninstalled. Instead of sending the user away, Spacerise offers to ask it to
quit, with this same request, once and never forced. It waits up to 20 seconds after the app
answers, then reads the list again: only the engine decides that the app can go. Quitting works by
name, so nothing is offered when two installed copies share one. Closing the question ends the wait.

## D39 — Protected folders chosen by the user

Users can protect folders in Settings (or `spacerise protect add`). The guard refuses them,
everything inside them and any folder that contains them, whatever proposes the deletion.
They still appear in scans: protecting is about cleaning, not seeing. Settings live in
`<config dir>/settings.json`, written atomically. A damaged settings file stops cleaning with
an error instead of being ignored, because ignoring it could expose a folder the user asked
to keep. Spacerise's own config and data folders are on the built-in protected list.
Entries are saved exactly as written and never rewritten, because a link in the path can lead
elsewhere tomorrow. The guard works out what each one means every time and protects all of it: the
written path, where its links lead now, and, after a `..`, both the folder above the written name
and the one above the link's target, even if that target is missing. Working out a path may only
ever add protection. Removing an entry matches the same text first, then other ways to write it.

Every change to the settings goes through `Settings::update`, which holds a lock on
`settings.json.lock` while it loads, changes and saves. The lock is a separate file, never deleted,
because each save replaces the settings file. On disks without locks changes still work, but are not
protected from each other.

## D40 — CI and releases

CI runs on pushes to `main` and on pull requests only (not on every branch push), and a release waits
for its result instead of running it again. The Linux arm64 CLI is not built. A `v*` tag builds everything into a draft release; a final job
publishes it only when CI and every build succeeded, so a half-built release is never visible.
macOS runners are often scarce (GitHub cancels a job that waits too long for one), so each
workflow asks for as few as possible: both macOS apps are built in one job, and both macOS
command-line builds in another. A cancelled job can be rerun from the Actions page; the release
stays a draft until it succeeds.

## D41 — Force clean: soft and hard protections

Some refusals guard against likely mistakes and can be overridden with "Force": files in a git
work tree, app data picked by hand, rule items outside the home folder, files that changed after
the review, and cloud-only files. The others never can: system folders, other users' files, key
folders (the home folder, Desktop, ...), credentials and keychains, personal libraries, DLLs and
drivers (D48), unreadable folders, folders the user protected, and other disks. Forced items are checked again, with the same split, right before
they are cleaned, and must not have changed since they were forced: Force accepts what was there
when the user clicked, not what is there later. "Don't ask again" only skips the confirmation when items go to the Trash;
permanent deletion always asks (a click, no typing).

## D42 — Startup and background programs

"Stop for good" means turning off the automatic start, never uninstalling. It uses each system's
own reversible switch and needs no administrator rights: `launchctl disable` for LaunchAgents on
macOS, Task Manager's `StartupApproved` values and Store apps' background permission on Windows,
`Hidden=true` autostart overrides and `systemctl --user disable` on Linux. Items installed for all
users on Windows (HKLM) need administrator rights, so the app points to Task Manager instead.
Suggestions come from a curated list (`core/rules/startup.toml`) with the same Safe / Review levels
as cleaning rules; desktop and system components are listed but locked. "Stop now" sends SIGTERM on
macOS and Linux; on Windows it asks each process to close and forces only the ones that refuse
(windowless processes), one at a time, so a window that is asking to save is never forced. Only
the current user's processes are reached, never system ones or Spacerise itself.

A process belongs to an item only when that is certain: the same program file (full path, links
resolved) and, for programs that run others (`python`, `node`, `powershell`, `flatpak`, ...) or
arguments that name something, the same arguments. Store apps match by package folder, and
systemd reports the pids of its own services. A program that only has the same name is `uncertain`:
"Stop now" explains it and stops nothing, because ending the wrong process can lose work.

Turning a launch agent off also unloads it when it is not running, because launchd would start it
again at its next interval or file change. Autostart entries are replaced, never written through: an
entry may be a link to a file that something else owns.

## D43 — What changed since the last scan

After each scan Spacerise keeps the paths and sizes of the larger folders (at least 1 MB and at
least 1/10,000 of the total, at most 4,000 folders, 12 levels deep) in its data folder: no file
names, no contents. The next scan of the same folder is compared with the newest snapshot that is
at least 6 hours older (scans in a row replace the latest one, so they keep an older baseline).
The list points at the folder that explains a change: a folder is listed only if no subfolder
accounts for 60% of its change, and a folder whose subfolder is listed is left out. Six snapshots
are kept per folder and the 40 most recently scanned folders are remembered. A size of 0 only
means "below the threshold", so the UI says "under 1 MB" rather than "new" or "gone". When the two
scans could read very different numbers of items (Full Disk Access granted in between), the panel
says so. The history can be turned off and deleted in Settings (`--no-history` in the CLI).

If the settings cannot be read, no history is kept, because the user may have turned it off. Without
a settings file the default applies: on.

## D44 — Installers in Downloads

A new "Old downloads" category offers installers downloaded more than 14 days ago, as Review
(never pre-selected): `.dmg`, `.pkg`, `.xip` on macOS; `.msi`, `.msix` and `.exe` files whose name
contains `setup` or `install` on Windows (other `.exe` files may be portable apps); `.deb` and
`.rpm` on Linux (AppImages are the app itself). Other files in Downloads stay in the "old files"
finder, where the user picks them one by one.

## D45 — Finding by name

The space map can search the scanned tree by name: plain text matches anywhere in the name,
ignoring ASCII letter case; `*` and `?` match the whole name with the file system's usual case
rule. The search runs over the scan in memory (no disk access) and lists the 200 largest matches.

## D46 — Leftovers of uninstalled apps

Leftovers are offered only when Spacerise is confident the app is gone, and always as Review.
On macOS a folder named after a bundle id (`com.vendor.App`) in Containers, Application Support,
HTTPStorages, WebKit or Saved Application State is a leftover when no installed app has that id,
belongs to it (extensions, helpers) or comes from the same vendor (`com.vendor`), because apps of
one vendor often share data. Installed apps come from Spotlight (`mdfind`), the usual app folders,
running programs and installed launch agents. Application Support folders named after an app
(`Slack`) also need 180 days without use and no installed app, program or command with a similar
name; lower-case names (system services) and Apple folders are never offered. On Windows only
AppData folders that match nothing in the uninstall list, Program Files, the Start menu, running
programs or `PATH`, and were not used for 180 days, are offered; folders on `PATH` and known tool
and system folders are skipped. On Linux only Flatpak (`~/.var/app`) and Snap (`~/snap`) data of
apps that are no longer installed. Preferences files are left alone (tiny, and too often written
by helpers that have no app). The folders `Google` and `JetBrains` are never leftovers: they hold
the local history and scratch files of IDEs. Leftovers are deduplicated last: a folder another rule explains is
offered by that rule. They go to the trash and through the safety guard like every rule item.

Leftovers need a complete list of what is installed. If Spotlight does not answer, nothing is judged
by bundle id. If a custom Flatpak installation cannot be read or its disk is missing, no Flatpak
data is offered.

## D47 — Languages

The interface is in English and Italian. English texts are the keys (`t("Scan disk")`), so the
code stays readable and a missing translation falls back to English. Texts that come from the
engine (reasons an item was skipped, notes, provider labels) are translated in the app by exact
match and a few patterns; the engine and the command line stay in English, which keeps logs,
JSON output and bug reports in one language. The language follows the system unless chosen in
Settings, and is stored in the app's local storage. `npm run check:i18n` (run by CI) fails when an
interface text has no Italian translation, and a core test fails when a bundled rule or startup
suggestion, or a reason given by the safety guard, has none. Numbers and dates use the language's format; CSS widths never do.

## D48 — DLLs and drivers are verified by the user, never cleaned

Files ending in `dll`, `ocx`, `sys`, `drv` or `cpl` (any letter case, every OS) are often shared or
hard to replace, and nothing in a file name says whether they still matter. The guard refuses them,
and refuses whole any folder that holds one at any depth. "Force" cannot override it, and there is
no exemption for developer folders: a `node_modules` with one DLL is kept. Smart Clean reports such
items separately ("to verify"), offers nothing inside them through other rules, and leaves them out
of every total; one that is too recent for its
rule is still just "recent". macOS and Linux libraries (`dylib`, `so`) follow the usual rules, and a
link named `x.dll` is only a link. When a selected folder is refused for this reason, other selected
items inside it are refused with it; a file picked by hand without the folder is the user's choice.

Emptying the trash follows the same rule and is checked again right before it runs. On Windows
the recycle bin is read through the shell: the original name of each item is checked, and deleted
folders are searched through their `$R...` folder. If a deleted folder cannot be read, the bin is
not emptied. The personal libraries, repositories and cloud files a user put in the trash do not
block it. Docker data and iOS simulators cannot be inspected from outside, so their actions are
unchanged; they stay permanent, never pre-selected and confirmed separately.

On Linux the trash may rename a file, so the name in its `.trashinfo` counts as well as the one in
the trash. Without a readable note, a number at the end is ignored.

## D49 — Looking inside folders

One walk per folder measures it and looks for what must not go with it, without following links:

- **hard** (never overridable): DLLs and drivers, personal libraries and keychains, a mounted disk
  (by device number, plus the mount table on Linux for bind mounts and volume links on Windows),
  and a subfolder that cannot be read;
- **soft** ("Force" accepts it): cloud-only files and, for folders picked by hand, a nested git
  repository, even below an ignored folder or `node_modules`.

An unreadable subfolder is hard because it could hold any of the hard cases. On macOS a cloud-only
*folder* is treated the same way: listing it could download it (D12), so its contents are unknown.
Hard reasons are reported before soft ones, so "Force" is only offered when it can work.

Smart Clean reuses its measuring walk for these checks. The plan walks each selected item once for
the preview (and shows those sizes) and once more right before cleaning. That second walk cannot be
saved: it is what notices a DLL added after the preview.

Permanent deletion does not rely on that walk alone, since deleting a large folder takes time. It
tests every name in a folder before removing anything from it, lists again a folder that was written
to meanwhile, and stops at the first DLL, driver, library or keychain. That file and the folders
above it stay, what went before is gone, and the result says "partly removed", why, and how many
bytes went. Emptying the trash works the same way for DLLs and drivers. On Unix the walk works
relative to open folders and never follows a link put in place of an entry; on Windows each folder
is kept open so that it cannot be renamed or replaced. What remains: a file renamed over an
already-tested name in the same instant, a folder *above* the item replaced by a link between the
last check and the start of the deletion, and, on Windows, a DLL put into an already-trashed folder
while the shell deletes that item. Moving to the trash is one rename, and everything can be restored.

The system can name files in ways the protected list would not match. The macOS paths `/.vol`,
`/.nofollow` and `/.resolve` are refused, an existing path whose real name cannot be found is too
(except on Windows, where some drives cannot give one), and names are tested both as typed and as
they are on disk (`driver.ſyſ` opens `driver.sys`).

## D50 — What "changed since the review" means

For items picked by hand and for Review and Caution items, the number of files, their total length
and the newest modification time (seconds) must match the preview. Length is used rather than disk
blocks, because a file system can re-pack a file that did not change. Safe rule items are caches
that running apps rewrite constantly: only the item's own date (and length, for a file) is compared,
but every other check still runs. Opening a folder in Finder can add a `.DS_Store`, which counts as a change: reviewing
again is the safe answer.

## D51 — Which temporary folder to trust

Rules may clean the temporary folder even inside system folders, so a wrong `TMPDIR` or `TEMP` would
open whatever it names. It counts only if it is not a disk, the home folder, a key, system or
app-data folder, or a folder above one (the shared `/tmp` is fine). Otherwise its rules find
nothing. The temporary folder itself is never deleted, only its contents.

## D52 — Project folders inside installed apps

`node_modules` or `build` folders inside a `*.app` bundle or an Electron `resources/app` are part of
the app: deleting them breaks it. The project search does not enter those folders. A project whose
own folder happens to have such a name is missed, which is the safer error.

## D53 — What the command line promises to scripts

Exit code 0 means the command did what was asked, 1 that it failed, 2 wrong arguments. For `clean`
and `remove`, 1 also covers an item that failed, a clean that cleaned nothing, and a request where
everything was refused or missing; a preview with something to clean, a cancelled confirmation and
"nothing to clean" from `clean` are 0. Some items refused among others that were cleaned is 0 too:
the plan and `--json` list them.

If the output is closed before a clean starts, nobody saw the preview, so nothing is cleaned.
Names from the disk are printed with control and direction-changing characters escaped, because a
file name could otherwise rewrite the preview; `--json` keeps the real names.

`toVerify` in `--json` lists DLLs and what holds them (D48). For `duplicates`, `wasted` counts every
extra copy and `removable` only those Spacerise would remove.

A category that could not be checked is always reported. It is a failure only when the user named
categories and nothing was selected: Docker not running must not make a general clean fail. Values
that cannot be understood exit with 2; a category or path that does not exist exits with 1. Once an
uninstaller has started, a closed output is no longer an error.

## D54 — Counting what was left out

An analysis has no finding for a rule whose matches were all too recent or protected, so the app
never shows empty groups. The totals of such items are on the analysis itself (each path once, even
when several rules match it), which lets the command line explain an empty result without searching
the disk again.

## D55 — Undoing a clean

Each logged item notes where it landed in the trash, the folder it was in (links resolved), and its
kind, size, date and file number. macOS returns the place from `trashItemAtURL`; `objc2-foundation`,
already used by the `trash` crate, exposes it without unsafe code. Nothing has to be searched, so
undo works without Full Disk Access: that permission is needed to list `~/.Trash`, not to move a
known item out of it. Linux and Windows do not return the place, so their trash is listed once after
a clean.

Putting back never replaces anything. macOS and Linux use a rename that fails if the name is taken,
into a folder opened level by level without following links, so a folder swapped for a link cannot
redirect it. A disk without such a rename gives an error rather than a risk. Windows has no such call
without unsafe code: the name is checked right before the shell moves the item, which leaves a very
short window.

The log is a plain file, so it is not trusted. The item must be directly in the user's own trash and
still be the same one (same file number, or same size and date). It must have come from the place it
goes to: Linux and Windows trashes record that; on macOS only its name can be compared. The guard's
hard protections apply to the destination, including folders the user protected. App data is allowed,
since most caches live there, except places whose programs start by themselves (LaunchAgents,
autostart, shell profiles). An app may go back to `/Applications`, though the folder is a system one.

The log stays append-only. An undo adds a line with the clean's id and the items put back; older
versions skip it, and ignore the new fields. Records without an id get one derived from their text.
If a power cut left half a line at the end, the next record starts on a new one.

A clean can be cut short by a quit, a crash or a power cut. While it runs, a file of its own next to
the log (`clean-<id>.running.jsonl`) gets a line before and after each item, written to the disk about
once a second, and is held with a file lock. When the clean ends, its record goes in the log and the
file is deleted. A file that nobody holds is an interrupted clean: History shows it as such and it can
be undone, with the same checks as the log. The log's own format did not change, so 0.4.0 reads it as
before; it does not show interrupted cleans. An item that was moved just before the cut, without its
second line, is looked for only in the user's trash and put back only if it is certainly the same.
On disks without file locks a clean that is still running may show as interrupted.

The record of a running clean is deleted only after the log is on the disk. If both exist, the log
line counts.

## D56 — Free-space trend

One small file holds at most one point per disk every 6 hours, for 400 days and 40 disks. It follows
the scan history setting and is deleted with it. Points later than the present, left by a wrong
clock, are dropped, because they would block new ones.

## D57 — CSV export

Names come from whoever made the files, and spreadsheets run cells that start with `=`, `+`, `-` or
`@`. Every path is quoted, such cells get an apostrophe, and control characters are written out. The
file starts with a UTF-8 mark so that Excel shows accents. The path comes from the window, so the
engine only writes absolute paths ending in `.csv`, and replaces a file only once the new one is
complete.

## D58 — Uninstalling apps

On macOS an app is a folder the user may drag to the trash, so Spacerise does the same and takes the app's own data
along. The guard has an origin for it, `Uninstall`, that opens nothing by itself: it needs a scope, which only the
engine can make, from a fresh look at the disk (the UI sends an id that is only compared with that list). A scope
names one bundle directly in `/Applications` or `~/Applications` (or one folder below) and existing paths in
`~/Library` named exactly after its bundle id: Containers, Application Support, Caches, HTTPStorages, WebKit, Saved
Application State, Preferences (also ByHost) and Logs. The guard tests those locations again itself. All other
protections apply, soft ones too; there is no "Force" and no permanent deletion.

Data is left out when in doubt: folders named after the app or its vendor, group containers, containers of
extensions, links, ids with fewer than three parts, and everything when another installed app has the same id or one
nested in it (`com.vendor.App.Helper`), since those share data. A different app of the same vendor does not block
data named exactly after this one. These apps stay: Apple's, Spacerise, running ones, those owned by another user (App
Store and all-users installs: Finder can ask for a password, Spacerise never does), those without a readable
`Info.plist`, and those with DLLs (D48), which includes many .NET and some Electron apps.

The app goes first. Right before, the engine looks again: same id, not running, data still only its own, nothing
changed since the preview. If the app stays for any reason its data stays too. Data that is refused on its own (a DLL
inside, a protected folder) stays while the app goes, and the preview says so. Login items and launch agents outside
the bundle are only reported.

Bundle ids and dates of use come from Spotlight's index, so no other folder is opened. Without Full Disk Access,
containers are listed with size 0: measuring them would make macOS ask for permission.

An app's data counts as its own only if no other copy of the app exists, and Spotlight is what knows of
copies elsewhere. If it fails, takes too long, answers nothing or does not even list the app being
removed, the data stays and the preview says why. The app folders are also searched 8 levels deep, and
inside bundles where helper apps live, without relying on Spotlight.

On Windows and Linux Spacerise deletes nothing itself. On Windows it starts the app's uninstaller (D66). Folders from
the registry are only measured below the usual install folders, never on a network path. On Linux it opens the software centre, if there is one, without passing
anything on.

An uninstall is undone like any clean (D55): the app may go back to the folder it came from, although
that folder is a system one, and to no other place there.

## D59 — Details of a DLL

"To verify" is only useful if the user can find out what a DLL is. `inspect_library` reads the
version resource, the import tables, the processor and whether a signature block is present, and
judges the owner from the path. It never loads the file, does not open cloud-only files, and does
not follow a link. "Signature present" is all it says: checking one needs the system's certificates,
and Windows signs many of its own files in separate catalogs, so "none in the file" is no alarm.

The parser is written by hand (about 300 lines). `object` and `goblin` (both MIT or Apache-2.0) are
good, but neither decodes version resources, which is the part that matters most here, and they
expect the whole file in memory or a cache of it. Every offset is checked against the file, all
reads of one file together stay under 2 MB, and tables and loops have fixed limits. Tests cut a valid file at
every length and damage it at random with a fixed seed.

The outermost meaningful folder decides the owner: `node_modules` inside an installed app belongs to
the app. App data can outlive its app, so a folder in `AppData` gives a name but the hint stays
"unknown". "Used by" lists at most five programs from the app's folder (or the file's own one) whose
import table names the file. An empty list proves nothing: programs also load libraries while
running, and .NET programs do not list theirs there. It is not computed for Windows' own files.

`usedByChecked` says whether programs were looked for, so that an empty `usedBy` is not taken for
"none uses it" when nobody looked.

## D60 — Empty folders

They free nothing, so no risk is worth taking. Besides what the guard refuses, the search does not
enter app data, hidden folders at any depth, `node_modules`, bundles, document packages, virtual
machines, `*.git`, other disks, cloud-only folders, and folders that look like an installed program (a
DLL or an uninstaller in them) or a tool's (`pyvenv.cfg`, `conda-meta`, `CACHEDIR.TAG`).

Some software needs its empty folders: git does not recognise a repository without `refs`, and
PostgreSQL does not start without `pg_notify`. So a marker file keeps the whole tree below it, even when
the search starts inside: repositories (also bare ones), databases, mail folders, backups, game and
media libraries, and any project with a usual manifest (`package.json`, `Cargo.toml`, `*.sln`...). The
home folder itself is exempt, or one stray file there would hide everything. The price is that a stray
manifest in a folder such as Downloads hides the empty folders in it.

Whatever is not entered, cannot be read, or changed in the last day counts as content, so the folders
above it stay. Folders like Desktop and Music are searched but never offered. The count is of the empty
folders inside the listed one.

## D61 — One wildcard folder in a rule path

Browsers and IDEs keep one folder per profile or version (`Profile 1`, `IntelliJIdea2025.3`). A rule
path may use a wildcard for one folder in the middle, with limits that keep D18 true: never the first
folder after the variable (`{home}/*/x` would look everywhere), only one, and then the last segment
is an exact name, so what is removed is always spelled out. Links are not followed. Such a rule is as
specific as one with an exact path (D19).

## D62 — App folders that mix caches and data

Only named cache folders are listed for browsers, chat apps and editors, never the folder of the app
or `Service Worker` (offline data of web apps). Three folders inside the general cache folders are not
only caches, so the "App caches" rules of macOS and Linux no longer offer them whole: JetBrains and
Android Studio keep the local history of the user's files there, Spotify may keep offline songs, and
on Linux `~/.cache/huggingface` holds the sign-in token and AI models are slow to download again.
Their own rules offer the parts that can go. For JetBrains IDEs and Android Studio that is only the
logs: the contents of the local history are in the same store as `caches`, and the history is deleted when
that store is made again, so "the IDE recreates it" is true and still loses the user's work. `index` is
left out too, because its independence is not certain. Steam's shader cache is Review: for some Windows
games it also holds converted videos. Windows' `Package Cache` is never listed: repairing or
removing programs needs it.

iPhone and iPad backups (`MobileSync`) are never offered and are fully protected on macOS and
Windows, because they are often the only copy. Only the system installers (`.ipsw`) that Finder and
iTunes download again are offered.

## D63 — Property lists have limits

`Info.plist` and launch agents come from any app, and a deeply nested one could exhaust the stack and end
the program. One reader serves every use: at most 8 MB, 64 levels, 200,000 values and 32 MB of text,
counted while reading, before anything is built. A file beyond a limit counts as damaged. This uses the
event reader of the `plist` crate, which its authors may change in a minor version, so the version is
pinned to `~1.10.5`.

## D64 — Nothing stops a clean but its own Stop button

Scans and searches replace one another, but a clean or an undo that is running is never cancelled by
another command. The new one is refused with a message, before it changes anything: a refused clean
keeps its preview. The check is in the engine side of the app, so it does not depend on the interface.

An undo would also end a scan, so it asks the same question as a new search. "Free now" already has
a question of its own, so there the warning is a line in it.

## D65 — A page fails alone

Two rows with the same key stop Svelte while it draws, and the page before stays on screen under a sidebar
that already moved on. Ids are therefore made unique in the engine and again where the interface receives
them, and each page has an error boundary, so a mistake nobody foresaw costs one page and not the app.

## D66 — Uninstalling on Windows

Until 0.5.1 the button opened Settings > Installed apps, because any program can write the user's uninstall list. That
page cannot be opened at a given app, so the user had to find the app again and click three more times. Spacerise now
does what that page does: after one confirmation it starts the app's `UninstallString`. Running it gives the program
that wrote it nothing it could not already do as the same user, with three limits:

- No shell. The command must name an existing `.exe` on a local drive that is not an interpreter (`cmd`, PowerShell,
  `rundll32`, ...). Windows Installer products are recognised by their product code and only that code is used, with
  `/x`, a progress window and no restart.
- When Spacerise runs as administrator, entries of the user's own list are not started, since they would get rights
  their author may not have.
- Everything else still opens the page of Windows. Apps marked `NoRemove` say that Windows does not allow it.

Quiet uninstall commands are not used: they skip questions such as whether to keep saved games. Store apps are removed
through Windows' package manager for the current user, with their data. Neither can be undone, and the question says
so. The program starts through `ShellExecuteEx`, the only way to let Windows ask for administrator rights: it is the
one `unsafe` call in the project.

An app installed inside another one's folder, such as a game in its launcher's, is no longer counted in both.

## D67 — One check, and what changed

The check on the Overview runs the searches that already exist, in turn, because the engine does one long
task at a time. It has no search of its own, so each page shows the same results as if the user had started
it there. It stops when a step is cancelled, also by something else the user started. Duplicates are only
looked for in Downloads: comparing the whole home folder takes minutes, and the Duplicates page still does it.

What changed is found by comparing lists, not by watching: a service that always runs is what users want a
cleaner to remove. The price is that the time of a change is when it was noticed, and the page says so.
Three cases would report things that did not happen, so they are left out: a whole source of the system's
list that suddenly has no entries (it did not answer), an app that comes back under a new id with the same
name (an update), and a size that is measured for the first time (not growth).

Screenshots are recognised by name or by the folder systems put them in, so they are never selected for
the user.

## D68 — Freeing the space of a clean

Moving to the trash frees nothing, so a clean used to end with a step by hand: open the trash and empty it,
together with whatever else was in there. "Free now" deletes only what that clean moved. It trusts the clean
log no more than an undo does: same place, same file, same origin, or the item stays. A folder with a DLL in it
stays whole, as when the trash is emptied.

It asks with a plain question instead of the typed word: the items were reviewed before the clean, and the
question names how many go and that they cannot come back. The focus starts on Cancel.

Deleting for good needs the same file number. Only APFS is known never to reuse numbers, so on any
other disk kind, size and date must match too.

## D69 — What an uninstalled app left on Windows

Uninstallers often leave the user's data. The leftovers rule only offers folders unused for 180 days, which is
right for a guess about any folder and useless for an app the user removed a minute ago. Here the app is known, so
the folder needs its whole name instead (`<App>`, or `<App>` in the publisher's folder), and nothing installed may
have a similar one. The publisher's own folder is never offered, nor anything of Microsoft. The interface only
sends the app's id; the engine kept the rest from before the uninstall. The folders go through the usual review.

## D70 — Checking when Spacerise opens

Off by default, since a check reads the whole home folder and macOS may ask for permissions. It never stops
another task, and does not repeat within 12 hours. Nothing runs while Spacerise is closed.

## D71 — What a search found is checked again

The preview only knows how an item looks at that moment, not what happened since the search. So the
engine keeps the results of each search, and the interface only says which paths are selected. A
copy goes only while another copy that is not selected and not in the trash is a different file and
has the same size and exact date as when it was read. Right before removal the two are compared byte
by byte, because a file can change and keep its size and date. This reads both files once more,
which is slow for very large files on hard disks, but the last copy of a file cannot be replaced.

An empty folder must still be empty. Force does not override any of this: searching again does. A
large or old file that changed is skipped but can be forced (D41). The command line only gets paths
typed by the user, so it has no search to compare with.

## D72 — A stopped search never replaces the results on screen

A scan, an analysis or a search that can be stopped keeps its results under the same lock that stops
it. Analyses and scans have a number: a review of another analysis is refused, and after a stopped
scan the interface shows the scan the engine really has.

## D73 — Paths that are not valid Unicode

A file name need not be valid Unicode, but JSON must be. So whatever Spacerise writes as JSON (the clean
log, settings, `--json`, answers to the interface) keeps such a path as it is, with a NUL and hex
digits for what is not valid. No path can contain a NUL, ordinary paths look the same as before, and old
files still load. The interface sends a path back exactly as it got it.
