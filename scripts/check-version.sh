#!/usr/bin/env bash
# Checks that every manifest carries the same version. Usage: scripts/check-version.sh 0.2.0
set -euo pipefail
want="${1:?usage: check-version.sh <version>}"
cd "$(dirname "$0")/.."

cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tauri_version=$(sed -n 's/^  "version": "\(.*\)",/\1/p' app/src-tauri/tauri.conf.json | head -1)
npm_version=$(sed -n 's/^  "version": "\(.*\)",/\1/p' app/package.json | head -1)

status=0
for pair in "Cargo.toml:$cargo_version" "tauri.conf.json:$tauri_version" "package.json:$npm_version"; do
  file="${pair%%:*}"
  found="${pair#*:}"
  if [[ "$found" != "$want" ]]; then
    echo "error: $file has version '$found', expected '$want'" >&2
    status=1
  fi
done
[[ $status -eq 0 ]] && echo "All versions are $want."
exit $status
