#!/usr/bin/env bash
# PenguinFX 一键启动：找到 QQ -> 官方注入器注入 -> 等待 socket -> 写配置 -> 起 bridge
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

RESTART=0
START_BRIDGE=1
QQ_BIN_ARG=""
QQ_ARGS=()

usage() {
    cat <<'EOF'
用法: ./scripts/up.sh [选项] [QQ 可执行文件] [QQ 参数...]

选项:
  --restart       若 QQ 正在运行，先关闭再重新启动并注入
  --no-bridge     只处理 QQ，不启动 bridge
  -h, --help      显示帮助

环境变量:
  QQ_PID              指定目标 QQ 主进程
  QQ_BIN              指定 QQ 可执行文件
  PFX_WAIT_SECONDS    等待注入 socket 的秒数，默认 30
  PFX_PAYLOAD_DIR     payload 目录，默认 ./payload
  PFX_NODE_BIN        node 可执行文件，默认 node
  PFX_INJECTOR_JS     injector.mjs 路径，默认 ./scripts/node-injector/injector.mjs
EOF
}

info() { printf '[up] %s\n' "$*"; }
warn() { printf '[up] %s\n' "$*" >&2; }
die() { printf '[up] 错误: %s\n' "$*" >&2; exit 1; }

while (( $# )); do
    case "$1" in
        --restart) RESTART=1; shift ;;
        --no-bridge) START_BRIDGE=0; shift ;;
        -h|--help) usage; exit 0 ;;
        --) shift; QQ_BIN_ARG=${1:-}; (( $# )) && shift; QQ_ARGS=("$@"); break ;;
        -*) printf '未知选项: %s\n' "$1" >&2; usage; exit 2 ;;
        *) QQ_BIN_ARG="$1"; shift; QQ_ARGS=("$@"); break ;;
    esac
done

[[ -f configs/bridge.env ]] || cp configs/bridge.env.example configs/bridge.env
set -a
# shellcheck disable=SC1091
. configs/bridge.env
set +a

BRIDGE_ADDR=${BRIDGE_ADDR:-127.0.0.1:8080}
BRIDGE_TOKEN=${BRIDGE_TOKEN:-}
PAYLOAD_DIR=${PFX_PAYLOAD_DIR:-$ROOT/payload}
NODE_BIN=${PFX_NODE_BIN:-node}
INJECTOR_JS=${PFX_INJECTOR_JS:-$ROOT/scripts/node-injector/injector.mjs}
RUNTIME_DIR=${SNOWLUMA_HOOK_RUNTIME_DIR:-/tmp/snowluma-$(id -u)}

case "$(uname -m)" in
    x86_64|amd64) PLATFORM_DIR=linux-x64; STEM=snowluma-linux-x64 ;;
    aarch64|arm64) PLATFORM_DIR=linux-arm64; STEM=snowluma-linux-arm64 ;;
    *) die "不支持的架构: $(uname -m)" ;;
esac
ADDON="$PAYLOAD_DIR/$PLATFORM_DIR/$STEM.node"
PAYLOAD_LIB="$PAYLOAD_DIR/$PLATFORM_DIR/$STEM.so"
[[ -f $ADDON ]] || die "缺少 addon: $ADDON"
[[ -f $PAYLOAD_LIB ]] || die "缺少 payload: $PAYLOAD_LIB"
command -v "$NODE_BIN" >/dev/null 2>&1 || die "找不到 node（可用 PFX_NODE_BIN 指定）"

