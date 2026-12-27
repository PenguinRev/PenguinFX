#!/usr/bin/env bash
# PenguinFX 一键启动：注入启动 QQ -> 自动识别 PID -> 更新配置 -> 启动 bridge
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

不带参数时自动查找 QQ 并一键完成注入启动；如果 QQ 已注入，则复用现有实例。

选项:
  --restart       若 QQ 正在运行，先关闭再重新注入启动
  --no-bridge     只处理 QQ，不启动 bridge
  -h, --help      显示本帮助

环境变量:
  QQ_BIN            指定 QQ 可执行文件路径（也可作为第一个参数）
  PFX_WAIT_SECONDS  等待注入 socket 的秒数，默认 90
  PFX_SHIM_SO       shim 路径覆盖
  PFX_HOOK_SO       hook 库覆盖（默认优先使用 sl.so）
  PFX_TRANS_SO      仅用于 core/trans 实验组合的 transport 路径
EOF
}

info() { printf '[up] %s\n' "$*"; }
warn() { printf '[up] %s\n' "$*" >&2; }
die() {
    printf '[up] 错误: %s\n' "$*" >&2
    exit 1
}

while (( $# )); do
    case "$1" in
        --restart) RESTART=1; shift ;;
        --no-bridge) START_BRIDGE=0; shift ;;
        -h|--help) usage; exit 0 ;;
        --) shift
            QQ_BIN_ARG=${1:-}
            (( $# )) && shift
            QQ_ARGS=("$@")
            break ;;
        -*) printf '未知选项: %s\n' "$1" >&2; usage; exit 2 ;;
        *) QQ_BIN_ARG="$1"; shift; QQ_ARGS=("$@"); break ;;
    esac
done

if [[ ! -f configs/bridge.env ]]; then
    cp configs/bridge.env.example configs/bridge.env
    info "已创建 configs/bridge.env，请按需修改 BRIDGE_TOKEN"
fi
ENV_PENGUINFX_HOOK_SO=${PENGUINFX_HOOK_SO:-}
ENV_PENGUINFX_TRANS_SO=${PENGUINFX_TRANS_SO:-}
# shellcheck disable=SC1091
set -a
. configs/bridge.env
set +a

BRIDGE_ADDR=${BRIDGE_ADDR:-127.0.0.1:8080}
BRIDGE_TOKEN=${BRIDGE_TOKEN:-}
if [[ $BRIDGE_TOKEN == "change-me" ]]; then
    warn "BRIDGE_TOKEN 仍为示例值，建议在 configs/bridge.env 中修改"
fi

pick_path() {
    local override=$1
    shift
    if [[ -n $override ]]; then
        printf '%s\n' "$override"
        return 0
    fi
    local c
    for c in "$@"; do
        if [[ -f $c ]]; then
            printf '%s\n' "$c"
            return 0
        fi
    done
    printf '%s\n' "$1"
}

# 默认使用 sl.so + shim（完整支持登录）；core/trans 是实验性替代路线，
# 需要显式设置 PFX_HOOK_SO=core 且 PFX_TRANS_SO=trans。
SHIM_SO=$(pick_path "${PFX_SHIM_SO:-}" \
    "$ROOT/dist/libpenguinfx_shim.so" "$ROOT/lib/libpenguinfx_shim.so")
HOOK_SO=""
if [[ -n ${PFX_HOOK_SO:-} ]]; then
    HOOK_SO=$PFX_HOOK_SO
elif [[ -n $ENV_PENGUINFX_HOOK_SO && -f $ENV_PENGUINFX_HOOK_SO ]]; then
    HOOK_SO=$ENV_PENGUINFX_HOOK_SO
elif [[ -n ${PENGUINFX_HOOK_SO:-} && -f ${PENGUINFX_HOOK_SO} ]]; then
    HOOK_SO=$PENGUINFX_HOOK_SO
