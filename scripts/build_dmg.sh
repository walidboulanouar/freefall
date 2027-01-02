#!/bin/sh
# Build Freefall for Apple silicon Macs running macOS 14+.
# Usage: scripts/build_dmg.sh [--check]
# Requires Swift 6, Python 3.11+, and network access for pinned dependencies.
# Set FREEFALL_SIGN_ID for Developer ID signing. Otherwise sign ad hoc.
# For notarization set FREEFALL_NOTARY_PROFILE or all three of
# FREEFALL_NOTARY_KEY, FREEFALL_NOTARY_KEY_ID and FREEFALL_NOTARY_ISSUER.
# FREEFALL_DMG_WORK and FREEFALL_DMG_DIST override build/dmg and dist.
# Outputs: Freefall.dmg and SHA256SUMS. --check runs check_dmg.sh before publication.
set -eu
unset CDPATH
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=${FREEFALL_DMG_WORK:-"$ROOT/build/dmg"}
DIST=${FREEFALL_DMG_DIST:-"$ROOT/dist"}
HELPER="$ROOT/scripts/dmg_brain.py"
CHECK=0
for arg in "$@"; do
  case "$arg" in
    --check) CHECK=1 ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) printf 'Unknown option: %s (see --help)\n' "$arg" >&2; exit 2 ;;
  esac
done

step() { printf '\n==> %s\n' "$1"; }
fail() { printf 'Error: %s\n' "$1" >&2; exit 1; }
START=$(date +%s)
[ "$(uname -s)" = Darwin ] || fail "Build on macOS."
[ "$(uname -m)" = arm64 ] || fail "Build on an Apple silicon Mac."
command -v swift >/dev/null 2>&1 || fail "Install Swift with xcode-select --install."
[ -f "$HELPER" ] || fail "Missing $HELPER"
[ -x "$ROOT/app/scripts/bundle.sh" ] || fail "Missing executable app/scripts/bundle.sh"
if [ "$CHECK" = 1 ]; then
  [ -x "$ROOT/scripts/check_dmg.sh" ] || fail "Missing executable scripts/check_dmg.sh"
fi

pick_python() {
  for name in "$ROOT/.venv/bin/python" python3.14 python3.13 python3.12 python3.11 python3; do
    p=$(command -v "$name") || continue
    if "$p" -c 'import sys; sys.exit(sys.version_info < (3, 11))' 2>/dev/null; then
      printf '%s\n' "$p"
      return 0
    fi
  done
  return 1
}
HOST_PY=$(pick_python) || fail "Install Python 3.11+ on the build machine."
brain() { "$HOST_PY" "$HELPER" "$@"; }
plan() { brain plan --field "$1"; }
MODE=$(plan mode)
WHY=$(plan why)
