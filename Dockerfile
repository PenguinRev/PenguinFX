# syntax=docker/dockerfile:1.7
#
# PenguinFX 容器镜像。
#
# QQ 安装包在构建期按固定 URL 拉取（见 docker/qq-manifest.json），腾讯的二进制
# 只出现在构建产物里。QQ_SHA256 默认必填，取哈希时用 QQ_ALLOW_UNPINNED=1 临时放行。
#
# 构建：
#   docker build -t penguinfx:1.2.0 \
#     --build-arg QQ_URL="$(jq -r .pinned.arch.amd64.url docker/qq-manifest.json)" \
#     --build-arg QQ_SHA256="$(jq -r .pinned.arch.amd64.sha256 docker/qq-manifest.json)" .

ARG RUST_IMAGE=rust:1-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim

# ------------------------------------------------------------------ build ---
FROM ${RUST_IMAGE} AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --workspace \
 && cargo build --release -p penguinfx-mojo --features cli

# ------------------------------------------------------------------ fetch ---
FROM ${RUNTIME_IMAGE} AS fetch
ARG QQ_URL
ARG QQ_SHA256=""
ARG QQ_ALLOW_UNPINNED=0
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/*
COPY docker/fetch-qq.sh /usr/local/bin/fetch-qq
RUN chmod +x /usr/local/bin/fetch-qq
WORKDIR /pkg
RUN --mount=type=cache,target=/var/cache/qq \
    QQ_URL="$QQ_URL" QQ_SHA256="$QQ_SHA256" QQ_ALLOW_UNPINNED="$QQ_ALLOW_UNPINNED" \
    /usr/local/bin/fetch-qq

# ---------------------------------------------------------------- runtime ---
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
RUN apt-get install -y /tmp/qq.deb \
 && rm -f /tmp/qq.deb \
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
