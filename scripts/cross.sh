#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Supported targets: linux x64/arm64 (injection itself is done by the Node host).
TARGETS=("${@:-x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu}")
for t in ${TARGETS[*]}; do
  echo "==> $t"
  if command -v cross >/dev/null 2>&1; then
    cross build --release --workspace --target "$t"
  else
    cargo build --release --workspace --target "$t"
  fi
done
