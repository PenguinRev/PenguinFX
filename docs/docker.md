# Docker 部署

本文只讲容器这一条路。裸机部署见 [部署教程](./deploy.md)，能力范围见 [能力列表](./ability.md)。

## 1. 前置

- Linux 主机，x86_64 或 arm64
- Docker 24+ 与 compose v2
- 一个能扫码登录的 QQ 账号
- 仅用于自有账号、自有设备与已获授权的环境

## 2. 镜像构成

`Dockerfile` 分三段：

| 阶段 | 做什么 |
| --- | --- |
| `build` | 编译 `penguinfx-bridge`、`penguinfx-hexbody`、`penguinfx-mojo` |
| `fetch` | 按固定 URL 拉 QQ 安装包，校验 sha256 |
| `runtime` | 装 QQ 与 Electron 依赖，带 Xvfb、x11vnc、dbus、nodejs、中文字体 |

QQ 与 bridge 都以 `qq` 用户运行，注入才有权限。`/opt/QQ` 对 `qq` 只读，版本因此跟着镜像走。

## 3. 版本锁定

`docker/qq-manifest.json` 记录版本、build 号、直链与校验和：

```json
"pinned": {
  "version": "3.2.36",
  "build": "55723",
  "arch": {
    "amd64": {
      "url": "https://.../linuxqq_3.2.36-55723_amd64.deb",
      "sha256": "68da7d61...",
      "sha512": "43ff5429..."
    }
  }
}
```

官方只提供 `latest` 指针，所以这里存的是固定直链。直链与校验和取自 AUR 的
[linuxqq PKGBUILD](https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h=linuxqq)，
那边跟的是官方 beta 通道，`sha512sums` 可以直接拿来核对。

换版本时同步改 `url`、`sha256`、`sha512` 三处。`sha256` 是构建时校验用的，
`sha512` 只作溯源，`fetch-qq.sh` 不读它。

取 sha256 的办法：先放行一次未固定校验的构建，日志会打印实际值。

```bash
docker build -t penguinfx:probe \
  --build-arg QQ_URL="$(jq -r .pinned.arch.amd64.url docker/qq-manifest.json)" \
  --build-arg QQ_ALLOW_UNPINNED=1 .
```

把打印出来的 sha256 写回 manifest，之后构建按固定校验和进行，`QQ_ALLOW_UNPINNED` 可以撤掉。

## 4. 构建

发版时 CI 会把镜像推到 `ghcr.io/penguinrev/penguinfx`，tag 与 release tag 一致（带 `v` 前缀）：

```bash
docker pull ghcr.io/penguinrev/penguinfx:<tag>
```

> [!TIP]
> compose 里的 `penguinfx:latest` 是本地构建的标签，不代表「永远最新」。
> ghcr 上只推版本 tag，没有 `latest`；镜像里的 QQ 是构建时固定的那个 build，
> `docker compose pull` 不会替你换版本。

镜像哈希随 release 附件发布，文件名 `docker-sha256.txt`，含多架构 manifest 与
各平台 digest，可以按 digest 固定：

```bash
docker pull ghcr.io/penguinrev/penguinfx@sha256:<manifest digest>
```

自己构建：

```bash
docker build -t penguinfx:<tag> .
```

QQ 包的地址与校验和按目标架构从 `docker/qq-manifest.json` 自动取，多架构构建不用逐个传参。
换镜像源或临时取哈希时用 `--build-arg QQ_URL=` / `QQ_SHA256=` 覆盖。

### 发布包

release 上的包分三种：

| 包 | 内容 |
| --- | --- |
| `docker-deploy.tar.gz` | 只含拉镜像所需：`docker-compose.yml`、`configs/bridge.env.example`、`docs/docker.md`、`README.md`、`LICENSE` |
| `penguinfx-linux-*.tar.gz` | 原生工件（二进制、payload、脚本、compat 清单）加上 `Dockerfile`、`docker/`、`docker-compose.yml` |
| `penguinfx-win32-x64.tar.gz` | 原生工件，不带 docker 构建文件 |

