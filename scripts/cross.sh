#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Linux-only project: cross builds stay within Linux targets.
TARGETS=("${@:-x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu}")
for t in ${TARGETS[*]}; do
  echo "==> $t"
  if command -v cross >/dev/null 2>&1; then
    cross build --release --workspace --target "$t"
  else
    cargo build --release --workspace --target "$t"
  fi
done
