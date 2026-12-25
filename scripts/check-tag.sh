#!/usr/bin/env bash
# Stops a release run whose tag was deleted or moved to another commit: what it built must not end
# up in the release of that one. Needs GH_TOKEN; the rest is set by GitHub Actions.
set -euo pipefail
now=$(gh api "repos/$GITHUB_REPOSITORY/commits/tags/$GITHUB_REF_NAME" --jq .sha) || now="nothing"
if [[ "$now" != "$GITHUB_SHA" ]]; then
  echo "::error::$GITHUB_REF_NAME points to $now, not to $GITHUB_SHA that this run builds"
  exit 1
fi
