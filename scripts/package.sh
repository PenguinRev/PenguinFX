#!/usr/bin/env bash
# Assemble a deployable bundle.
#
# Two shapes:
#   --platform <id>  native bundle: binaries, payload, scripts, configs, docs,
#                    plus the files needed to build the image locally
#   --docker         docker-deploy bundle: only what pulling the image needs
#
# The native bundle builds an image from its own prebuilt binaries, so it ships
# docker/Dockerfile.bundle as Dockerfile. Windows bundles carry no docker files.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

TARGET=""
PLATFORM=""
BIN_DIR=""
OUT_DIR="$ROOT"
DOCKER_ONLY=0
TAG=""

IMAGE_REPO="ghcr.io/penguinrev/penguinfx"

usage() {
    cat <<'EOF'
用法: ./scripts/package.sh [--platform <id>] [--target <triple>] [--bin-dir <dir>] [--out <dir>]
      ./scripts/package.sh --docker --tag <tag> [--out <dir>]

  --platform  linux-x64 | linux-arm64 | win32-x64
  --target    cargo target triple（用于推导 platform 与 bin 目录）
  --bin-dir   直接指定二进制目录
  --docker    生成 docker-deploy.tar.gz，只含拉取镜像所需内容
  --tag       镜像 tag，--docker 必填，例如 v1.3.0
  --out       输出目录，默认仓库根目录
EOF
}

die() { printf 'package: %s\n' "$*" >&2; exit 1; }

copy() { cp -f "$1" "$2"; }
copy_x() { cp -f "$1" "$2"; chmod 755 "$2"; }

# pack <name> <expected path>...
pack() {
    local name=$1
    shift
    local tarball="$OUT_DIR/$name.tar.gz"
    local path

    mkdir -p "$OUT_DIR"
    tar -czf "$tarball" -C "$STAGE" "$name"
    tar -tzf "$tarball" >"$STAGE/tar-list.txt"

    for path in "$@"; do
        grep -qx "$name/$path" "$STAGE/tar-list.txt" || die "incomplete package: missing $path"
    done

    # Keep tests and sources out of the bundle.
    if grep -qE "^$name/(tests|src|crates)/" "$STAGE/tar-list.txt"; then
        die "package contains sources"
    fi

    if command -v sha256sum >/dev/null 2>&1; then
        ( cd "$OUT_DIR" && sha256sum "$name.tar.gz" >"$name.tar.gz.sha256" )
    else
        ( cd "$OUT_DIR" && shasum -a 256 "$name.tar.gz" >"$name.tar.gz.sha256" )
    fi

    printf 'package: %s\n' "$tarball"
    printf 'sha256 : %s\n' "$(cut -d' ' -f1 "$OUT_DIR/$name.tar.gz.sha256")"
}

while (( $# )); do
    case "$1" in
        --platform) PLATFORM=${2:?missing platform}; shift 2 ;;
        --platform=*) PLATFORM=${1#*=}; shift ;;
        --target) TARGET=${2:?missing target}; shift 2 ;;
        --target=*) TARGET=${1#*=}; shift ;;
        --bin-dir) BIN_DIR=${2:?missing bin dir}; shift 2 ;;
        --bin-dir=*) BIN_DIR=${1#*=}; shift ;;
        --docker) DOCKER_ONLY=1; shift ;;
        --tag) TAG=${2:?missing tag}; shift 2 ;;
        --tag=*) TAG=${1#*=}; shift ;;
        --out) OUT_DIR=${2:?missing out dir}; shift 2 ;;
        --out=*) OUT_DIR=${1#*=}; shift ;;
        -h|--help) usage; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done

STAGE=$(mktemp -d)
trap 'rm -rf -- "$STAGE"' EXIT

if (( DOCKER_ONLY )); then
    [[ -n $TAG ]] || die "--docker 需要 --tag，例如 --tag v1.3.0"
    [[ $TAG != -* ]] || die "tag 不能以 - 开头: $TAG"

    NAME=docker-deploy
    PKG="$STAGE/$NAME"
    mkdir -p "$PKG"/{configs,docs}

    sed "s|__IMAGE__|$IMAGE_REPO:$TAG|" "$ROOT/docker/docker-compose.pull.yml" >"$PKG/docker-compose.yml"
    copy "$ROOT/configs/bridge.env.example" "$PKG/configs/"
    copy "$ROOT/docs/docker.md" "$PKG/docs/"
    copy "$ROOT/README.md" "$PKG/"
    copy "$ROOT/LICENSE" "$PKG/"

    pack "$NAME" \
        docker-compose.yml \
        configs/bridge.env.example \
        docs/docker.md \
        README.md \
        LICENSE
    exit 0
fi

if [[ -z $PLATFORM && -n $TARGET ]]; then
    case "$TARGET" in
        *windows*) PLATFORM=win32-x64 ;;
        *aarch64*|*arm64*) PLATFORM=linux-arm64 ;;
        *) PLATFORM=linux-x64 ;;
    esac
fi
if [[ -z $PLATFORM ]]; then
    case "$(uname -s)/$(uname -m)" in
        Linux/x86_64) PLATFORM=linux-x64 ;;
        Linux/aarch64|Linux/arm64) PLATFORM=linux-arm64 ;;
        MINGW*/x86_64|MSYS*/x86_64) PLATFORM=win32-x64 ;;
        *) die "unsupported host: $(uname -s)/$(uname -m); pass --platform" ;;
    esac
