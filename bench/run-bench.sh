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
cd "$ROOT"
"$CALX_BIN" run --release bench/headless_bench.calx
