# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.7.0]

### Added

- Uninstalling an app that is open: Spacerise can ask it to quit and then go on. It is never forced,
  so the app can still ask you to save.
- Large files: the page says how old the scan it uses is, with a button to scan again.

### Changed

- Results of a search stay on screen after a clean, without what was removed.
- Duplicates shows 200 groups at a time, so long lists stay quick.
- Large files, old files and screenshots that changed after the search are skipped, and a folder that
  is no longer empty is never removed as empty.

### Fixed

- macOS: a downloaded app was reported as damaged and could not be opened. It now has a complete
  signature, checked before every release. macOS still asks you to allow it the first time (see the README).
- Sizes and times are never rounded to "1000 kB" or "1 min 60 s".
- "Free now" deletes only the very same file, never one that took its place or just looks like it.
- macOS: turning off a startup program that is not running at that moment now also stops it from
  starting again before you sign out.
- Protected folders and other settings are no longer lost when two Spacerise processes change them
  at the same time.
- If the settings file is damaged, Spacerise keeps no scan history, since you may have turned it
  off.
- Linux: turning a startup program back on also works when GNOME had turned it off, and a startup
  entry that is a link no longer changes the file it points to.
- `spacerise clean` says when a category such as Docker could not be checked (`errors` with
  `--json`), and exits with 1 if you asked for that category and there was nothing else to clean.
- `spacerise startup disable`, `enable` and `stop` accept `--json`.
- A wrong `--min-size` or `--type` exits with 2, as documented.
- Windows: `spacerise uninstall` no longer says that nothing was changed when its output is closed
  after the uninstaller started.
- Looking at a DLL directly in the extensions folder of VS Code or Cursor no longer crashes.
- Undo asks before it stops a scan or a search, and "Free now" warns about it.
- After "Find large files" without a scan, the Space map shows the scan that was made.
- Windows: the offer to remove what an uninstalled app left behind is still there when you come back
  to the page.
- Dates older than a month read correctly in both languages.
- "Undo a clean" in the quick actions always opens the list of cleans.
- Screen readers are told when long work starts and ends, and about errors. Spinners slow down when
  the system asks for less motion.
- Italian: missing translations in Memory and in the space map.
- Duplicates: right before removing a copy, Spacerise checks again that another identical one stays.
  If the other copy was deleted, changed or moved to the trash after the search, yours is kept, even
  with "Clean anyway".
- Stopping a scan or an analysis at the last moment could leave a list that no longer matched the
  engine.
- A second review could take the place of the one on screen.
- Linux: a DLL or driver that the trash renamed (`codec.dll.2`) is recognised and never deleted.
- Linux: a file seen through two mounts is no longer reported as its own duplicate.
- Linux: moving a link to the trash no longer hangs when its disk has no usable trash. The link is
  refused with a message.
- Linux: data of Flatpak apps in custom installations is no longer offered as leftovers.
- macOS: when Spotlight does not answer, no folder is offered as a leftover because of its bundle
  id.
- A clean stays undoable if the power goes just as it ends.
- Files whose names are not valid Unicode no longer break `--json`, the clean log or undo.
- Duplicates leaves out the trash: what is there is not a copy to keep.
- “Stop” pressed right after “Clean anyway”, while the items are still being checked, now stops the
  clean before it starts.
- Italian: the history names what was cleaned in the Trash, Docker and the simulators in Italian
  too.
- The question of “Clean anyway” no longer says that everything can be restored when the review
  holds permanent actions, such as emptying the trash.
- After “Free now”, Smart Clean no longer counts what was just deleted from the trash.
- Emptying a trash that takes no space can be confirmed like any other permanent action.
- Italian: errors of Docker and of the system tools, and the names of Windows disks, are translated
  too.
- The details of a system DLL no longer say that no program uses it.
- A CSV export always holds the folder it was asked for, also when another scan ends meanwhile.
- Windows: “Free now” and emptying the recycle bin leave no notes of deleted items behind.
- The space map can remove a link whose name ends in `.dll`: only the link goes.

## [0.6.0]

### Added

- Check your computer: one button on the Overview looks at junk, your applications, your folders and
  large files, duplicates in Downloads and old screenshots, one after the other. It can be stopped
  at any time, and what was found so far stays.
- Overview: how much is ready to free, with one step to the review; a bar that shows how much of the
  disk can be freed; and a tile for each area with its three biggest entries.
