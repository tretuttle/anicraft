#!/usr/bin/env bash
# Takes the user guide's screenshots (docs/guide/images, ADR 0069): the desktop app at its fixed
# window size (1600 × 940) with the sample creative's banners (scripts/guide-banner.json), one `--open` state per picture, scaled down
# to 1100 px across. Run it after a change that alters what a picture shows, look at every PNG,
# and commit them. The pictures are original work (ATTRIBUTION.md).
#
#   scripts/guide-shots.sh            # all of them
#   scripts/guide-shots.sh library    # only the ones whose name contains "library"
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
OUT="docs/guide/images"
WIDTH=1100
ONLY="${1:-}"

cargo build -p anicraft --bin anicraft -p anicraft-cli --bin anicraft-cli
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
APP="$TARGET_DIR/debug/anicraft"
[[ -x "$APP" || -x "$APP.exe" ]] || { echo "error: $APP was not built" >&2; exit 1; }

# picture name, then the --open state ("-" for the window as it starts)
SHOTS=(
  "workspace -"
  "document-tabs tabs"
  "start-screen start"
  "library library"
  "onion-skin timelinepolish"
  "motion-editor motion"
  "test-movie testmovieinside"
  "publish-settings publish"
  "preferences prefs"
  "audio-to-keyframes audiokeys"
  "lip-sync lipsynced"
  "data-chart datachart"
  "data-table datatable"
)
mkdir -p "$OUT"
# A copy of the sample opened on its Billboard, whose button slides in.
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
"$TARGET_DIR/debug/anicraft-cli" new --out "$WORK/blank.anicraft" >/dev/null
"$TARGET_DIR/debug/anicraft-cli" run "$WORK/blank.anicraft" scripts/guide-banner.json --save "$WORK/takeover.anicraft" >/dev/null
# The Motion Editor moves the mark across the banner, so there the headline makes room.
mkdir "$WORK/motion"
echo '[{"cmd": "layer.select", "params": {"index": 2}}, {"cmd": "layer.delete", "params": {}}]' >"$WORK/clear.json"
"$TARGET_DIR/debug/anicraft-cli" run "$WORK/takeover.anicraft" "$WORK/clear.json" --save "$WORK/motion/takeover.anicraft" >/dev/null
# The studio runs in a browser, so its pictures show what a browser offers.
export ANICRAFT_SHOW_AS_WEB=1
for row in "${SHOTS[@]}"; do
  read -r name state <<<"$row"
  [[ -z "$ONLY" || "$name" == *"$ONLY"* ]] || continue
  args=(--screenshot "$OUT/$name.png" --shot-width "$WIDTH" --lang en)
  [[ "$state" == "-" ]] || args+=(--open "$state")
  doc="$WORK/takeover.anicraft"
  [[ "$state" != "motion" ]] || doc="$WORK/motion/takeover.anicraft"
  "$APP" "$doc" "${args[@]}"
done
echo "Pictures in $OUT: look at each one before committing."
