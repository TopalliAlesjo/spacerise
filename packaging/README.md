# Releasing and package managers

## Making a release

1. Bump the version in `Cargo.toml` (workspace), `app/package.json` and
   `app/src-tauri/tauri.conf.json`; update `CHANGELOG.md`.
2. Check: `scripts/check-version.sh 0.2.0`.
3. Commit, then tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
4. The **Release** workflow builds everything and attaches it to a **draft** release:
   - app: `.dmg` for Apple Silicon and Intel, `.msi` and `-setup.exe` for Windows,
     `.AppImage`, `.deb` and `.rpm` for Linux;
   - CLI: archives for macOS (arm64, x64), Linux (x64, arm64) and Windows (x64);
   - rendered manifests: `spacerise.rb` (cask), `spacerise-cli.rb` (formula),
     `Spacerise.Spacerise*.yaml` (winget), `spacerise.json` (Scoop);
   - `SHA256SUMS.txt` and copies under stable names for `releases/latest/download/` links.
5. Review the draft, then publish it.

## Publishing the manifests

Nothing is pushed to other repositories automatically.

- **Homebrew**: copy `spacerise.rb` to `Casks/` and `spacerise-cli.rb` to `Formula/` in
  your tap repository `TopalliAlesjo/homebrew-tap`. Users run `brew install --cask TopalliAlesjo/tap/spacerise`.
  The official `homebrew/cask` repository does not accept unsigned apps, hence the own tap.
- **winget**: submit the three YAML files to
  [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under
  `manifests/s/Spacerise/Spacerise/<version>/` (for example with `wingetcreate submit`).
- **Scoop**: copy `spacerise.json` to `bucket/` in your bucket repository `TopalliAlesjo/scoop-bucket`.
  The manifest has `checkver`/`autoupdate`, so Scoop's tooling can update it later.

## Code signing (optional)

Without signing, macOS Gatekeeper and Windows SmartScreen warn on first launch.

- **macOS**: add the secrets `APPLE_CERTIFICATE` (base64 `.p12`), `APPLE_CERTIFICATE_PASSWORD`,
  `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (app-specific password) and
  `APPLE_TEAM_ID`. The workflow then signs and notarizes the app.
- **Windows**: see the Tauri guide on
  [Windows code signing](https://v2.tauri.app/distribute/sign/windows/).

## Rendering locally

```bash
packaging/render.sh 0.2.0 TopalliAlesjo/spacerise <folder-with-release-assets> dist
```
