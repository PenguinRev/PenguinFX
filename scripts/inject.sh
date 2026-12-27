#!/usr/bin/env bash
set -euo pipefail
SHIM=${SHIM:-./dist/libpenguinfx_shim.so}
QQ=${1:?qq binary}
shift
LD_PRELOAD="$SHIM" "$QQ" "$@"
