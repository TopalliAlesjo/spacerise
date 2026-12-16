# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [0.3.0]

0.2.0 was never published (its macOS build could not get a GitHub runner); its changes are
part of this release.

### Added

- App leftovers: Smart Clean finds the data of apps that are no longer installed (macOS
  containers and Application Support folders, unused AppData folders on Windows, Flatpak and
  Snap data on Linux), conservatively and as Review items (`spacerise clean -c leftovers`).
- The app speaks Italian: Settings › Language (same as the system, English or Italiano),
  with dates and numbers in the chosen language. Cleaning rules and startup suggestions are
  translated too.
- What changed since the last scan: the space map shows how much the folder grew or shrank since
  an earlier scan and which folders explain it (`spacerise scan` prints it too). Can be turned
  off and deleted in Settings, or with `--no-history`.
- Find by name in the space map (Cmd/Ctrl+F; `*.mp4` style patterns) and `spacerise scan --find`.
- "Old downloads": installers left in Downloads for more than 14 days (`.dmg`, `.pkg`, `.msi`,
  setup `.exe`, `.deb`, `.rpm`), as Review items.
- Startup & background: programs that start by themselves (LaunchAgents, Windows startup
  entries and background apps such as Xbox Game Bar and Calculator, Linux autostart and user
  services), with suggestions, a reversible on/off switch, "Stop now" and `spacerise startup`.
- Background processes can be stopped from the Memory view.
- Force clean: a red button in the review (and `--force`) cleans items skipped by soft
  protections after one confirmation, with an optional "don't ask again" for the Trash.
- Memory view and `spacerise memory`: RAM and swap use, the apps using the most memory, and
  graceful quitting of apps (macOS and Windows). No force-quit, no "RAM purge".
- 36 new cleaning rules: SvelteKit, Nuxt, Turborepo, Parcel, Angular, Bower, Gradle and
  Flutter `build/`, Swift `.build`, Haskell Stack, Elixir, Zig, Elm, pytest, mypy, Ruff, tox;
  Bun, Composer, NuGet, Gradle wrapper, Android SDK, Puppeteer, Playwright, uv, Poetry and
  Deno caches; npm logs; Xcode caches; NVIDIA/AMD shader caches on Windows.
- Findings are listed largest first within each category.
- Scans use about 40% less memory at their peak (≈200 MB for a million files) and the
  space map holds about a third less.
- Keyboard: the treemap is a listbox (arrows, Home/End, Enter to open, Backspace to go up,
  focus returns to the folder you came from); Backspace or Alt+↑ goes up anywhere in the
  space map. History shows the total space freed.
- File types: the space map shows what kinds of files fill the current folder (videos,
  images, archives, disk images, installers, documents, ...); large files can be filtered by
  type (`spacerise large --type video`, `spacerise scan --types`).
- Scan progress shows the folder being read (app and CLI), sampled so it costs nothing.
- Protected folders: a Settings page and `spacerise protect add|remove|list`. Protected
  folders, their contents and the folders containing them are never cleaned.

### Fixed

- Safety guard: letter-case variants of protected paths are refused on macOS and Windows;
  macOS whole-disk scan paths are checked under their usual names.
- Linux browser and app profiles are protected; Windows build and tests fixed; space map
  updates after a clean; many interface polish fixes.

## [0.1.0]

First release.

### Added

- Parallel disk scanner: symlinks are not followed, hard links are counted once, other file
  systems are not entered, cloud-only files are never downloaded, scans can be cancelled.
- Desktop app (Tauri v2 + Svelte): disk overview, treemap and list, Smart Clean, large and
  old files, duplicates, clean history, light and dark themes, macOS Full Disk Access
  onboarding.
- `spacerise` CLI: `scan`, `disks`, `rules`, `analyze`, `clean`, `remove`, `duplicates`,
  `large`, `old`, `history`, all with `--json`.
- Smart Clean rules for macOS, Windows and Linux with Safe / Review / Caution risk levels,
  plus Docker, trash and iOS simulator providers.
- Safety guard with a protected list, git awareness and change detection; trash by default,
  mandatory preview, dry run, typed confirmation for permanent deletion, local clean log.
