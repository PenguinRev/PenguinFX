# syntax=docker/dockerfile:1.7
#
# PenguinFX 容器镜像。
#
# QQ 安装包在构建期按固定 URL 拉取，地址与校验和取自 docker/qq-manifest.json，
# 按目标架构自动选择，腾讯的二进制只出现在构建产物里。
#
# 构建：
#   docker build -t penguinfx:<tag> .
#
# 换镜像源或临时取哈希时用 --build-arg QQ_URL= / QQ_SHA256= 覆盖，
# QQ_ALLOW_UNPINNED=1 放行未固定校验和的下载。

ARG RUST_IMAGE=rust:1-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim

# build
FROM ${RUST_IMAGE} AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --workspace \
 && cargo build --release -p penguinfx-mojo --features cli

# fetch
FROM ${RUNTIME_IMAGE} AS fetch
ARG TARGETARCH
ARG QQ_URL=""
ARG QQ_SHA256=""
ARG QQ_ALLOW_UNPINNED=0
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl jq \
 && rm -rf /var/lib/apt/lists/*
COPY docker/fetch-qq.sh /usr/local/bin/fetch-qq
COPY docker/qq-manifest.json /pkg/qq-manifest.json
RUN chmod +x /usr/local/bin/fetch-qq
WORKDIR /pkg
# 没显式传参时按目标架构从清单里取，多架构构建不用逐个传。
RUN --mount=type=cache,target=/var/cache/qq \
    QQ_URL="${QQ_URL:-$(jq -r --arg a "$TARGETARCH" '.pinned.arch[$a].url // empty' /pkg/qq-manifest.json)}" \
    QQ_SHA256="${QQ_SHA256:-$(jq -r --arg a "$TARGETARCH" '.pinned.arch[$a].sha256 // empty' /pkg/qq-manifest.json)}" \
    QQ_ALLOW_UNPINNED="$QQ_ALLOW_UNPINNED" \
    /usr/local/bin/fetch-qq

# runtime
FROM ${RUNTIME_IMAGE}
ENV DEBIAN_FRONTEND=noninteractive \
    DISPLAY=:99 \
    LANG=C.UTF-8 \
    PFX_BRIDGE_BIN=/app/pfx/dist/penguinfx-bridge \
    PFX_PAYLOAD_DIR=/app/pfx/payload \
    PFX_INJECTOR_JS=/app/pfx/scripts/node-injector/injector.mjs \
    PFX_NODE_BIN=/usr/bin/node \
    SNOWLUMA_HOOK_RUNTIME_DIR=/app/hook

# xvfb/x11vnc 供首次扫码，dbus 是 Electron 的硬依赖，nodejs 是注入器宿主。
RUN apt-get update && apt-get install -y --no-install-recommends \
        xvfb x11vnc x11-utils dbus dbus-x11 nodejs \
        libnss3 libgbm1 libasound2 libxss1 libxtst6 libxdamage1 libxrandr2 \
        libxkbcommon0 libatk1.0-0 libatk-bridge2.0-0 libcups2 libdrm2 libgtk-3-0 \
        fonts-noto-cjk fontconfig procps ca-certificates curl tini \
 && rm -rf /var/lib/apt/lists/*

COPY --from=fetch /pkg/qq.deb /tmp/qq.deb
# 上一步把包列表删掉了，这里重新拉一次，否则 deb 的依赖解析不到。
RUN apt-get update \
 && apt-get install -y /tmp/qq.deb \
 && rm -f /tmp/qq.deb \
 && rm -rf /var/lib/apt/lists/* \
 && test -x /opt/QQ/qq

RUN useradd -m -u 1000 -s /bin/bash qq

WORKDIR /app/pfx
COPY --from=build \
     /src/target/release/penguinfx-bridge \
     /src/target/release/penguinfx-hexbody \
     /src/target/release/penguinfx-mojo \
     ./dist/
COPY payload ./payload
COPY scripts ./scripts
COPY configs ./configs
COPY compat ./compat
COPY docs ./docs
COPY README.md LICENSE ./
COPY docker/entrypoint.sh ./scripts/docker-entrypoint.sh
RUN chmod +x ./dist/* ./scripts/*.sh \
 && mkdir -p /app/hook \
 && chown -R qq:qq /app/pfx /app/hook

# QQ 与 bridge 必须同用户，注入才有权限。
USER qq
EXPOSE 8080 5900
ENTRYPOINT ["/usr/bin/tini", "--", "/app/pfx/scripts/docker-entrypoint.sh"]
