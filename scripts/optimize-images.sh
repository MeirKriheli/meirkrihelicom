#!/usr/bin/env bash
# Generate responsive WebP/JPEG variants for splash hero images and optimize
# the body background pattern. Requires ImageMagick 7 (`magick`).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SPLASH_DIR="$ROOT/static/img/splash"
WIDTHS=(640 960 1440)

if ! command -v magick >/dev/null 2>&1; then
  echo "error: ImageMagick 7 (magick) is required" >&2
  exit 1
fi

for src in "$SPLASH_DIR"/*.jpg; do
  base="$(basename "$src" .jpg)"
  # Skip generated width variants (for example welcome-960.jpg).
  if [[ "$base" =~ -[0-9]+$ ]]; then
    continue
  fi
  for width in "${WIDTHS[@]}"; do
    magick "$src" -resize "${width}x>" -quality 82 -strip \
      "$SPLASH_DIR/${base}-${width}.jpg"
    magick "$src" -resize "${width}x>" -quality 80 -strip \
      "$SPLASH_DIR/${base}-${width}.webp"
  done
done

magick "$ROOT/static/img/body_bg.png" -quality 80 -strip \
  "$ROOT/static/img/body_bg.webp"
