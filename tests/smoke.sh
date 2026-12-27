#!/usr/bin/env bash
# usage: smoke.sh <qq-pid> [bridge-addr]
set -euo pipefail
PID=${1:?qq pid}
ADDR=${2:-127.0.0.1:8080}
TOKEN=${BRIDGE_TOKEN:-test}

echo "[1] mojo hello"
./dist/penguinfx-mojo "$PID" hello --timeout 6

echo "[2] bridge health"
curl -s "http://$ADDR/health" -H "Authorization: Bearer $TOKEN"
echo

echo "[3] login info"
curl -s -X POST "http://$ADDR/api/get_login_info" \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" -d '{}'
echo

echo "[4] hexbody"
./dist/penguinfx-hexbody 3196373166 smoke | head -c 64
echo
