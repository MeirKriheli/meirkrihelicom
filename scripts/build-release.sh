#!/usr/bin/env bash
# Build the release binary in a container with an older glibc so it also runs
# on older servers (e.g. Ubuntu 22.04 / glibc 2.35).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${1:-$ROOT/dist}"
IMAGE="${BUILD_IMAGE:-rust:1.94-slim-bullseye}"
CARGO_VOLUME="${CARGO_VOLUME:-meirkriheli-cargo}"
TARGET_VOLUME="${TARGET_VOLUME:-meirkriheli-target}"

mkdir -p "$OUT_DIR"

docker run --rm \
  -v "$ROOT":/src -w /src \
  -v "$CARGO_VOLUME":/usr/local/cargo/registry \
  -v "$TARGET_VOLUME":/src/target \
  -v "$OUT_DIR":/out \
  "$IMAGE" \
  sh -c 'cargo build --release --locked &&
         cp target/release/meirkrihelicom /out/'

echo "Built $OUT_DIR/meirkrihelicom"
