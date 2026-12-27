# 部署教程

PenguinFX 仅支持 Linux。本文只讲部署与启动，能力范围见 [能力列表](./ability.md)。

## 1. 前置条件

- Linux（x86_64 或 aarch64）
- Rust stable（`cargo`）与 `g++`（仅本地构建时需要）
- `curl`（一键启动脚本与验证使用）
- hook 库 `sl.so`：完整部署包已自带 `vendor/sl.so`；也可改用 `/opt/slhook/sl.so`
- 已安装并登录的 QQ NT Linux 客户端
- 仅用于自有账号、自有设备与已获授权的环境

## 2. 获取二进制与注入库

默认运行组合是 **shim + sl.so**，shim 与 `vendor/sl.so` 都已包含在完整部署包内。

- **Release**：下载 `penguinfx-x86_64-unknown-linux-gnu.tar.gz`（附 `.sha256`）。
- **Actions**：运行页的 Artifacts 下载后为 zip，内含完整部署包 `penguinfx-linux-x86_64.tar.gz`（build 任务）或 `penguinfx-x86_64-unknown-linux-gnu.tar.gz`（cross 任务）及对应 `.sha256`；取出 tar.gz 解压后即可使用，内容与 Release 包一致。

完整部署包内包含：
- `dist/`：`penguinfx-bridge`、`penguinfx-mojo`、`penguinfx-hexbody`、`libpenguinfx_shim.so`
- `lib/`：实验性的 `libpenguinfx-core.so`、`libpenguinfx-trans.so`
- `vendor/`：默认 hook 库 `sl.so`
- `scripts/`：`up.sh`、`run-bridge.sh`、`inject.sh`
- `configs/bridge.env.example`、`docs/`、`tests/smoke.sh`、`README.md`、`LICENSE`

`lib/` 里的 core/trans 是自研替代路线，目前 socket 链路可用，但登录态尚未实现，不建议作为默认部署组合。

<details>
<summary>需要本地构建时展开</summary>

在源码仓库根目录执行：

```bash
./scripts/build.sh
```

`build.sh` 会编译 Rust 与实验性的 core/trans，并一起放到 `dist/`；默认的 `sl.so` 不参与编译，直接使用 `vendor/sl.so`。

| 产物 | 用途 |
| --- | --- |
| `dist/penguinfx-bridge` | HTTP/SSE 服务 |
| `dist/libpenguinfx_shim.so` | 注入入口（`LD_PRELOAD`） |
| `dist/libpenguinfx-core.so` | 实验性进程内核心库 |
| `dist/libpenguinfx-trans.so` | 实验性 socket 传输适配库 |
| `dist/penguinfx-mojo`、`dist/penguinfx-hexbody` | 调试与诊断工具 |

发布包中实验性注入库对应 `lib/` 目录。

</details>

## 3. 配置

```bash
cp configs/bridge.env.example configs/bridge.env
```

编辑 `configs/bridge.env`，确认以下配置：

| 变量 | 说明 |
| --- | --- |
| `BRIDGE_ADDR` | 监听地址，默认 `127.0.0.1:8080` |
| `BRIDGE_TOKEN` | 调用鉴权令牌；留空表示不鉴权，建议始终设置 |
| `QQ_PID` | 注入后的 QQ 主进程 PID，启动 QQ 后再填 |
| `PENGUINFX_HOOK_SO` | hook 库路径，默认 `./vendor/sl.so`（发布包内为 `vendor/sl.so`） |
| `PINS_FILE` | peer pin 的本地持久化文件 |

可选项：`SNOWLUMA_HOOK_RUNTIME_DIR`（QQ 运行时目录，通常无需设置）、`PAYLOAD_SOCK`（状态套接字路径）。

发布包中首次运行 `up.sh` 会在缺少 `configs/bridge.env` 时自动复制示例。

默认只需要把 `sl.so` 交给启动器，在**启动 QQ 的同一个 shell** 中导出：

```bash
export PENGUINFX_HOOK_SO="$PWD/vendor/sl.so"
# sl.so 自带传输，不需要 PENGUINFX_TRANS_SO
```

> 实验性的自研组合（登录态尚未实现）才需要同时指定 core 和 trans：
> `PENGUINFX_HOOK_SO=.../libpenguinfx-core.so`、`PENGUINFX_TRANS_SO=.../libpenguinfx-trans.so`。不要和 `sl.so` 混用。

## 4. 启动

### 4.1 一键启动（推荐）

从 Release 附件或 Actions 工件中取出 `.tar.gz` 后先解压（以 cross 包为例）：

