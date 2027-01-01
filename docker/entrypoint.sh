#!/usr/bin/env bash
# 容器入口：虚拟显示 → 会话总线 → 可选 VNC（首次扫码用）→ QQ → bridge 守护。
#
# 扫码只在第一次需要：登录态落在 /home/qq，挂卷之后重启容器直接复用。
set -u

log() { printf '[entrypoint] %s\n' "$*"; }

DISPLAY_NUM=${DISPLAY:-:99}
export DISPLAY="$DISPLAY_NUM"

# ---------------------------------------------------------------- Xvfb -----
Xvfb "$DISPLAY_NUM" -screen 0 "${XVFB_GEOMETRY:-1280x800x24}" -nolisten tcp &
xvfb_pid=$!

for _ in $(seq 1 50); do
    xdpyinfo -display "$DISPLAY_NUM" >/dev/null 2>&1 && break
    sleep 0.2
done
if ! xdpyinfo -display "$DISPLAY_NUM" >/dev/null 2>&1; then
    log "Xvfb 未能启动，检查 $DISPLAY_NUM 是否被占用"
    exit 1
fi
log "Xvfb 就绪 $DISPLAY_NUM (pid $xvfb_pid)"

# ------------------------------------------------------------ session bus --
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    eval "$(dbus-launch --sh-syntax)"
    export DBUS_SESSION_BUS_ADDRESS DBUS_SESSION_BUS_PID
fi

# ------------------------------------------------------------------ VNC ----
# 首次登录要扫码，容器里靠 Xvfb 提供画面，再通过 VNC 露出来。
# 登录态持久化之后可以把 PFX_VNC 设为 0 关掉。
if [ "${PFX_VNC:-1}" = "1" ]; then
    if x11vnc -display "$DISPLAY_NUM" -rfbport "${PFX_VNC_PORT:-5900}" \
               -forever -shared -nopw -noxdamage -quiet -bg \
               -o /tmp/x11vnc.log; then
        log "VNC 监听 ${PFX_VNC_PORT:-5900}，连上去扫码登录"
    else
        log "x11vnc 启动失败，见 /tmp/x11vnc.log"
    fi
fi

# ------------------------------------------------------------------- QQ ----
QQ_BIN=${QQ_BIN:-/opt/QQ/qq}
if [ ! -x "$QQ_BIN" ]; then
    log "找不到 $QQ_BIN"
    exit 1
fi

# 容器内 Electron 沙箱依赖 user namespace，这里以 --no-sandbox 启动；Xvfb 下走软件渲染。
QQ_ARGS=${QQ_ARGS-"--no-sandbox --disable-gpu"}
# shellcheck disable=SC2086
"$QQ_BIN" $QQ_ARGS &
log "QQ 启动 (pid $!)"

# container-start.sh 负责等 QQ、填 QQ_PID、前台守护 bridge。
exec /app/pfx/scripts/container-start.sh
