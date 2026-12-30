<div align="center">

<img src="app/app-icon.svg" width="96" alt="Spacerise logo">

# Spacerise

**See what fills your disk. Free space without breaking anything.**

[![CI](https://github.com/TopalliAlesjo/spacerise/actions/workflows/ci.yml/badge.svg)](https://github.com/TopalliAlesjo/spacerise/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![macOS · Windows · Linux](https://img.shields.io/badge/platforms-macOS%20·%20Windows%20·%20Linux-informational)

[![Leggi in italiano](https://img.shields.io/badge/Leggi_in-italiano-2f6fed?style=for-the-badge)](README.it.md)

**🔒 100% offline · no telemetry · no account · nothing leaves your computer**

<!-- DEMO GIF GOES HERE. Record Overview → Space map → Smart Clean → Review, save it as
     docs/demo.gif, then replace this comment with:
<img src="docs/demo.gif" width="820" alt="Spacerise demo: scanning a disk, exploring the treemap and cleaning safely">
-->

</div>

---

Spacerise is a free, open-source disk cleaner for **macOS, Windows and Linux**, with a
desktop app (in English and Italian) and a command-line tool built on the same Rust engine.

- **See** what takes up space with an interactive treemap and a sortable list. It scans
  a million files in about two seconds on a modern SSD. Find anything by name, and see what
  grew since your last scan.
- **Check everything with one click:** junk, applications, large files, duplicates in Downloads and
  old screenshots, summed up on one page.
- **What changed:** apps installed, updated, removed or grown, and programs that began to start by
  themselves, without a background service.
- **Find** what is safe to remove: app caches, `node_modules`, Rust `target/`, Xcode
  DerivedData, package manager caches, Docker leftovers, old logs, large and old files,
  duplicates, and empty folders.
- **Free** space knowing exactly what will happen. Files go to the trash, every clean is
  previewed, and system folders are never touched. Changed your mind? **Undo** puts it all back.
- **Uninstall apps:** every installed app with its size, its data and when you last used it. On
  macOS Spacerise moves an app, and the data that is certainly its own, to the trash after the
  usual preview. On Windows one
  click and a confirmation start the app's own uninstaller, or remove a Store app; then Spacerise
  offers to remove the data folders it left behind. On Linux it opens
  your software centre.
- **Clean up after uninstalled apps:** find the data folders that apps left behind when you
  removed them, conservatively (nothing of an app that is still installed).
- **Who does this DLL belong to?** Spacerise never removes DLLs and drivers, but it helps you check
  them: maker, product, version, processor, whether a signature is present, the app or project its
  folder belongs to, and the programs near it that use it. The file is only read, never loaded.
- **Watch your free space:** see how it changed over time on each disk, and export the space map
  as CSV.
- **Free memory** the honest way: see which apps use your RAM and quit the ones you don't
  need, gracefully, so they can still ask you to save (macOS and Windows). Turn off programs
  that start by themselves (Xbox Game Bar, updaters, chat apps, ...), reversibly.

<!-- SCREENSHOTS GO HERE. Save docs/screenshot-map.png and docs/screenshot-clean.png, then use:
<p align="center">
  <img src="docs/screenshot-map.png" width="49%" alt="Space map with treemap and list">
  <img src="docs/screenshot-clean.png" width="49%" alt="Smart Clean with risk levels">
</p>
`npm run dev:mock` in app/ shows the UI with demo data, handy for clean screenshots. -->

## Install

Download the file for your system from the
[releases page](https://github.com/TopalliAlesjo/spacerise/releases/latest).

| System | Desktop app | Command line |
|---|---|---|
| **macOS** (Apple Silicon) | `Spacerise_*_aarch64.dmg` | `spacerise-cli-*-aarch64-apple-darwin.tar.gz` |
| **macOS** (Intel) | `Spacerise_*_x64.dmg` | `spacerise-cli-*-x86_64-apple-darwin.tar.gz` |
| **Windows** | `Spacerise_*_x64-setup.exe` or `.msi` | `spacerise-cli-*-x86_64-pc-windows-msvc.zip` |
| **Linux** | `.AppImage`, `.deb` or `.rpm` | `spacerise-cli-*-x86_64-unknown-linux-gnu.tar.gz` |

Each release also has a `SHA256SUMS.txt` file. To check a download, put both in the same folder and run
`shasum -a 256 --ignore-missing -c SHA256SUMS.txt` (macOS) or
`sha256sum --ignore-missing -c SHA256SUMS.txt` (Linux).

Homebrew, winget and Scoop manifests are generated for every release too (see
[packaging/README.md](packaging/README.md)), but they are not published to a tap, a bucket or winget yet.

> [!NOTE]
> Spacerise is not notarized by Apple, so macOS blocks it the first time. Open it once and choose
> **Done** (not **Move to Trash**). Then open **System Settings → Privacy & Security**, scroll down to
> **Security** and click **Open Anyway** next to Spacerise: the button is there only after you tried to
> open the app. After an update you may have to turn Full Disk Access on again.
>
> If macOS says that version 0.6.0 or older is **damaged**, install a newer version.
>
> Windows SmartScreen may ask you to click **More info → Run anyway**.

## Why it's safe

Cleaning tools can do damage. Spacerise is built so that the safe path is the only
easy path.

1. **The trash first.** Files and folders are moved to the system trash, so you can restore
   them. Spacerise can also put a whole clean back for you: **Undo** right after a clean or in
   History, or `spacerise undo`. It never replaces anything that is at the original place by then.
   Permanent deletion is a separate choice, and you have to type `DELETE` to confirm it. After a
   clean you can also free its space at once: that asks first, and deletes only what that clean
   moved to the trash.
2. **You always see the plan.** Before anything happens you get the exact list of paths and
   sizes, and you can expand any folder to see every file. A **dry run** shows the result
   without changing anything.
3. **A protected list that cannot be bypassed.** Every path goes through a safety guard,
   and the cleaner only accepts paths the guard approved (enforced by Rust's type system).
   The guard looks inside every folder, at any depth, and runs again right before each
   deletion. It never touches:
   - **DLLs and drivers** (`.dll`, `.ocx`, `.sys`, `.drv`, `.cpl`), on any system. Other programs
     may need them, so they are yours to verify: a folder that holds even one is kept whole and
     listed as "to verify", and a trash that holds one is not emptied
   - system folders: `/System`, `/usr`, `/etc`, `C:\Windows`, `Program Files`, …
   - other users' files
   - passwords and keys: keychains, `~/.ssh`, `~/.gnupg`, cloud CLI tokens, …
   - your photo and music libraries, Mail, Messages, iCloud Drive
   - other disks, and folders with a disk mounted or an unreadable folder inside
   - app data, except the cache folders that a cleaning rule names and, when you uninstall an
     app, the folders named exactly after that app
   - Apple's own apps, apps that are running, and apps installed for all users
   - anything in a git repository that is not ignored by `.gitignore`, and `.git` itself
   - anything that changed since you reviewed it: for what you pick by hand and for **Review**
     and **Caution** items, the number of files, their total size and the newest date must be the
     same as in the preview. Caches marked **Safe** change all the time while apps run, so for
     those only the item's own date is compared (and its size, for a single file)
   - any folder you protect yourself in Settings (`spacerise protect add <folder>`)

   If you really mean it, **Force** (one click and a confirmation, or `--force`) cleans items
   skipped for being in (or containing) a git repository, being app data, having changed or
   being cloud-only. The other protections, DLLs included, can never be overridden, and
   uninstalling an app has no Force and no permanent deletion.
4. **Careful scanning.** Symbolic links are never followed. Hard links are counted once.
   Other disks mounted inside a folder are not entered. Cloud files (iCloud, OneDrive,
   Dropbox) that are not on your disk are **never downloaded**: they are marked "cloud only".
5. **Risk levels.** Each cleaning rule is marked **Safe**, **Review** or **Caution**. Only
   Safe items are pre-selected, and permanent actions (such as Docker prune) never are.
6. **A log of every clean.** What, when and how much, kept on your computer (`spacerise history`).
   A clean cut short by a crash or a power cut is there too, and can be undone.
7. **No admin rights, ever.** Spacerise never asks for `sudo` or administrator access. On Windows
   the uninstaller of an app may ask for it itself.

The design choices behind all this are in [DECISIONS.md](DECISIONS.md), and the safety
tests are in [`core/tests/safety.rs`](core/tests/safety.rs).

## Privacy

Spacerise works **100% offline**. It has **no telemetry, no analytics, no crash reporting
and no update checks**, and it sends **no data** to any server.

The only programs it ever starts are:

- Finder, Explorer or your file manager, System Settings, the Windows page for installed apps, or
  your Linux software centre, when you click a button that opens them
- on Windows, the uninstaller of an app, when you confirm that you want to uninstall it
- Docker and Xcode's `simctl` (through `xcrun`), to ask about their own data and to clean it if you
  say so
- on macOS, Spotlight's `mdfind`, to list the installed apps, when you last used them, and other copies of
  an app (if it does not answer, the data of an app you uninstall stays)
- on Linux, `dpkg-query` or `rpm`, to find out which package an app comes from
- when you quit or stop a program, or turn a startup program off or on: `osascript` and `launchctl`
  (macOS), `taskkill` (Windows), `systemctl --user` (Linux)

What it stores stays on your computer:

- the log of your cleans, with where each item is in the trash, so that it can be put back
- the sizes of the larger folders after each scan, to show what changed
- your apps with their version and size, and your startup programs, each time they are listed, and what
  changed between two lists (kept 90 days)
- the free space of each disk (at most one point every 6 hours, kept 400 days), to draw the trend
- your settings, such as the folders you protected

Scan history, the changes and free space can be turned off and deleted in Settings.

## Command line

```bash
spacerise scan ~/Projects               # what takes up space, as a tree, and what changed
spacerise scan ~ --find '*.iso'         # find files and folders by name, largest first
spacerise disks                         # total, used and free space per disk
spacerise analyze                       # what Smart Clean could free (deletes nothing)
spacerise clean --category node_modules --dry-run
spacerise clean --category package-cache          # asks before moving to the trash
spacerise duplicates ~/Pictures
spacerise large ~ --min-size 1GB --type video
spacerise old --months 6                # Downloads and Desktop
spacerise screenshots --days 90         # old screenshots: Desktop, Pictures, Downloads
spacerise empty ~/Documents             # folders with nothing in them
spacerise remove ~/Downloads/old.iso    # previewed, moved to the trash
spacerise inspect helper.dll            # who a DLL or driver belongs to
spacerise apps                          # installed apps, largest first
spacerise uninstall "Some App" --dry-run          # what would go: the app and its own data
spacerise uninstall com.vendor.App      # macOS: to the trash; Windows: starts its uninstaller
spacerise changes                       # apps installed, updated, removed or grown
spacerise memory                        # RAM use and the apps using the most
spacerise startup list                  # programs that start by themselves
spacerise startup disable <id>          # turn one off (reversible: startup enable)
spacerise history                       # past cleans, their ids, and what can be put back
spacerise undo                          # put back what the last clean moved to the trash
spacerise purge                         # free its space: delete for good what it moved there
spacerise undo 3a63ea79 --yes           # another clean, without asking
```

Every command accepts `--json` for scripts. `clean`, `remove`, `uninstall`, `undo`
and `purge` need `--yes` when they are not run in a terminal. `clean` and `remove` skip the trash with
`--permanent`. DLLs and drivers are listed as
"to verify" and never removed, whatever the options.

Exit codes: `0` when the command did what was asked (previews included), `1` when it failed, when
cleaning an item failed or when nothing asked for could be cleaned, `2` for wrong arguments (a category
or a path that does not exist is `1`). An item that was refused or skipped while others were cleaned is
listed, and the code is still `0`. `clean --json` lists in `errors` the categories that could not
be checked, such as Docker when it is not running. That is a failure only if you asked for them with
`--category` and there was nothing else to clean.

## What Smart Clean knows

| Category | Examples |
|---|---|
| System & app caches | browsers (Chrome, Edge, Brave, Firefox, Opera, Vivaldi, Arc) in every profile, Slack, Discord, Teams, Spotify, VS Code, Cursor, Steam shaders, `~/Library/Caches` (macOS), `%TEMP%`, Explorer thumbnails (Windows), `~/.cache` (Linux, XDG-aware) |
| Developer artifacts | `node_modules`, Rust `target/`, `__pycache__`, `.venv`, `.gradle`, `.next`, `.svelte-kit`, `.nuxt`, `.turbo`, Gradle/Flutter `build/`, Swift `.build`, Xcode DerivedData and caches, unavailable iOS simulators, Android emulator snapshots, AI models (Hugging Face, Ollama, LM Studio, PyTorch), and more |
| Package caches | npm, pnpm, Yarn, Bun, pip, uv, Poetry, Cargo, Homebrew, Go, Deno, Composer, NuGet, Gradle, Maven, CocoaPods, Playwright and Puppeteer browsers |
| Docker | unused images, stopped containers, build cache, unused volumes (via `docker system df`) |
| Logs | old app logs and crash reports, logs of JetBrains IDEs and Android Studio |
| Old downloads | installers left in Downloads for more than 14 days (`.dmg`, `.pkg`, `.msi`, setup `.exe`, `.deb`, `.rpm`) |
| App leftovers | data of apps that are no longer installed: `~/Library/Containers` and Application Support on macOS, unused AppData folders on Windows, Flatpak and Snap data on Linux |
| Trash | size of the trash, with an option to empty it |

Plus **large files** (any size threshold), **old files** in Downloads and Desktop, **old screenshots**,
**duplicates** (size, then partial hash, then full BLAKE3 hash), and **empty folders** (leaving out
hidden folders, projects, repositories, databases and every other place where software may expect its
folder to be).

Rules are plain TOML files in [`core/rules/`](core/rules), one per OS. Adding one is a small
pull request: see [CONTRIBUTING.md](CONTRIBUTING.md).

## How it compares

Facts from each project's website or repository, December 2026. Corrections are welcome.

| | License | macOS | Windows | Linux | Interface | Main purpose |
|---|---|:-:|:-:|:-:|---|---|
| **Spacerise** | MIT | ✓ | ✓ | ✓ | GUI + CLI | disk map, rule-based cleaning, duplicates |
| [WinDirStat](https://github.com/windirstat/windirstat) | GPL-3.0 | | ✓ | | GUI | disk usage treemap |
| [ncdu](https://dev.yorhel.nl/ncdu) | MIT | ✓ | | ✓ | terminal UI | disk usage browser |
| [dua-cli](https://github.com/Byron/dua-cli) | MIT | ✓ | ✓ | ✓ | CLI + terminal UI | disk usage, interactive deletion |
| [dust](https://github.com/bootandy/dust) | Apache-2.0 | ✓ | ✓ | ✓ | CLI | disk usage tree |
| [BleachBit](https://github.com/bleachbit/bleachbit) | GPL-3.0 | | ✓ | ✓ | GUI + CLI | cache and privacy cleaner |
| [Czkawka](https://github.com/qarmin/czkawka) | MIT (GTK, CLI) / GPL-3.0 (Krokiet) | ✓ | ✓ | ✓ | GUI + CLI | duplicates and similar files |
| [DaisyDisk](https://daisydiskapp.com) | proprietary | ✓ | | | GUI | disk usage map |

## Development

Requirements: Rust (stable), Node.js 20.19+ or 22.12+, and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```bash
cargo test --workspace                  # all Rust tests (temp folders only, never your files)
cargo run -p spacerise -- scan .        # the CLI

cd app && npm install
npm run tauri dev                       # the desktop app with hot reload
npm run dev:mock                        # the UI in a browser with fake data
```

The project layout:

```
core/   the engine: scanning, rules, safety guard, cleaning, finders (no UI code)
cli/    the `spacerise` command
app/    the desktop app: Svelte frontend, Tauri v2 shell in app/src-tauri
core/rules/   cleaning rules, one TOML file per OS
```

Benchmarks and how to run them: [docs/PERFORMANCE.md](docs/PERFORMANCE.md).
Releases: push to `main`, then push a `v*` tag; see [packaging/README.md](packaging/README.md).

## License

[MIT](LICENSE) © Spacerise contributors
