#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RS_DIR="$ROOT/native/gpx_cross_rs"
OUT_LIB_DIR="$ROOT/artifacts/native"
PKG_DIR="$ROOT/packages/gpx_cross_native"

if [[ -n "${UNIFFI_BINDGEN_CALX:-}" ]]; then
  BINDGEN="$UNIFFI_BINDGEN_CALX"
elif command -v uniffi-bindgen-calx >/dev/null 2>&1; then
  BINDGEN="$(command -v uniffi-bindgen-calx)"
elif [[ -x "$HOME/Developer/personal/uniffi-bindgen-calx/target/release/uniffi-bindgen-calx" ]]; then
  BINDGEN="$HOME/Developer/personal/uniffi-bindgen-calx/target/release/uniffi-bindgen-calx"
elif [[ -x "$HOME/Developer/personal/uniffi-bindgen-calx/target/debug/uniffi-bindgen-calx" ]]; then
  BINDGEN="$HOME/Developer/personal/uniffi-bindgen-calx/target/debug/uniffi-bindgen-calx"
else
  BINDGEN=""
fi

mkdir -p "$OUT_LIB_DIR"

echo "==> Building Rust cross-platform native engine (wgpu + cosmic-text + winit + accesskit + arboard)..."
cargo build --manifest-path "$RS_DIR/Cargo.toml" --release

UNAME="$(uname -s)"
if [[ "$UNAME" == "Darwin" ]]; then
  SRC_LIB="$RS_DIR/target/release/libgpx_cross_native.dylib"
  DST_LIB="$OUT_LIB_DIR/libgpx_cross_native.dylib"
  cp "$SRC_LIB" "$DST_LIB"
  install_name_tool -id "@rpath/libgpx_cross_native.dylib" "$DST_LIB"
elif [[ "$UNAME" == "Linux" ]]; then
  SRC_LIB="$RS_DIR/target/release/libgpx_cross_native.so"
  DST_LIB="$OUT_LIB_DIR/libgpx_cross_native.so"
  cp "$SRC_LIB" "$DST_LIB"
else
  SRC_LIB="$RS_DIR/target/release/gpx_cross_native.dll"
  DST_LIB="$OUT_LIB_DIR/gpx_cross_native.dll"
  cp "$SRC_LIB" "$DST_LIB"
fi

if [[ -n "$BINDGEN" && -x "$BINDGEN" ]]; then
  echo "==> Regenerating UniFFI Calx bindings via $BINDGEN..."
  "$BINDGEN" generate --out-dir "$PKG_DIR" --lib-dir "$OUT_LIB_DIR" "$DST_LIB"
  cat > "$PKG_DIR/calx.toml" <<TOML
[package]
name = "gpx_cross_native"
version = "0.1.0"
description = "UniFFI-generated Calx bindings for GPUI.Calx cross-platform Rust engine"

[c.macos]
sources = ["gpx_cross_native_ffi.c"]
flags = ["-Wno-unused-function", "-Wno-unused-parameter", "-Wl,-rpath,artifacts/native", "-Wl,-rpath,@executable_path/native", "-Wl,-rpath,@loader_path/../../artifacts/native"]
library_path = ["../../artifacts/native"]
libraries = ["gpx_cross_native"]

[c.linux]
sources = ["gpx_cross_native_ffi.c"]
flags = ["-Wno-unused-function", "-Wno-unused-parameter", "-Wl,-rpath,\$ORIGIN/../../artifacts/native", "-Wl,-rpath,artifacts/native"]
library_path = ["../../artifacts/native"]
libraries = ["gpx_cross_native"]

[c.windows]
sources = ["gpx_cross_native_ffi.c"]
library_path = ["../../artifacts/native"]
libraries = ["gpx_cross_native"]
TOML
else
  echo "==> Skipping UniFFI binding regeneration (set UNIFFI_BINDGEN_CALX or install uniffi-bindgen-calx on PATH to regenerate)."
fi

echo "==> Built $DST_LIB"
