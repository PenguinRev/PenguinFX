#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -f configs/bridge.env ]; then
  set -a; . configs/bridge.env; set +a
fi
exec ./dist/penguinfx-bridge