`docker-deploy.tar.gz` 里的 `docker-compose.yml` 是拉镜像用的，`image` 在打包时已经填成
当次 release 的 tag，解压后 `docker compose up -d` 直接跑。

`penguinfx-linux-*.tar.gz` 里的是构建用的那份，带 `build:` 段。包里的 `Dockerfile` 直接复制
已编译好的二进制，不重新编译，所以在包目录里 `docker compose build` 就能出镜像。

## 5. 首次登录

容器里靠 Xvfb 提供画面，x11vnc 把它露在 5900，compose 只绑 `127.0.0.1`。

1. `docker compose up -d`
2. 本机 VNC 客户端连 `127.0.0.1:5900`
3. 看到 QQ 登录窗，手机扫码
4. 登录态写进 `qq-home` 卷

远程主机走 SSH 隧道：

```bash
ssh -L 5900:127.0.0.1:5900 user@host
```

登录态持久化之后，把 `.env` 里的 `PFX_VNC` 设为 `0`，VNC 随之关闭。

## 6. 运行

```bash
printf 'BRIDGE_TOKEN=%s\n' "$(openssl rand -hex 16)" > .env
docker compose up -d
curl -s http://127.0.0.1:8080/health
```

compose 里已经配好这几项，改动前先看清楚：

| 配置 | 值 | 原因 |
| --- | --- | --- |
| `image` | `penguinfx:latest` | 本地构建的镜像；改用 ghcr 的镜像时把这一行换成 `ghcr.io/penguinrev/penguinfx:<tag>` |
| `cap_add` | `SYS_PTRACE` | 注入要往目标进程写内存 |
| `security_opt` | `seccomp=unconfined` | 默认 seccomp 会拦下注入 |
| `shm_size` | `1gb` | Electron 需要更大的 `/dev/shm` |
| `init` | `true` | QQ 与 bridge 两个进程，信号要有人收 |
| `start_period` | `180s` | 首次要等 QQ 起来再完成注入 |

## 7. 版本闸门

注入前会读 QQ 的 `resources/app/package.json`，再对照 `compat/qq.json`：

- 命中 `knownBadVersions` → 拒绝注入，原因写进 `status.error`
- 低于 `minVersion` → 拒绝
- `allowUnknown` 为 false 且不在 `knownGoodVersions` → 拒绝

清单在启动时先拉仓库的 raw 地址，超时 5 秒；取不到再读随包分发的本地副本。
`PFX_COMPAT_URL` 换地址，`PFX_COMPAT_MANIFEST` 指向本地文件。任一通过即放行。
镜像里带着 `compat/qq.json` 与 `compat/qq.schema.json` 作为兜底，
格式见 [qq.schema.json](../compat/qq.schema.json)。

把 `PFX_REQUIRE_MANIFEST_PASS` 设为 `1` 后进入严格模式：清单未通过就直接退出，
不会带着未知版本把客户端注入坏。容器里建议打开这一项，版本跟着镜像走，
清单跟着仓库走，两边都对得上才启动。

## 8. 数据与升级

- `qq-home` 卷存登录态，重建镜像后继续用
- 升级 QQ：改 manifest 的 `version`、`build`、`url`、`sha256`，重建镜像
- 升级 bridge：换镜像 tag，卷保持原样

## 9. 常见问题

- **构建报 sha256 未固定**：按第 3 节取一次哈希回填
- **下载 403**：出口被 CDN 拒了，把 manifest 里的 url 换成自建镜像地址
- **容器起不来**：看 `docker compose logs`，Xvfb 与 dbus 的报错都在最前面
- **注入失败**：先看 `get_impl_info` 的 `status.error`，可能是版本闸门拦下了
- **扫码后重启又要扫**：`qq-home` 卷没挂上，或者容器被 `--rm` 清掉了