qq_pids() {
    local pid exe base
    while read -r pid; do
        [[ -n $pid ]] || continue
        exe=$(readlink -f -- "/proc/$pid/exe" 2>/dev/null) || continue
        base=${exe##*/}; base=${base,,}
        [[ $base == qq || $base == linuxqq ]] && printf '%s\n' "$pid"
    done < <(ps -u "$(id -u)" -o pid= 2>/dev/null)
}

find_qq_bin() {
    [[ -n $QQ_BIN_ARG && -x $QQ_BIN_ARG ]] && { printf '%s\n' "$QQ_BIN_ARG"; return 0; }
    [[ -n ${QQ_BIN:-} && -x $QQ_BIN ]] && { printf '%s\n' "$QQ_BIN"; return 0; }
    local pid exe
    for pid in $(qq_pids); do
        exe=$(readlink -f -- "/proc/$pid/exe" 2>/dev/null) || continue
        [[ -x $exe ]] && { printf '%s\n' "$exe"; return 0; }
    done
    local bin
    for bin in /opt/QQ/qq /opt/qq/qq /usr/bin/qq /usr/local/bin/qq "$HOME/QQ/qq"; do
        [[ -x $bin ]] && { printf '%s\n' "$bin"; return 0; }
    done
    command -v qq 2>/dev/null || return 1
}

discover_socket() {
    local sock pid mtime best_pid="" best_mtime=0
    for sock in "$RUNTIME_DIR"/mojo.*.control.sock; do
        [[ -e $sock ]] || continue
        pid=${sock##*/}; pid=${pid#mojo.}; pid=${pid%.control.sock}
        [[ $pid =~ ^[0-9]+$ ]] || continue
        kill -0 "$pid" 2>/dev/null || continue
        mtime=$(stat -c %Y -- "$sock" 2>/dev/null || echo 0)
        if (( mtime > best_mtime )); then best_mtime=$mtime; best_pid=$pid; fi
    done
    [[ -n $best_pid ]] && printf '%s\n' "$best_pid"
}

inject_pid() {
    local pid=$1 out
    info "注入 PID $pid"
    out=$("$NODE_BIN" "$INJECTOR_JS" inject "$pid" "$PAYLOAD_LIB" "$ADDON")
    printf '%s\n' "$out" | sed 's/^/[inject] /'
    printf '%s' "$out" | grep -q '"ok":true' || die "注入失败: $out"
}

restart_qq() {
    local pids=() p _
    mapfile -t pids < <(qq_pids)
    (( ${#pids[@]} )) || return 0
    info "关闭正在运行的 QQ: ${pids[*]}"
    kill -TERM "${pids[@]}" 2>/dev/null || true
    for _ in {1..40}; do
        local alive=0
        for p in "${pids[@]}"; do kill -0 "$p" 2>/dev/null && alive=1; done
        (( alive )) || break
        sleep 0.25
    done
    for p in "${pids[@]}"; do kill -0 "$p" 2>/dev/null && kill -KILL "$p" 2>/dev/null || true; done
}

bridge_url() {
    local host=${BRIDGE_ADDR%:*} port=${BRIDGE_ADDR##*:}
    [[ -z $host || $host == 0.0.0.0 || $host == "::" ]] && host=127.0.0.1
    printf 'http://%s:%s' "$host" "$port"
}

bridge_up() { curl -fsS --max-time 2 "$(bridge_url)/health" >/dev/null 2>&1; }

start_bridge() {
    info "启动 bridge: $(bridge_url)"
    mkdir -p dist
    nohup ./scripts/run-bridge.sh >>dist/bridge.log 2>&1 &
    echo $! >dist/bridge.pid
    disown 2>/dev/null || true
    local _ up=0
    for _ in {1..80}; do bridge_up && { up=1; break; }; sleep 0.25; done
    (( up )) || die "bridge 启动失败，见 dist/bridge.log"
}

write_config() {
    local pid=$1 dir=$2 mode tmp
    mode=$(stat -c '%a' configs/bridge.env)
    tmp=$(mktemp)
    awk -v pid="$pid" -v dir="$dir" '
        /^QQ_PID=/ { print "QQ_PID=" pid; seen_pid=1; next }
        /^SNOWLUMA_HOOK_RUNTIME_DIR=/ { print "SNOWLUMA_HOOK_RUNTIME_DIR=" dir; seen_dir=1; next }
        { print }
        END {
            if (!seen_pid) print "QQ_PID=" pid
            if (!seen_dir) print "SNOWLUMA_HOOK_RUNTIME_DIR=" dir
        }' configs/bridge.env >"$tmp"
    chmod "$mode" "$tmp"
    mv -- "$tmp" configs/bridge.env
}

mkdir -p "$RUNTIME_DIR"; chmod 700 "$RUNTIME_DIR"

if (( RESTART )); then
    restart_qq
fi

pid=$(discover_socket || true)
if [[ -n $pid ]]; then
    info "检测到已注入的 QQ，复用 PID $pid"
else
    if [[ -z ${QQ_PID:-} ]]; then
        mapfile -t running < <(qq_pids)
        if (( ${#running[@]} )); then
            pid=${running[0]}
        else
            qq_bin=$(find_qq_bin || true)
            [[ -n $qq_bin ]] || die "未找到 QQ，请用 ./scripts/up.sh /path/to/qq 指定"
            info "启动 QQ: $qq_bin"
            mkdir -p dist
            SNOWLUMA_HOOK_RUNTIME_DIR="$RUNTIME_DIR" nohup "$qq_bin" "${QQ_ARGS[@]}" >dist/qq.log 2>&1 &
            disown 2>/dev/null || true
            for _ in {1..80}; do
                pid=$(qq_pids | head -n1 || true)
                [[ -n $pid ]] && break
                sleep 0.25
            done
            [[ -n $pid ]] || die "QQ 启动后未找到进程，见 dist/qq.log"
        fi
    else
        pid=$QQ_PID
    fi
    inject_pid "$pid"
    info "等待注入 socket ..."
    deadline=$((SECONDS + ${PFX_WAIT_SECONDS:-30}))
    while (( SECONDS < deadline )); do
        found=$(discover_socket || true)
        [[ -n $found ]] && break
        sleep 0.5
    done
    [[ -n ${found:-} ]] || die "等待 socket 超时，见 dist/qq.log"
    pid=$found
fi

write_config "$pid" "$RUNTIME_DIR"
export QQ_PID="$pid" SNOWLUMA_HOOK_RUNTIME_DIR="$RUNTIME_DIR"
info "QQ PID: $pid"
info "运行时目录: $RUNTIME_DIR"

if (( START_BRIDGE )); then
    bridge_up && info "bridge 已在运行: $(bridge_url)" || start_bridge
    curl -s --max-time 4 -X POST "$(bridge_url)/api/get_login_info" \
        -H 'Content-Type: application/json' \
        ${BRIDGE_TOKEN:+-H "Authorization: Bearer $BRIDGE_TOKEN"} -d '{}' || true
    printf '\n'
fi

printf '[up] 完成\n  QQ PID : %s\n  配置   : %s\n' "$pid" "$ROOT/configs/bridge.env"
(( START_BRIDGE )) && printf '  bridge : %s\n' "$(bridge_url)"