- What changed, in History: apps installed, updated or removed, apps that grew by 1 GB or more,
  programs that began to start by themselves, and the folders that grew since the scan before.
  There is no background service: changes are noticed when Spacerise lists your apps.
- Old screenshots, in Large & old files: on the Desktop, in Pictures and in Downloads.
- Free the space of a clean at once: right after it, or later in History, without opening the Trash.
  Only what that clean moved there is deleted, after a question; the rest of the Trash stays.
- Windows: when an app has been uninstalled, Spacerise looks for the data folders it left behind and
  offers to move them to the Recycle Bin.
- Automatic check, off unless you turn it on: the check starts when you open Spacerise.
- `spacerise changes`, `spacerise screenshots` and `spacerise purge`.

### Changed

- The scan history setting also covers the list of apps and startup programs.

### Fixed

- Windows: black console windows no longer flash when Spacerise asks a system tool something.
- Startup and Settings: a switch goes back to where it was when the change could not be made, and the
  reason stays on screen.

## [0.5.2]

### Changed

- Windows: "Uninstall" now starts the uninstaller of that app, or removes a Store app, after one
  confirmation. Before, it opened the list of all apps in Settings. The app leaves the list as soon
  as it is gone. `spacerise uninstall` does the same.
- Applications: apps that Windows does not allow removing say so.

### Fixed

- Windows: an app installed inside another one's folder (a game in its launcher's) was counted twice.

## [0.5.1]

### Added

- Applications: filters for apps that can be uninstalled and apps not used for six months.
- The sidebar marks pages where a scan or search is under way.

### Changed

- Pages open at once with what they last showed, then update, and keep their scroll position.
  Applications also keeps its search, order and filter.
- Applications says when a size is unknown instead of showing 0 B, and leaves out the last use on
  systems that do not tell it.

### Fixed

- Applications stayed empty when the system listed the same app twice, as Windows does with Store
  apps that were updated. Going back to it could leave the previous page on screen.
- A page that cannot be shown no longer blocks the others: it says so and can be tried again.

## [0.5.0]

### Added

- Undo a clean: Spacerise puts back what it moved to the trash, from the result of a clean, from
  History or with `spacerise undo [id]`. Nothing is ever replaced, and a partial undo can be
  finished later. On macOS it does not need Full Disk Access. Cleans made by earlier versions
  cannot be undone this way, because they did not note where the items went.
- `spacerise history` shows the id of each clean and what can still be put back; `--json` has `id`,
  `restorable` and, per item, `restored`.
- Applications: installed apps with size, data, version, last use and whether they are running.
- macOS: uninstall an app together with the data that is certainly its own, to the trash, after the
  usual preview. It can be undone like any clean.
- Windows and Linux: open the system's page for uninstalling an app.
- `spacerise apps` and `spacerise uninstall <name or id>` (`--keep-data`, `--dry-run`, `--yes`,
  `--list-files`).
- Overview shows how the free space of each disk changed over time.
- The space map can export a folder as CSV, three levels deep.
- Details of a DLL or driver: maker, product, version, processor, signature present or not, owner,
  and the programs near it that use it (`spacerise inspect`).
- Empty folders (`spacerise empty`), leaving out hidden folders, projects, repositories, databases and
  other trees whose empty folders are needed.
- A clean cut short by a quit, a crash or a power cut shows in History as interrupted and can be undone.
- Quick actions: find any page or action by typing.
- Cleaning rules for Slack, Discord, Teams, Spotify, VS Code, Cursor, logs of JetBrains IDEs and
  Android Studio, Zoom logs, Gradle daemon logs, Steam shaders, SquirrelTemp, Android emulator snapshots, AI
  models (Hugging Face, Ollama, LM Studio, PyTorch), and iPhone and iPad system updates.
- Browser caches on macOS and Linux as an item of their own; on Windows also Brave, Firefox, Opera,
  Vivaldi and every profile.
- Rule paths may use a wildcard for one folder in the middle.

### Changed

- iPhone and iPad backups are fully protected on Windows too, as they were on macOS.
- "Cleaned so far" in History leaves out what was put back.
- A scan or search started while a clean or an undo is running is refused; it used to stop the clean.

### Fixed

- "App caches" on macOS and Linux could offer, marked Safe, the local history of JetBrains IDEs and
  Android Studio and, on Linux, songs downloaded by Spotify, AI models and the Hugging Face sign-in
  token.
- App leftovers no longer offer the `Google` and `JetBrains` folders, which hold local history and
  scratch files of IDEs.
