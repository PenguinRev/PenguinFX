#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release
make -C crates/penguinfx-hook
mkdir -p dist
cp target/release/libpenguinfx_shim.so dist/
cp target/release/penguinfx-mojo dist/
cp target/release/penguinfx-hexbody dist/
cp target/release/penguinfx-bridge dist/
echo "artifacts in dist/"
