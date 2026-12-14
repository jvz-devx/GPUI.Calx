#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
find packages native/src native/include native/shaders calx.toml -type f | LC_ALL=C sort | xargs shasum -a 256 | shasum -a 256 | awk '{print $1}'