fi

case "$PLATFORM" in
    linux-x64) STEM=snowluma-linux-x64; LIBEXT=so; EXE= ;;
    linux-arm64) STEM=snowluma-linux-arm64; LIBEXT=so; EXE= ;;
    win32-x64) STEM=snowluma-win32-x64; LIBEXT=dll; EXE=.exe ;;
    *) die "unknown platform: $PLATFORM" ;;
esac

if [[ -z $BIN_DIR ]]; then
    if [[ -n $TARGET ]]; then BIN_DIR="$ROOT/target/$TARGET/release"; else BIN_DIR="$ROOT/target/release"; fi
fi

[[ -d $BIN_DIR ]] || die "missing $BIN_DIR; build first"
[[ -f $BIN_DIR/penguinfx-bridge$EXE ]] || die "missing $BIN_DIR/penguinfx-bridge$EXE"
[[ -f $BIN_DIR/penguinfx-hexbody$EXE ]] || die "missing $BIN_DIR/penguinfx-hexbody$EXE"
[[ -f $ROOT/scripts/node-injector/injector.mjs ]] || die "missing injector.mjs"
[[ -f $ROOT/payload/$PLATFORM/$STEM.node ]] || die "missing payload/$PLATFORM/$STEM.node"
[[ -f $ROOT/payload/$PLATFORM/$STEM.$LIBEXT ]] || die "missing payload/$PLATFORM/$STEM.$LIBEXT"

NAME="penguinfx-$PLATFORM"
PKG="$STAGE/$NAME"
mkdir -p "$PKG"/{dist,scripts/node-injector,payload/$PLATFORM,configs,docs,compat}

copy_x "$BIN_DIR/penguinfx-bridge$EXE" "$PKG/dist/"
copy_x "$BIN_DIR/penguinfx-hexbody$EXE" "$PKG/dist/"
if [[ $PLATFORM != win32-x64 && -f $BIN_DIR/penguinfx-mojo ]]; then
    copy_x "$BIN_DIR/penguinfx-mojo" "$PKG/dist/"
fi
copy "$ROOT/scripts/node-injector/injector.mjs" "$PKG/scripts/node-injector/"
copy_x "$ROOT/scripts/up.sh" "$PKG/scripts/"
copy_x "$ROOT/scripts/run-bridge.sh" "$PKG/scripts/"
copy_x "$ROOT/scripts/container-start.sh" "$PKG/scripts/"
copy_x "$ROOT/scripts/up.ps1" "$PKG/scripts/"
copy "$ROOT/payload/$PLATFORM/$STEM.node" "$PKG/payload/$PLATFORM/"
copy "$ROOT/payload/$PLATFORM/$STEM.$LIBEXT" "$PKG/payload/$PLATFORM/"
copy "$ROOT/payload/manifest.json" "$PKG/payload/"
copy "$ROOT/payload/README.md" "$PKG/payload/"
copy "$ROOT/configs/bridge.env.example" "$PKG/configs/"
copy "$ROOT/compat/qq.json" "$PKG/compat/"
copy "$ROOT/compat/qq.schema.json" "$PKG/compat/"
copy "$ROOT/docs/deploy.md" "$PKG/docs/"
copy "$ROOT/docs/ability.md" "$PKG/docs/"
copy "$ROOT/docs/docker.md" "$PKG/docs/"
copy "$ROOT/docs/compat.md" "$PKG/docs/"
copy "$ROOT/README.md" "$PKG/"
copy "$ROOT/LICENSE" "$PKG/"

expected=(
    "dist/penguinfx-bridge$EXE"
    "dist/penguinfx-hexbody$EXE"
    scripts/node-injector/injector.mjs
    scripts/up.sh
    scripts/run-bridge.sh
    scripts/container-start.sh
    scripts/up.ps1
    "payload/$PLATFORM/$STEM.node"
    "payload/$PLATFORM/$STEM.$LIBEXT"
    payload/manifest.json
    configs/bridge.env.example
    compat/qq.json
    compat/qq.schema.json
    docs/deploy.md
    docs/ability.md
    docs/docker.md
    docs/compat.md
    README.md
    LICENSE
)

# 带工件的包按「用户要本地构建镜像」处理：附上构建配方与编排文件。
# 包里没有源码，所以用 docker/Dockerfile.bundle，直接复制已编译好的二进制。
if [[ $PLATFORM != win32-x64 ]]; then
    copy "$ROOT/docker/Dockerfile.bundle" "$PKG/Dockerfile"
    mkdir -p "$PKG/docker"
    copy "$ROOT/docker/entrypoint.sh" "$PKG/docker/"
    copy "$ROOT/docker/fetch-qq.sh" "$PKG/docker/"
    copy "$ROOT/docker/qq-manifest.json" "$PKG/docker/"
    copy "$ROOT/docker-compose.yml" "$PKG/"
    expected+=(
        Dockerfile
        docker/entrypoint.sh
        docker/fetch-qq.sh
        docker/qq-manifest.json
        docker-compose.yml
    )
fi

pack "$NAME" "${expected[@]}"