elif [[ -f /opt/slhook/sl.so ]]; then
    HOOK_SO=/opt/slhook/sl.so
elif [[ -f $ROOT/vendor/sl.so ]]; then
    HOOK_SO=$ROOT/vendor/sl.so
fi
TRANS_SO=${PFX_TRANS_SO:-${ENV_PENGUINFX_TRANS_SO:-${PENGUINFX_TRANS_SO:-}}}
if [[ -n $TRANS_SO && $(basename -- "$HOOK_SO") == "sl.so" ]]; then
    warn "sl.so 自带传输，忽略 PENGUINFX_TRANS_SO（它只用于 core/trans 实验组合）"
    TRANS_SO=""
fi
if [[ -n $HOOK_SO && $HOOK_SO != /* ]]; then
    HOOK_SO="$ROOT/${HOOK_SO#./}"
fi
if [[ -n $TRANS_SO && $TRANS_SO != /* ]]; then
    TRANS_SO="$ROOT/${TRANS_SO#./}"
fi
RUNTIME_DIR="${SNOWLUMA_HOOK_RUNTIME_DIR:-${XDG_RUNTIME_DIR:-/tmp}/penguinfx-$(id -u)}"
if [[ $RUNTIME_DIR != /* ]]; then
    RUNTIME_DIR="$ROOT/${RUNTIME_DIR#./}"
fi

ensure_artifacts() {
    local missing=0
    [[ -f $SHIM_SO && -f $HOOK_SO && -x dist/penguinfx-bridge ]] || missing=1
    if [[ -n $TRANS_SO && ! -f $TRANS_SO ]]; then
        missing=1
    fi
    if (( !missing )); then
        return 0
    fi
    if [[ ! -x ./scripts/build.sh ]]; then
        die "构建产物不完整，且当前目录不是源码仓库（缺少 scripts/build.sh）"
    fi
    info "构建产物不完整，开始构建..."
    ./scripts/build.sh
    [[ -f $HOOK_SO ]] || die "hook 库不存在: $HOOK_SO（请设置 PENGUINFX_HOOK_SO）"
    [[ -z $TRANS_SO || -f $TRANS_SO ]] || die "trans 库不存在: $TRANS_SO"
}

qq_running_pids() {
    local pid _
    while read -r pid _; do
        [[ $pid =~ ^[0-9]+$ ]] || continue
        local exe base
        exe=$(readlink -f -- "/proc/$pid/exe" 2>/dev/null) || continue
        base=${exe##*/}
        base=${base,,}
        if [[ $base == qq || $base == linuxqq ]]; then
            printf '%s\n' "$pid"
        fi
    done < <(ps -u "$(id -u)" -o pid=,comm= 2>/dev/null)
}

