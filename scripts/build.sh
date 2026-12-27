#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release
cargo build --release -p penguinfx-mojo --features cli

mkdir -p dist/scripts/node-injector dist/payload
cp target/release/penguinfx-bridge dist/
cp target/release/penguinfx-mojo dist/
cp target/release/penguinfx-hexbody dist/
cp scripts/node-injector/injector.mjs dist/scripts/node-injector/
install -m 755 scripts/container-start.sh scripts/up.sh scripts/up.ps1 dist/scripts/
cp -r payload/. dist/payload/
cp scripts/notice.py dist/ 2>/dev/null || true

echo "artifacts in dist/"
