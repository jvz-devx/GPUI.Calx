#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CALX_BIN="${CALX_BIN:-}"
if [[ -z "$CALX_BIN" ]]; then
  if command -v calx >/dev/null 2>&1; then
    CALX_BIN="$(command -v calx)"
  else
    echo "Set CALX_BIN or add calx to PATH." >&2
    exit 1
  fi
fi

echo "== Verifying workspace version and source hash =="
VERSION="$("$ROOT/packaging/version.sh")"
HASH="$("$ROOT/packaging/source-hash.sh")"
echo "version=$VERSION source_hash=$HASH"

echo "== Checking package manifests and license files =="
for f in LICENSE THIRD_PARTY_NOTICES.md SECURITY.md tools/linebreakgen/LICENSE.unicode native/wgpu/licenses/LICENSE.MIT native/wgpu/licenses/LICENSE.APACHE native/wgpu/licenses/LICENSE.webgpu-headers; do
  [[ -f "$ROOT/$f" ]] || { echo "Missing required notice/license file: $f" >&2; exit 1; }
done

for pkg in \
  gpx gpx_cross_native gpx_platform_headless gpx_platform_mac gpx_renderer_wgpu \
  gpx_platform_linux gpx_platform_windows gpx_platform_web \
  gpx_components gpx_kit gpx_desktop gpx_devtools gpx_testing gpx_lint; do
  [[ -f "$ROOT/packages/$pkg/calx.toml" ]] || { echo "Missing packages/$pkg/calx.toml" >&2; exit 1; }
  [[ -f "$ROOT/api/$pkg.txt" ]] || { echo "Missing API snapshot api/$pkg.txt" >&2; exit 1; }
done

echo "== Checking API snapshots =="
(cd "$ROOT" && "$CALX_BIN" run tools/api_tool/api_export.calx -- --check)

echo "== Building & testing starter template (templates/gpx-app) =="
(cd "$ROOT/templates/gpx-app" && "$CALX_BIN" test main.calx && "$CALX_BIN" run main.calx)

echo "== Building & testing external consumer (packaging/consumer) =="
(cd "$ROOT/packaging/consumer" && "$CALX_BIN" test main.calx && "$CALX_BIN" run main.calx)

echo "== Checking wasm32 target for gpx_platform_web =="
(cd "$ROOT" && "$CALX_BIN" check --target wasm32 packages/gpx_platform_web/gpx_platform_web.calx)

echo "verify-packages: OK"
