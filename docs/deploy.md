# 部署教程

PenguinFX 支持 Linux x86_64 / aarch64 与 Windows x64。本文只讲怎么跑起来，能力范围见 [能力列表](./ability.md)。

## 1. 准备

- 受支持平台：Linux x86_64 / aarch64，或 Windows x64
- Node.js 18+
- 已安装并登录的 QQ NT 客户端
- `curl`（启动脚本做健康检查用）
- 仅用于自有账号、自有设备与已获授权的环境

## 2. 文件

完整部署包内有：

- `dist/`：`penguinfx-bridge` 与两个调试工具
- `scripts/`：启动脚本、容器守护脚本、注入助手
- `payload/`：按平台的官方运行时文件
- `configs/`、`docs/`、`README.md`、`LICENSE`

运行时文件按平台成对提供，不要混用不同版本。

需要本地构建时：

```bash
./scripts/build.sh
```

## 3. 配置

```bash
cp configs/bridge.env.example configs/bridge.env
```

| 变量 | 说明 |
| --- | --- |
| `BRIDGE_ADDR` | 监听地址，默认 `127.0.0.1:8080` |
| `BRIDGE_TOKEN` | 调用令牌，建议始终设置 |
| `QQ_PID` | 目标 QQ 主进程，`up.sh` 会自动写入 |
| `PFX_PAYLOAD_DIR` | 运行时文件目录，默认 `./payload` |
| `PFX_NODE_BIN` | node 可执行文件，默认 `node` |
| `PFX_INJECT_ON_START` | `0` 表示启动时不自动接入 |

## 4. 启动

### 4.1 一键启动（Linux）

```bash
./scripts/up.sh /path/to/qq
```

脚本会找到或启动 QQ、接入运行时、等待就绪、写好配置并启动 bridge。
QQ 已接入时直接复用；需要重来时用 `./scripts/up.sh --restart /path/to/qq`。

其他开关：`--no-bridge`、`--help`。

### 4.2 手动启动

先接入 QQ（PID 换成实际值）：

```bash
node scripts/node-injector/injector.mjs inject <pid> \
  payload/linux-x64/snowluma-linux-x64.so \
  payload/linux-x64/snowluma-linux-x64.node
```

把 PID 填进 `configs/bridge.env`，然后：

```bash
./scripts/run-bridge.sh
```

### 4.3 Windows 一键启动

```powershell
.\scripts\up.ps1
```

脚本会启动 QQ、注入运行时、写回 PID 并拉起 bridge。需要重启 QQ 时加 `-Restart`，指定路径用 `-QqBin`。

### 4.4 Windows 手动

Windows 使用命名管道，没有运行时目录。接入后设置 `QQ_PID`，再启动 bridge：

```powershell
node scripts/node-injector/injector.mjs inject <pid> `
  payload\win32-x64\snowluma-win32-x64.dll `
  payload\win32-x64\snowluma-win32-x64.node
$env:QQ_PID = "<pid>"
.\dist\penguinfx-bridge.exe
```

`up.sh` 是 bash 脚本，Windows 下请手动接入或自备 PowerShell 启动器。

### 4.5 容器内常驻

容器场景用 `scripts/container-start.sh`：等 QQ 起来后在前台守护 bridge，bridge 自己完成接入。该脚本随 `dist/scripts/` 分发。

## 5. 验证

```bash
curl -s http://127.0.0.1:8080/health

curl -s -X POST http://127.0.0.1:8080/api/get_impl_info \
  -H "Authorization: Bearer $BRIDGE_TOKEN" \
  -H "Content-Type: application/json" -d '{}'

curl -s -X POST http://127.0.0.1:8080/api/get_login_info \
  -H "Authorization: Bearer $BRIDGE_TOKEN" \
  -H "Content-Type: application/json" -d '{}'
```

## 6. 调用方式

- 动作：始终走 `POST /api/{action}`，JSON 请求体，`Authorization: Bearer `。
- 事件：由 `MILKY_TRANSPORT` 选择。
  - `sse`：`GET /event`
  - `ws`：`GET /ws` 升级为 WebSocket，事件以文本帧推送
  - `webhook`：事件 POST 到 `MILKY_WEBHOOK_URL`
- 当前只支持单例 bot，一个 bridge 对应一个 `QQ_PID`。
- 返回值：`{status, retcode, message, data}`。

| retcode | 含义 |
| --- | --- |
| 0 | 成功 |
| 1401 | 鉴权失败 |
| 1404 | 动作不存在 |
| 1405 | 动作尚未实现 |
| 1501 | 原生执行失败 |

## 7. 常见问题

- **动作都返回 1501**：确认 PID 正确、运行时已接入、bridge 与 QQ 同一用户；QQ 重启后 PID 会变。
- **接入失败**：检查权限、运行时版本与目标进程是否已被别的工具占用。
- **收不到事件**：事件形状映射尚未完成，原始消息推送已可用。
- **上传失败**：文件类动作目前只接受本地路径。

## 8. 停止与升级

停止 bridge 并退出 QQ 即可。升级时替换 `payload/` 与二进制后重新接入，运行时文件必须成对更新。

## 9. 内置指令

设置环境变量 `NO_PFX_FLAG` 后，`#pfx` 指令不会响应。