```bash
tar -xzf penguinfx-x86_64-unknown-linux-gnu.tar.gz
cd penguinfx-x86_64-unknown-linux-gnu
```

在解压目录或源码仓库根目录执行：

```bash
./scripts/up.sh /path/to/qq
```

脚本会自动完成：

1. 构建缺失的产物；
2. 带注入启动 QQ，或复用已注入的实例；
3. 等待注入 socket，并从 socket 名称识别 QQ PID；
4. 把 `QQ_PID` 与 `SNOWLUMA_HOOK_RUNTIME_DIR` 写入 `configs/bridge.env`；
5. 启动 bridge 并做健康检查。

之后直接运行 `./scripts/up.sh` 即可。如果 QQ 正在运行但尚未注入，需要允许脚本关闭并重启它：

```bash
./scripts/up.sh --restart /path/to/qq
```

其他开关：`--no-bridge` 只处理 QQ，不启动 bridge；`--help` 查看帮助。注入较慢时可用 `PFX_WAIT_SECONDS=180 ./scripts/up.sh ...` 延长等待。日志位于 `dist/qq.log`、`dist/bridge.log`。

### 4.2 手动注入（可选）

先完全退出已有 QQ 进程，然后沿用第 3 步导出的环境变量执行：

```bash
./scripts/inject.sh /path/to/qq
```

注入成功并登录后，用 `pgrep -af qq` 找到 QQ 主进程 PID，填入 `configs/bridge.env` 的 `QQ_PID`。

### 4.3 手动启动 bridge（可选）

```bash
./scripts/run-bridge.sh
```

脚本会读取 `configs/bridge.env` 后启动 `dist/penguinfx-bridge`。bridge 与 QQ 需以同一用户运行。

## 5. 验证

以下 `$BRIDGE_TOKEN` 请替换为配置中的令牌，端口如已修改也需同步替换：

```bash
# 健康检查
curl -s http://127.0.0.1:8080/health

# 动作清单（66 个动作、11 类事件）
curl -s -X POST http://127.0.0.1:8080/api/get_impl_info \
  -H "Authorization: Bearer $BRIDGE_TOKEN" \
  -H "Content-Type: application/json" -d '{}'

# 登录信息
curl -s -X POST http://127.0.0.1:8080/api/get_login_info \
  -H "Authorization: Bearer $BRIDGE_TOKEN" \
  -H "Content-Type: application/json" -d '{}'
```

也可以使用冒烟脚本：

```bash
BRIDGE_TOKEN=<你的令牌> ./tests/smoke.sh <QQ_PID> 127.0.0.1:8080
```

## 6. 调用方式

- 动作：`POST /api/{action}`，JSON 请求体，`Authorization: Bearer <BRIDGE_TOKEN>`。
- 事件：`GET /event`（SSE 形状已保留，当前尚未接入真实事件推送）。
- 返回值：`{status, retcode, message, data}`。

| retcode | 含义 |
| --- | --- |
| 0 | 成功 |
| 1401 | 鉴权失败（HTTP 401） |
| 1404 | 动作不存在（HTTP 404） |
| 1405 | 动作已登记但尚未实现（当前没有此类动作） |
| 1501 | 原生执行失败 |

## 7. 常见问题

- **所有动作都返回 1501**：确认 QQ 是通过注入方式启动、`QQ_PID` 正确，且 bridge 与 QQ 为同一用户；QQ 重启后 PID 会变化，需要更新。
- **只有 `get_login_info` 返回 1501**：确认 `PENGUINFX_HOOK_SO` 指向 `sl.so`；core/trans 实验组合目前不会产生登录态。
- **不想手动找 PID**：使用 `./scripts/up.sh`，它会从 socket 自动识别并写回 `QQ_PID`。
- **401**：检查 `Authorization: Bearer` 与 `BRIDGE_TOKEN` 是否一致。
- **404**：动作名拼写错误，先用 `get_impl_info` 查可用动作。
- **收不到事件推送**：事件层尚未接入，属于当前限制。
- **群公告失败**：确认 QQ 登录状态有效，且当前账号在目标群具备公告权限。
- **上传失败**：文件类动作目前只接受本地路径；群头像设置后没有读取接口，只能由客户端目视确认。
- **QQ 更新后注入失效**：需要重新确认版本兼容性并以新进程重新注入。

## 8. 停止与升级

停止 bridge（`Ctrl+C`）并退出 QQ 即可。升级时用新发布的包替换旧目录，或重新构建后重复注入与启动流程。
