#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CALX_BIN="${CALX_BIN:-$(command -v calx || true)}"
if [[ -z "$CALX_BIN" ]]; then
  echo "Set CALX_BIN or add calx to PATH." >&2
  exit 1
fi

OUT_DIR="$ROOT/artifacts/web"
mkdir -p "$OUT_DIR"

if command -v wasm-ld >/dev/null 2>&1 && clang --target=wasm32-unknown-unknown -c -x c /dev/null -o /dev/null 2>/dev/null; then
  "$CALX_BIN" build --target wasm32 --release -o "$OUT_DIR/gpx_web.wasm" "$ROOT/packages/gpx_platform_web/gpx_platform_web.calx"
elif command -v nix >/dev/null 2>&1; then
  nix shell nixpkgs#llvmPackages.clang-unwrapped nixpkgs#llvmPackages.lld --command \
    "$CALX_BIN" build --target wasm32 --release -o "$OUT_DIR/gpx_web.wasm" "$ROOT/packages/gpx_platform_web/gpx_platform_web.calx"
else
  echo "Need upstream LLVM clang (with wasm32 target) and lld/wasm-ld, or nix." >&2
  exit 1
fi

cp "$ROOT/packages/gpx_platform_web/js/"* "$OUT_DIR/"
cp "$ROOT/packages/gpx_renderer_wgpu/shaders/gpx.wgsl" "$OUT_DIR/gpx.wgsl.txt"
echo "Built WebAssembly bundle in $OUT_DIR (gpx_web.wasm: $(wc -c < "$OUT_DIR/gpx_web.wasm") bytes)"