find_qq_bin() {
    if [[ -n $QQ_BIN_ARG ]]; then
        [[ -x $QQ_BIN_ARG ]] || return 1
        printf '%s\n' "$QQ_BIN_ARG"
        return 0
    fi
    if [[ -n ${QQ_BIN:-} ]]; then
        [[ -x $QQ_BIN ]] || return 1
        printf '%s\n' "$QQ_BIN"
        return 0
    fi

    local pid exe f exec bin
    while read -r pid; do
        [[ -n $pid ]] || continue
        exe=$(readlink -f -- "/proc/$pid/exe" 2>/dev/null) || continue
        if [[ -x $exe ]]; then
            printf '%s\n' "$exe"
            return 0
        fi
    done < <(qq_running_pids)

    for f in /usr/share/applications/*qq*.desktop /usr/share/applications/*QQ*.desktop \
        "$HOME/.local/share/applications/"*qq*.desktop "$HOME/.local/share/applications/"*QQ*.desktop; do
        [[ -f $f ]] || continue
        exec=$(sed -n 's/^Exec=//p' "$f" | head -n1)
        [[ -n $exec ]] || continue
        bin=${exec%% *}
        bin=${bin#\"}
        bin=${bin%\"}
        if [[ -x $bin ]]; then
            printf '%s\n' "$bin"
            return 0
        fi
    done

    for bin in /opt/QQ/qq /opt/qq/qq /usr/bin/qq /usr/local/bin/qq "$HOME/QQ/qq"; do
        if [[ -x $bin ]]; then
            printf '%s\n' "$bin"
            return 0
        fi
    done

    if bin=$(command -v qq 2>/dev/null); then
        printf '%s\n' "$bin"
        return 0
    fi
    return 1
}

discover_sockets() {
    local dirs=("$RUNTIME_DIR" "/run/user/$(id -u)" "/tmp/snowluma-$(id -u)")
    [[ -n ${XDG_RUNTIME_DIR:-} ]] && dirs+=("$XDG_RUNTIME_DIR")

    local best_pid="" best_dir="" best_mtime=0 dir sock pid mtime
    for dir in "${dirs[@]}"; do
        [[ -d $dir ]] || continue
        for sock in "$dir"/mojo.*.control.sock; do
            [[ -e $sock ]] || continue
            pid=${sock##*/}
            pid=${pid#mojo.}
            pid=${pid%.control.sock}
            [[ $pid =~ ^[0-9]+$ ]] || continue
            kill -0 "$pid" 2>/dev/null || continue
            mtime=$(stat -c %Y -- "$sock" 2>/dev/null || echo 0)
            if (( mtime > best_mtime )); then
                best_mtime=$mtime
                best_pid=$pid
                best_dir=$dir
            fi
        done
    done
    if [[ -n $best_pid ]]; then
        printf '%s %s\n' "$best_pid" "$best_dir"
    fi
    return 0
}

