#!/usr/bin/env bash
# Make the share image, app/public/og.png (1200 x 630), from the HTML card
# scripts/og-card.html with headless Chrome, as www's scripts/make-og.mjs does.
# Re-runnable from the repository's root (it overwrites the image):
#
#   bash scripts/make-og.sh
#
# CHROME names another Chrome binary (macOS's by default). The card reads the
# lotus and the fonts from app/public by relative paths: no network.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
out="$root/app/public/og.png"

"$chrome" \
  --headless=new \
  --disable-gpu \
  --hide-scrollbars \
  --force-device-scale-factor=1 \
  --window-size=1200,630 \
  --screenshot="$out" \
  "file://$root/scripts/og-card.html"

file "$out"
