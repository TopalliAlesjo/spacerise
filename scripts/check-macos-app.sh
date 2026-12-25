#!/usr/bin/env bash
# Checks that a built macOS app has a complete signature. Without one, macOS calls a downloaded
# copy damaged and refuses to open it.
#
# Usage: scripts/check-macos-app.sh <app-or-dmg> <arm64|x86_64> [adhoc|developer-id]
set -euo pipefail
input="${1:?app or dmg}"
arch="${2:?arm64 or x86_64}"
mode="${3:-adhoc}"

fail() {
  echo "error: $input: $*" >&2
  exit 1
}

[[ "$mode" == adhoc || "$mode" == developer-id ]] || fail "unknown mode $mode"
[[ -e "$input" ]] || fail "not found"

app="$input"
if [[ "$input" == *.dmg ]]; then
  mount="$(mktemp -d)"
  trap 'hdiutil detach -quiet "$mount" || true; rmdir "$mount" || true' EXIT
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$input"
  app="$mount/Spacerise.app"
fi

codesign --verify --deep --strict --verbose=2 "$app" || fail "the signature is not valid"
info="$(codesign -dvv "$app" 2>&1)"
grep -q '^Identifier=dev\.spacerise\.desktop$' <<< "$info" || fail "wrong identifier"
grep -q '^Info\.plist entries=' <<< "$info" || fail "Info.plist is not part of the signature"
grep -q '^Sealed Resources version=' <<< "$info" || fail "the resources are not sealed"
entitlements="$(codesign -d --entitlements - --xml "$app" 2> /dev/null)"
grep -q 'com\.apple\.security\.automation\.apple-events' <<< "$entitlements" \
  || fail "the entitlement to ask apps to quit is missing"

executable="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")"
archs="$(lipo -archs "$app/Contents/MacOS/$executable")"
[[ "$archs" == "$arch" ]] || fail "built for $archs, not $arch"

# Gatekeeper only accepts notarized apps, so an ad-hoc signature is not assessed.
if [[ "$mode" == developer-id ]]; then
  grep -q '^Authority=Developer ID Application' <<< "$info" || fail "no Developer ID signature"
  xcrun stapler validate "$app" || fail "not notarized"
  spctl --assess --type execute --verbose "$app" || fail "refused by Gatekeeper"
fi

echo "OK: $input ($arch, $mode)"
