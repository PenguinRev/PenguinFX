#!/usr/bin/env bash
# Container-side supervisor: wait for QQ, then run the bridge in the foreground.
#
# Injection itself is owned by the bridge (adopt-or-inject on startup), so this
# script only has to make sure QQ exists and the environment is exported.
set -u

RUNTIME_DIR=${SNOWLUMA_HOOK_RUNTIME_DIR:-/app/hook}
BRIDGE=${PFX_BRIDGE_BIN:-/app/pfx/penguinfx-bridge}

pid=""
for _ in $(seq 1 90); do
    pid=$(pgrep -x qq | head -n1 || true)
    [ -n "$pid" ] && break
    sleep 1
done
[ -n "$pid" ] || { echo "[supervisor] qq did not start"; exit 1; }

export QQ_PID="$pid"
export SNOWLUMA_HOOK_RUNTIME_DIR="$RUNTIME_DIR"
export PFX_NODE_BIN=${PFX_NODE_BIN:-/usr/local/bin/node}
export PFX_PAYLOAD_DIR=${PFX_PAYLOAD_DIR:-/app/pfx/payload}
export PFX_INJECTOR_JS=${PFX_INJECTOR_JS:-/app/pfx/scripts/node-injector/injector.mjs}
export BRIDGE_ADDR=${BRIDGE_ADDR:-0.0.0.0:8080}

mkdir -p "$RUNTIME_DIR"
echo "[supervisor] qq pid=$pid runtime=$RUNTIME_DIR"
while true; do
    "$BRIDGE"
    echo "[supervisor] bridge exited, restarting in 2s"
    sleep 2
done
