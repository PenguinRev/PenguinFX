#!/usr/bin/env bash
# Assemble a directly deployable release bundle.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

TARGET=""
OUT_DIR="$ROOT"
DIST_DIR="$ROOT/dist"

usage() {
    cat <<'EOF'
用法: ./scripts/package.sh [--target <triple>] [--dist <dir>] [--out <dir>]

把 release 二进制、注入库、启动脚本、配置示例和文档打成 tar.gz。
默认读取 target/release；指定 --target 时读取 target/<triple>/release。
默认从 dist/ 读取 core/trans；指定 --dist 时可改用其他目录。
EOF
}

die() {
    printf 'package: %s\n' "$*" >&2
    exit 1
}

while (( $# )); do
    case "$1" in
        --target) TARGET=${2:?missing target}; shift 2 ;;
        --target=*) TARGET=${1#*=}; shift ;;
        --dist) DIST_DIR=${2:?missing dist dir}; shift 2 ;;
        --dist=*) DIST_DIR=${1#*=}; shift ;;
        --out) OUT_DIR=${2:?missing out dir}; shift 2 ;;
        --out=*) OUT_DIR=${1#*=}; shift ;;
        -h|--help) usage; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done

if [[ -n $TARGET ]]; then
    BIN_DIR="$ROOT/target/$TARGET/release"
    NAME="penguinfx-$TARGET"
else
    BIN_DIR="$ROOT/target/release"
    NAME="penguinfx-linux-$(uname -m)"
fi

[[ -d $BIN_DIR ]] || die "missing $BIN_DIR; run cargo build --release first"
for file in penguinfx-bridge penguinfx-mojo penguinfx-hexbody libpenguinfx_shim.so; do
    [[ -f $BIN_DIR/$file ]] || die "missing $BIN_DIR/$file"
done
for file in libpenguinfx-core.so libpenguinfx-trans.so; do
    [[ -f $DIST_DIR/$file ]] || die "missing $DIST_DIR/$file; run ./scripts/build.sh first"
done
[[ -f $ROOT/vendor/sl.so ]] || die "missing vendor/sl.so (default hook library)"

STAGE=$(mktemp -d)
trap 'rm -rf -- "$STAGE"' EXIT
PKG="$STAGE/$NAME"
mkdir -p "$PKG"/{dist,lib,scripts,configs,docs,tests,vendor}

install -m 755 "$BIN_DIR"/penguinfx-bridge "$PKG/dist/"
install -m 755 "$BIN_DIR"/penguinfx-mojo "$PKG/dist/"
install -m 755 "$BIN_DIR"/penguinfx-hexbody "$PKG/dist/"
install -m 755 "$BIN_DIR"/libpenguinfx_shim.so "$PKG/dist/"
install -m 755 "$DIST_DIR"/libpenguinfx-core.so "$PKG/lib/"
install -m 755 "$DIST_DIR"/libpenguinfx-trans.so "$PKG/lib/"
install -m 755 "$ROOT/vendor/sl.so" "$PKG/vendor/"
[[ -f $ROOT/vendor/README.md ]] && install -m 644 "$ROOT/vendor/README.md" "$PKG/vendor/"

install -m 755 "$ROOT/scripts/up.sh" "$ROOT/scripts/run-bridge.sh" "$ROOT/scripts/inject.sh" "$PKG/scripts/"
install -m 755 "$ROOT/tests/smoke.sh" "$PKG/tests/"
install -m 644 "$ROOT/configs/bridge.env.example" "$PKG/configs/"
install -m 644 "$ROOT/docs/deploy.md" "$ROOT/docs/ability.md" "$PKG/docs/"
install -m 644 "$ROOT/README.md" "$ROOT/LICENSE" "$PKG/"

mkdir -p "$OUT_DIR"
TARBALL="$OUT_DIR/$NAME.tar.gz"
tar -czf "$TARBALL" -C "$STAGE" "$NAME"
tar -tzf "$TARBALL" >"$STAGE/tar-list.txt"
for path in \
    dist/penguinfx-bridge \
    dist/penguinfx-mojo \
    dist/penguinfx-hexbody \
    dist/libpenguinfx_shim.so \
    lib/libpenguinfx-core.so \
    lib/libpenguinfx-trans.so \
    vendor/sl.so \
    scripts/up.sh \
    scripts/run-bridge.sh \
    scripts/inject.sh \
    tests/smoke.sh \
    configs/bridge.env.example \
    docs/deploy.md \
    docs/ability.md \
    README.md \
    LICENSE; do
    grep -qx "$NAME/$path" "$STAGE/tar-list.txt" ||
        die "incomplete package: missing $path"
done
(
    cd "$OUT_DIR"
    sha256sum "$NAME.tar.gz" >"$NAME.tar.gz.sha256"
)

printf 'package: %s\n' "$TARBALL"
printf 'size   : %s\n' "$(du -h "$TARBALL" | cut -f1)"
printf 'sha256 : %s\n' "$(cut -d' ' -f1 "$OUT_DIR/$NAME.tar.gz.sha256")"
