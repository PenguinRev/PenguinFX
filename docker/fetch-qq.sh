#!/usr/bin/env bash
# 拉取 QQ 安装包并按清单校验。
#
# 环境变量：
#   QQ_URL             必填，固定版本的直链
#   QQ_SHA256          期望的 sha256；为空时由 QQ_ALLOW_UNPINNED 决定是否继续
#   QQ_ALLOW_UNPINNED  1 表示接受未固定校验和的下载（仅用于首次取哈希）
#   QQ_FILE            输出路径，默认 /pkg/qq.deb
set -euo pipefail

: "${QQ_URL:?fetch-qq: QQ_URL 未设置}"

out=${QQ_FILE:-/pkg/qq.deb}
mkdir -p "$(dirname "$out")"

echo "fetch-qq: GET $QQ_URL"
curl -fL --retry 3 --retry-delay 2 --connect-timeout 15 \
     --proto '=https' --tlsv1.2 -o "$out" "$QQ_URL"

got=$(sha256sum "$out" | cut -d' ' -f1)
size=$(stat -c %s "$out")

if [[ -n ${QQ_SHA256:-} ]]; then
    if [[ $got != "$QQ_SHA256" ]]; then
        printf 'fetch-qq: sha256 不匹配\n  期望 %s\n  实际 %s\n' "$QQ_SHA256" "$got" >&2
        exit 1
    fi
    printf 'fetch-qq: 校验通过 %s (%s 字节)\n' "$got" "$size"
else
    printf 'fetch-qq: 未固定校验和，实际 sha256=%s (%s 字节)\n' "$got" "$size"
    if [[ ${QQ_ALLOW_UNPINNED:-0} != 1 ]]; then
        printf 'fetch-qq: 请把上面的 sha256 写进 docker/qq-manifest.json，或显式传 QQ_ALLOW_UNPINNED=1\n' >&2
        exit 1
    fi
fi
