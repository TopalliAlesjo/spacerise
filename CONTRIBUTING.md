# Contributing to Spacerise

Thanks for helping! The most useful contribution is often the smallest: **a new cleaning
rule** for a cache you know is safe to remove.

## Adding a cleaning rule

Rules live in [`core/rules/`](core/rules):

| File | Used on |
|---|---|
| `common.toml` | every OS |
| `macos.toml` | macOS |
| `linux.toml` | Linux |
| `windows.toml` | Windows |

A rule is **data only**: it says where to look and how risky deleting is. Rules can never
run commands, and unknown fields are rejected.

### 1. Pick the kind of rule

**A known location**: a cache folder, or every entry inside one.

```toml
[[rule]]
id = "macos.example-app-cache"          # <file>.<short-name>, lowercase and dashes
name = "Example App cache"
description = "Thumbnails cached by Example App. It recreates them when needed."
category = "system-cache"                # see the list below
risk = "safe"                            # safe | review | caution
paths = ["{cache}/com.example.app"]      # must start with a variable
```

Use `*` in the **last** path segment to offer each matching entry as a separate item, and
`exclude` to leave some out:

```toml
paths = ["{library}/Logs/*"]
exclude = ["DiagnosticReports"]
min_age_days = 7                         # only items not modified for a week
```

One folder in the middle may be a wildcard instead, for apps with a folder per version or
profile. It cannot be the first folder, and the last segment must then be an exact name:

```toml
paths = ["{localappdata}/Example/User Data/Profile */Cache"]
```

**A folder inside projects**, found by name next to a marker file:

```toml
[[rule]]
id = "common.elm-stuff"
name = "Elm build cache (elm-stuff)"
description = "Created by the Elm compiler. `elm make` recreates it."
category = "dev-artifacts"
risk = "safe"
dir_name = "elm-stuff"
markers = ["elm.json"]                   # at least one must exist next to the folder
min_age_days = 14
```

`inside_markers` works the same way for files that must exist inside the folder
(for example `pyvenv.cfg` inside `.venv`).

### 2. Variables

| Variable | macOS | Linux | Windows |
|---|---|---|---|
| `{home}` | `~` | `~` | `%USERPROFILE%` |
| `{cache}` | `~/Library/Caches` | `$XDG_CACHE_HOME` or `~/.cache` | `%LOCALAPPDATA%` |
| `{config}` | `~/Library/Application Support` | `$XDG_CONFIG_HOME` or `~/.config` | `%APPDATA%` |
| `{data}` | `~/Library/Application Support` | `$XDG_DATA_HOME` or `~/.local/share` | `%APPDATA%` |
| `{data_local}` | `~/Library/Application Support` | `$XDG_DATA_HOME` or `~/.local/share` | `%LOCALAPPDATA%` |
| `{state}` | — | `$XDG_STATE_HOME` or `~/.local/state` | — |
| `{library}` | `~/Library` | — | — |
| `{localappdata}` | — | — | `%LOCALAPPDATA%` |
| `{appdata}` | — | — | `%APPDATA%` |
| `{downloads}` | `~/Downloads` | XDG download folder | `%USERPROFILE%\Downloads` |
| `{temp}` | per-user temp folder | `/tmp` | `%TEMP%` |

A rule whose variable does not exist on the current OS is skipped.

### 3. Categories and risk

Categories: `system-cache`, `dev-artifacts`, `package-cache`, `docker`, `logs`, `downloads`,
`leftovers`, `trash`.

- **safe**: the owner recreates it automatically and nothing personal is lost. It is
  pre-selected, so be sure.
- **review**: usually fine, but it costs something: a long rebuild, a big download, or
  packages installed by hand.
- **caution**: data may be lost, or the action cannot be undone. It is never pre-selected.

When in doubt, choose the higher risk. Write the description for a non-expert: say what it
is and what happens after it is deleted.

### 4. Check it

```bash
cargo test -p spacerise-core rules        # validates every bundled rule file
cargo run -p spacerise -- rules           # lists the rules for your OS
cargo run -p spacerise -- clean --category <your-rule-id> --dry-run
```

The safety guard still applies to every rule: a rule cannot reach system folders, other
users' files, credentials or tracked git files, whatever path it names.

You can also try rules without rebuilding: put a `.toml` file in the folder printed by
`spacerise rules --paths`.

### 5. Translate it

The app is in English and Italian. Add your rule's Italian name, description and note to
[`app/src/lib/i18n/rules.it.ts`](app/src/lib/i18n/rules.it.ts); `cargo test -p spacerise-core
rules` fails until it is there. If Italian is not your language, say so in the pull request
and a maintainer will add it.

## Translating the interface

Interface texts are written in English in the code, inside `t("…")`; the Italian texts are in
[`app/src/lib/i18n/it.ts`](app/src/lib/i18n/it.ts), keyed by the English text. After changing
a text, run `npm run check:i18n` in `app/`: it lists the texts that have no translation. The
command line stays in English.

## Code contributions

- Format and lint: `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`.
- Tests: `cargo test --workspace`. Tests must only use temporary folders, never real files.
- Frontend: `cd app && npm run check`. `npm run dev:mock` runs the UI with fake data.
- No `unwrap()` or `expect()` in production code. Errors use `thiserror` in `core` and
  `anyhow` in the binaries.
- Anything that deletes must go through `SafetyGuard` and `CleanPlan`. Please don't add
  another path to deletion.
- Write down ambiguous choices in [DECISIONS.md](DECISIONS.md).
- Keep dependencies few and well maintained.

## Privacy is a hard rule

Spacerise must stay 100% offline. Pull requests that add network access, telemetry,
analytics or update checks will not be merged.

## Reporting security problems

See [SECURITY.md](SECURITY.md).