cleanup_dead_sockets() {
    local sock pid
    for sock in "$RUNTIME_DIR"/mojo.*.control.sock "$RUNTIME_DIR"/mojo.*.recv.sock; do
        [[ -e $sock ]] || continue
        pid=${sock##*/}
        pid=${pid#mojo.}
        pid=${pid%%.*}
        kill -0 "$pid" 2>/dev/null || rm -f -- "$sock"
    done
}

launch_qq() {
    local bin=$1
    shift
    mkdir -p "$RUNTIME_DIR"
    chmod 700 "$RUNTIME_DIR"
    cleanup_dead_sockets

    export SNOWLUMA_HOOK_RUNTIME_DIR="$RUNTIME_DIR"
    export PENGUINFX_HOOK_SO="$HOOK_SO"
    if [[ -n $TRANS_SO ]]; then
        export PENGUINFX_TRANS_SO="$TRANS_SO"
    else
        unset PENGUINFX_TRANS_SO
    fi
    export LD_PRELOAD="${LD_PRELOAD:+$LD_PRELOAD:}$SHIM_SO"

    info "启动 QQ（已注入）: $bin"
    mkdir -p dist
    nohup "$bin" "$@" >dist/qq.log 2>&1 &
    disown 2>/dev/null || true
}

wait_for_socket() {
    local limit=${PFX_WAIT_SECONDS:-90}
    local deadline=$((SECONDS + limit))
    local found=""
    printf '[up] 等待注入 socket ' >&2
    while (( SECONDS < deadline )); do
        found=$(discover_sockets)
        if [[ -n $found ]]; then
            printf '\n' >&2
            printf '%s\n' "$found"
            return 0
        fi
        printf '.' >&2
        sleep 0.5
    done
    printf '\n' >&2
    return 1
}

write_config() {
    local pid=$1 dir=$2 mode tmp
    mode=$(stat -c '%a' configs/bridge.env)
    tmp=$(mktemp)
    awk -v pid="$pid" -v dir="$dir" '
        /^QQ_PID=/ {
            print "QQ_PID=" pid
            seen_pid = 1
            next
        }
        /^SNOWLUMA_HOOK_RUNTIME_DIR=/ {
            print "SNOWLUMA_HOOK_RUNTIME_DIR=" dir
            seen_dir = 1
            next
        }
        { print }
        END {
            if (!seen_pid) print "QQ_PID=" pid
            if (!seen_dir) print "SNOWLUMA_HOOK_RUNTIME_DIR=" dir
        }
    ' configs/bridge.env >"$tmp"
    chmod "$mode" "$tmp"
    mv -- "$tmp" configs/bridge.env
}

restart_qq() {
    local pids=() p alive _
    mapfile -t pids < <(qq_running_pids)
    if (( ${#pids[@]} )); then
        info "关闭正在运行的 QQ: ${pids[*]}"
        kill -TERM "${pids[@]}" 2>/dev/null || true
        for _ in {1..40}; do
            alive=0
            for p in "${pids[@]}"; do
                kill -0 "$p" 2>/dev/null && alive=1
            done
            (( alive )) || break
            sleep 0.25
        done
        for p in "${pids[@]}"; do
            if kill -0 "$p" 2>/dev/null; then
                kill -KILL "$p" 2>/dev/null || true
            fi
        done
        sleep 0.2
    fi
    cleanup_dead_sockets
}

bridge_base_url() {
    local host port
    [[ $BRIDGE_ADDR == *:* ]] || die "BRIDGE_ADDR 格式应为 host:port，当前为: $BRIDGE_ADDR"
    host=${BRIDGE_ADDR%:*}
    port=${BRIDGE_ADDR##*:}
    if [[ -z $host || $host == 0.0.0.0 || $host == "::" ]]; then
        host=127.0.0.1
    fi
    printf 'http://%s:%s' "$host" "$port"
}

bridge_up() {
    curl -fsS --max-time 2 "$(bridge_base_url)/health" >/dev/null 2>&1
}

stop_own_bridge() {
    local pidfile=dist/bridge.pid pid
    [[ -f $pidfile ]] || return 0
    pid=$(cat "$pidfile" 2>/dev/null || true)
    if [[ $pid =~ ^[0-9]+$ ]] && kill -0 "$pid" 2>/dev/null; then
        info "停止旧的 bridge (PID $pid)"
        kill -TERM "$pid" 2>/dev/null || true
        local _
        for _ in {1..40}; do
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.1
        done
        if kill -0 "$pid" 2>/dev/null; then
            kill -KILL "$pid" 2>/dev/null || true
        fi
        for _ in {1..40}; do
            bridge_up || break
            sleep 0.1
        done
    fi
    rm -f -- "$pidfile"
}

start_bridge() {
    info "启动 bridge: $(bridge_base_url)"
    mkdir -p dist
    nohup ./scripts/run-bridge.sh >>dist/bridge.log 2>&1 &
    echo $! >dist/bridge.pid
    disown 2>/dev/null || true
    local _ up=0
    for _ in {1..80}; do
        if bridge_up; then
            up=1
            break
        fi
        sleep 0.25
    done
    (( up ))
}

main() {
    [[ -n $HOOK_SO ]] || die "找不到 sl.so；请设置 PENGUINFX_HOOK_SO（例如 /opt/slhook/sl.so 或 vendor/sl.so）"
    info "Hook: $HOOK_SO"
    if [[ -n $TRANS_SO ]]; then
        info "Transport: $TRANS_SO"
    fi
    ensure_artifacts
    [[ -f $SHIM_SO ]] || die "缺少 shim: $SHIM_SO"
    [[ -f $HOOK_SO ]] || die "缺少 hook 库: $HOOK_SO"
    if [[ -n $TRANS_SO && ! -f $TRANS_SO ]]; then
        die "缺少 trans 库: $TRANS_SO"
    fi
    if (( START_BRIDGE )); then
        command -v curl >/dev/null 2>&1 || die "需要 curl 用于健康检查"
    fi

    local qq_bin
    qq_bin=$(find_qq_bin || true)
    [[ -n $qq_bin ]] || die "未找到 QQ。请使用 ./scripts/up.sh /path/to/qq 指定路径"
    info "QQ: $qq_bin"

    mkdir -p "$RUNTIME_DIR"
    chmod 700 "$RUNTIME_DIR"

    local found=""
    if (( RESTART )); then
        restart_qq
        if (( ${#QQ_ARGS[@]} )); then
            launch_qq "$qq_bin" "${QQ_ARGS[@]}"
        else
            launch_qq "$qq_bin"
        fi
        found=$(wait_for_socket) || die "等待注入 socket 超时（${PFX_WAIT_SECONDS:-90}s），请查看 dist/qq.log 与 /tmp/pfx-core-*.log"
    else
        found=$(discover_sockets)
        if [[ -n $found ]]; then
            info "检测到已注入的 QQ，复用现有实例"
        else
            local running=()
            mapfile -t running < <(qq_running_pids)
            if (( ${#running[@]} )); then
                die "QQ 正在运行 (${running[*]})，注入需要重启。请退出 QQ 后重试，或使用 --restart"
            fi
            if (( ${#QQ_ARGS[@]} )); then
                launch_qq "$qq_bin" "${QQ_ARGS[@]}"
            else
                launch_qq "$qq_bin"
            fi
            found=$(wait_for_socket) || die "等待注入 socket 超时（${PFX_WAIT_SECONDS:-90}s），请查看 dist/qq.log 与 /tmp/pfx-core-*.log"
        fi
    fi

    local pid dir old_pid
    pid=${found%% *}
    dir=${found#* }
    [[ $pid =~ ^[0-9]+$ ]] || die "无法从 socket 解析 QQ PID: $found"
    [[ -n $dir ]] || die "无法确定运行时目录"

    old_pid=$(sed -n 's/^QQ_PID=//p' configs/bridge.env | head -n1 || true)
    old_pid=${old_pid//[[:space:]]/}

    write_config "$pid" "$dir"
    export QQ_PID="$pid"
    export SNOWLUMA_HOOK_RUNTIME_DIR="$dir"

    info "QQ PID: $pid"
    info "运行时目录: $dir"
    info "配置已更新: configs/bridge.env"

    if (( START_BRIDGE )); then
        if bridge_up; then
            if [[ $old_pid != "$pid" && -f dist/bridge.pid ]]; then
                stop_own_bridge
                start_bridge || die "bridge 启动失败，请查看 dist/bridge.log"
                info "bridge 已重启: $(bridge_base_url)"
            elif [[ $old_pid != "$pid" ]]; then
                warn "bridge 已在运行且不是本脚本启动的；QQ_PID 已变化，请手动重启 bridge"
            else
                info "bridge 已在运行: $(bridge_base_url)"
            fi
        else
            start_bridge || die "bridge 启动失败，请查看 dist/bridge.log"
            info "bridge 已启动: $(bridge_base_url)"
        fi

        local args=(-s --max-time 4 -X POST "$(bridge_base_url)/api/get_login_info"
            -H 'Content-Type: application/json' -d '{}')
        [[ -n $BRIDGE_TOKEN ]] && args+=(-H "Authorization: Bearer $BRIDGE_TOKEN")
        local login
        login=$(curl "${args[@]}" 2>/dev/null || true)
        if [[ -n $login ]]; then
            info "登录信息: $login"
        else
            info "暂未获取登录信息；若 QQ 尚未登录，请先完成登录"
        fi
    fi

    printf '\n[up] 完成\n'
    printf '  QQ PID : %s\n' "$pid"
    printf '  配置   : %s\n' "$ROOT/configs/bridge.env"
    if (( START_BRIDGE )); then
        printf '  bridge : %s\n' "$(bridge_base_url)"
    fi
    if (( START_BRIDGE )); then
        printf '  日志   : dist/qq.log, dist/bridge.log\n'
    else
        printf '  日志   : dist/qq.log\n'
    fi
}

main "$@"