- After a power cut during a write, the next clean is no longer lost from the log.
- A damaged or hostile `Info.plist` can no longer crash Spacerise.

## [0.4.0]

### Added

- DLLs and drivers (`.dll`, `.ocx`, `.sys`, `.drv`, `.cpl`) are never cleaned, not even with
  Force: a folder that holds one at any depth is kept whole and reported as "to verify", with
  examples. A trash that holds one is not emptied. Docker and iOS simulators cannot be checked.
- DLLs and drivers are marked wherever they show up. In the app they cannot be selected; in the
  command line `analyze`, `clean` and `remove` list them under "To verify", and `large`, `old` and
  `duplicates` mark them and leave them out of what could be freed. `--json` has `toVerify`.
- The app can open the system trash, and Overview has a "Free up space" button that starts Smart
  Clean.
- `spacerise analyze -c node_module` suggests the closest rule names, and sizes accept a decimal
  comma (`--min-size 1,5GB`).

### Changed

- **Exit codes:** `clean` and `remove` now exit with 1 when an item failed, when nothing was
  cleaned, or when everything asked for was refused or missing (they used to exit with 0). A
  preview with something to clean and a cancelled confirmation still exit with 0, and wrong
  arguments with 2.
- `clean` and `remove` stop with exit code 1, changing nothing, when their output is closed before
  the clean starts (`| head`). Other commands end quietly with 0.
- The command line says "moved to the trash" instead of "freed" until space is really freed, names
  missing paths, and says how many items were left out when there is nothing to clean.
- `old`, `large`, `duplicates` and `analyze --root` report a missing folder as an error.
- The app keeps the results of Large & old files and Duplicates when you change page, and clears
  them after a clean. After a clean it says what was moved to the Trash and what was freed.
- "Stop now" only ends processes that certainly belong to the startup item: the same program file,
  and the same arguments for interpreters such as Python. Otherwise it says so and stops nothing.
- Every folder is inspected before the preview and again right before cleaning. Folders with a
  photo or music library, a keychain, a mounted disk or an unreadable folder inside are refused;
  cloud-only files inside need Force, and so do repositories nested in ignored folders.
- Items picked by hand and Review or Caution items are skipped when anything inside them changed
  after the preview (number of files, size or newest date), not only the folder itself.
- Permanent deletion and emptying the trash test every name right before removing it. A DLL, driver,
  library or keychain written meanwhile stays, with the folders above it, and the result says what
  was partly removed.
- Protected folders are saved as written. A folder protected through a link stays protected when
  the link changes, and so does the place it leads to.
- When a folder is kept because of a DLL, nothing inside it is offered by other rules, and other
  selected items inside it are refused too.
- Startup programs that may be running are shown as such, and the app says when one was turned off
  but not stopped.
- The preview shows sizes measured at that moment instead of those of the earlier analysis.

### Fixed

- A trailing slash on a link (`link/`) made permanent deletion reach the folder it points to.
- The trash is emptied before anything else, so items trashed by the same clean stay recoverable.
- An item inside a refused folder disappeared from the preview; it is now checked on its own.
- Code inside installed apps (`*.app`, `resources/app`) is no longer offered as `node_modules`
  or build folders.
- Windows: `~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.kube`, `~/.azure`, `~/.docker`, `~/.npmrc`,
  `~/.git-credentials` and similar files are protected as on the other systems.
- A temporary folder set to a disk, the home folder or another key folder no longer opens it to
  cleaning, and the temporary folder itself cannot be deleted.
- Startup: another program with the same file name (or another Python script) could be stopped
  in place of the item. On Linux, a service that was turned off can be turned on again.
- Protected folders written with `..`, a trailing slash, through a link or in another letter case
  are recognised as the same folder.
- Command line: control characters in file names are shown escaped, so a name cannot hide or fake
  lines, and a closed output (`| head`) no longer causes a crash message.
- macOS: special paths (`/.vol`, `/.nofollow`, `/.resolve`) could get past the protected list, and
  a DLL typed with letters the disk treats as equal (`driver.ſyſ`) was not recognised.
- A folder with a disk mounted inside is no longer described as the root of another disk.
- Windows: shortcuts in the Startup folder were read as command lines and cut at the first space.
- "Empty the trash (1 items)", and Italian texts missing for some reasons an item is refused.
- Linux: cleaning works when the home folder is in `/var/home` (Fedora Silverblue).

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
