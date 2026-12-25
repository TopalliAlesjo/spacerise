#!/usr/bin/env bash
# Renders the Homebrew, winget and Scoop manifests for a release, writes SHA256SUMS.txt and
# copies the installers under stable names (for ".../releases/latest/download/<name>" links).
#
# Usage: packaging/render.sh <version> <owner/repo> <assets-dir> <out-dir>
set -euo pipefail
version="${1:?version}"
repo="${2:?owner/repo}"
assets="${3:?assets dir}"
out="${4:?out dir}"
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"

sha() {
  if command -v sha256sum > /dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# Finds the asset matching the first of several globs that matches; prints its file name.
# Several patterns make it robust to small naming differences between tauri-action versions
# (x64 / x86_64 / amd64). The stable-name copies this script uploads are never picked.
find_one() {
  local pattern file
  for pattern in "$@"; do
    for file in "$assets"/$pattern; do
      [[ -f "$file" ]] || continue
      case "$(basename "$file")" in
        Spacerise_macos_* | Spacerise_windows_* | Spacerise_linux_*) continue ;;
      esac
      basename "$file"
      return 0
    done
  done
  echo "error: no release asset matches: $*" >&2
  exit 1
}

DMG_ARM=$(find_one "*_aarch64.dmg" "*aarch64*.dmg" "*arm64*.dmg")
DMG_INTEL=$(find_one "*_x64.dmg" "*x86_64*.dmg" "*x64*.dmg")
MSI=$(find_one "*_x64_*.msi" "*x64*.msi" "*.msi")
SETUP=$(find_one "*_x64-setup.exe" "*setup*.exe")
APPIMAGE=$(find_one "*_amd64.AppImage" "*x86_64*.AppImage" "*.AppImage")
DEB=$(find_one "*_amd64.deb" "*.deb")
CLI_MAC_ARM=$(find_one "spacerise-cli-$version-aarch64-apple-darwin.tar.gz")
CLI_MAC_INTEL=$(find_one "spacerise-cli-$version-x86_64-apple-darwin.tar.gz")
CLI_LINUX_X64=$(find_one "spacerise-cli-$version-x86_64-unknown-linux-gnu.tar.gz")
CLI_WIN_X64=$(find_one "spacerise-cli-$version-x86_64-pc-windows-msvc.zip")

# KEY=VALUE pairs (a plain array keeps the script compatible with macOS's bash 3.2).
vars=(
  "VERSION=$version"
  "REPO=$repo"
  "OWNER=${repo%%/*}"
  "DMG_ARM=$DMG_ARM" "SHA_DMG_ARM=$(sha "$assets/$DMG_ARM")"
  "DMG_INTEL=$DMG_INTEL" "SHA_DMG_INTEL=$(sha "$assets/$DMG_INTEL")"
  "MSI=$MSI" "SHA_MSI=$(sha "$assets/$MSI")"
  "CLI_MAC_ARM=$CLI_MAC_ARM" "SHA_CLI_MAC_ARM=$(sha "$assets/$CLI_MAC_ARM")"
  "CLI_MAC_INTEL=$CLI_MAC_INTEL" "SHA_CLI_MAC_INTEL=$(sha "$assets/$CLI_MAC_INTEL")"
  "CLI_LINUX_X64=$CLI_LINUX_X64" "SHA_CLI_LINUX_X64=$(sha "$assets/$CLI_LINUX_X64")"
  "CLI_WIN_X64=$CLI_WIN_X64" "SHA_CLI_WIN_X64=$(sha "$assets/$CLI_WIN_X64")"
)

render() {
  local template="$1" target="$2" text pair
  text="$(cat "$template")"
  for pair in "${vars[@]}"; do
    text="${text//@${pair%%=*}@/${pair#*=}}"
  done
  if grep -qE '@[A-Z_]+@' <<< "$text"; then
    echo "error: unreplaced placeholder in $template" >&2
    exit 1
  fi
  printf '%s\n' "$text" > "$target"
}

render "$here/homebrew/spacerise.rb.in" "$out/spacerise.rb"
render "$here/homebrew/spacerise-cli.rb.in" "$out/spacerise-cli.rb"
render "$here/scoop/spacerise.json.in" "$out/spacerise.json"
for file in "$here"/winget/*.yaml.in; do
  render "$file" "$out/$(basename "${file%.in}")"
done

# Stable names, so the README can link to ".../releases/latest/download/<name>".
cp "$assets/$DMG_ARM" "$out/Spacerise_macos_aarch64.dmg"
cp "$assets/$DMG_INTEL" "$out/Spacerise_macos_x64.dmg"
cp "$assets/$MSI" "$out/Spacerise_windows_x64.msi"
cp "$assets/$SETUP" "$out/Spacerise_windows_x64-setup.exe"
cp "$assets/$APPIMAGE" "$out/Spacerise_linux_amd64.AppImage"
cp "$assets/$DEB" "$out/Spacerise_linux_amd64.deb"

# Checksums of every installer and archive, under both names. On a rerun the assets already hold
# files made by this script: those are left out, so that no line is stale or repeated.
{
  for file in "$assets"/*; do
    name="$(basename "$file")"
    [[ -f "$file" && ! -e "$out/$name" && "$name" != SHA256SUMS.txt ]] || continue
    printf '%s  %s\n' "$(sha "$file")" "$name"
  done
  for file in "$out"/Spacerise_*; do
    printf '%s  %s\n' "$(sha "$file")" "$(basename "$file")"
  done
} > "$out/SHA256SUMS.txt"

echo "Rendered manifests in $out:"
ls -1 "$out"
