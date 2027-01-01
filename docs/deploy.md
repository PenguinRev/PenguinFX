# 部署教程

PenguinFX 支持 Linux x86_64 / aarch64 与 Windows x64。本文只讲怎么跑起来，能力范围见 [能力列表](./ability.md)，容器部署见 [Docker 部署](./docker.md)。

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
- `configs/`、`docs/`、`compat/`、`README.md`、`LICENSE`

运行时文件按平台成对提供，不要混用不同版本。

需要本地构建时：

```bash
./scripts/build.sh
```

## 3. 配置

配置有两层：`config.toml` 是结构，环境变量是显式覆盖。

```bash
cp configs/config.toml.example configs/config.toml   # 可选
cp configs/bridge.env.example configs/bridge.env     # 覆盖层
```

优先级从低到高：内置默认 < `config.toml` < 环境变量。环境变量只在真的设置过时才覆盖，没设置不会清空文件里的值；只有令牌是例外，显式写成空串就是关闭鉴权。

`config.toml` 的 `[server]` 段：

| 字段 | 环境变量 | 说明 |
| --- | --- | --- |
| `addr` | `BRIDGE_ADDR` | 监听地址，默认 `127.0.0.1:8080` |
| `token` | `BRIDGE_TOKEN` | 默认令牌，建议始终设置 |
| `transports` | `MILKY_TRANSPORT` | `sse` / `ws` / `webhook`，可组合 |
| `ws_path` | `MILKY_WS_PATH` | WebSocket 路径，默认 `/ws` |
| `webhook_url` | `MILKY_WEBHOOK_URL` | 默认 webhook 目标 |
| `webhook_token` | `MILKY_WEBHOOK_TOKEN` | webhook 鉴权 |
| `pins_file` | `PINS_FILE` | peer pin 存储，空表示临时目录 |
| `event_queue` | `PFX_EVENT_QUEUE` | 每个订阅者的队列深度，默认 1024 |
| `ignore_self_message` | `IGNORE_SELF_MESSAGE` | 自消息事件策略，默认 `true` |
| `dispatch` | `PFX_DISPATCH` | 分发模式：`broadcast`（默认）或 `balance` |
| `require_manifest_pass` | `PFX_REQUIRE_MANIFEST_PASS` | 严格模式：兼容清单未通过则拒绝启动，默认 `false` |

兼容清单的字段与提交流程见 [兼容清单](./compat.md)。

接入相关的环境变量仍直接读取：`QQ_PID`、`PFX_PAYLOAD_DIR`、`PFX_NODE_BIN`、`PFX_INJECTOR_JS`、`PFX_INJECT_ON_START`、`PFX_LOGIN_UIN`、`NO_PFX_FLAG`。

### 3.1 多个下游 bot

同一个 QQ 账号可以接多个下游 bot。每个 `[[instance]]` 是一个下游客户端，用各自的令牌区分：

```toml
[server]
token = "root-token"
transports = ["sse"]

[[instance]]
id = "main"
token = "main-token"

[[instance]]
id = "shadow"
token = "shadow-token"
transports = ["webhook"]
webhook_url = "http://127.0.0.1:9001/event"
ignore_self_message = false
```

要点：

- 分发模式由 `dispatch` 决定。`broadcast` 每条事件发给所有下游；`balance` 每条事件只发给一个下游，按 `weight`（或等价的 `rps`）选。默认广播——桥接层不该悄悄让某些 bot 收不到消息。
- `balance` 的权重是平滑加权轮询，比例精确、不需要随机数，也不会出现某个实例连续吃满。权重相同的两个实例，六条事件正好 3:3；2:1 则是 4:2。
- 权重可以用 `rps` 写，表示期望每秒处理的事件数，`rps = 20` 与 `weight = 20` 等价；两者同时写会被拒绝，避免歧义。
- 均衡只在当前能收事件的实例之间选：没有连接、或对自消息设置了抑制的实例不会成为候选，避免把事件投给一个收不到的 bot。
- 日志每分钟会报每个实例的实际投递条数与每秒速率，调权重时以这个实测值为准，不要凭感觉。
- 令牌是唯一的路由键，请求里不多带字段，事件体也不加实例标记。每个订阅者收到的是逐字节相同的事件。
- 广播是并发的，各自独立队列，一个慢下游不会拖住其他下游；队列满时丢事件并计数，只在日志里体现。
- 声明的实例必须使用互不相同的令牌，否则 bridge 拒绝启动——共用令牌会让身份无法判定。
- 不写任何 `[[instance]]` 时只有一个隐式实例 `default`，行为与单 bot 版本完全一致。
- 实例字段可用 `PFX_INSTANCE_<ID>_<KEY>` 覆盖，`<ID>` 大写且非字母数字换成下划线，例如 `PFX_INSTANCE_MAIN_TOKEN`。
- 鉴权全部为空时视为本地免鉴权，所有请求归第一个实例。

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

容器部署单独成章，见 [Docker 部署](./docker.md)。`scripts/container-start.sh` 是容器里的守护脚本，随 `dist/scripts/` 分发。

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
