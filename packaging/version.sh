#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
grep -E '^version = ' "$ROOT/calx.toml" | head -n 1 | sed -E 's/version = "([^"]+)"/\1/'
