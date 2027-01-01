# 能力列表

本文只说明现在能做什么、哪些还有边界。部署方式见 [部署教程](./deploy.md)。

## 概览

- 支持 Linux x86_64 / aarch64 与 Windows x64，面向 QQ NT 客户端。
- 66 个 Milky 动作全部为原生实现，可通过 `POST /api/{action}` 调用，完整名称见 `get_impl_info`。
- 21 类 Milky 事件全部实现，其中 20 类已用真实事件回归；事件通道支持 SSE、WebSocket、Webhook，原始消息、登录态与回执会实时推送。
- 下表 `✓` 表示已实现并通过实测，`✗` 表示尚未实测或不支持。
- 以下能力受账号权限、群设置与客户端版本影响。

## 动作支持列表

### 系统

| 动作 | 支持 |
| --- | --- |
| `get_login_info` | ✓ |
| `get_impl_info` | ✓ |
| `get_user_profile` | ✓ |
| `get_friend_list` | ✓ |
| `get_friend_info` | ✓ |
| `get_group_list` | ✓ |
| `get_group_info` | ✓ |
| `get_group_member_list` | ✓ |
| `get_group_member_info` | ✓ |
| `get_peer_pins` | ✓ |
| `set_peer_pin` | ✓ |
| `set_avatar` | ✓ |
| `set_nickname` | ✓ |
| `set_bio` | ✓ |
| `get_custom_face_url_list` | ✓ |
| `get_cookies` | ✓ |
| `get_csrf_token` | ✓ |

### 消息

| 动作 | 支持 |
| --- | --- |
| `send_private_message` | ✓ |
| `send_group_message` | ✓ |
| `recall_private_message` | ✓ |
| `recall_group_message` | ✓ |
| `get_message` | ✓ |
| `get_history_messages` | ✓ |
| `get_resource_temp_url` | ✓ |
| `get_forwarded_messages` | ✓ |
| `mark_message_as_read` | ✓ |

### 好友

| 动作 | 支持 |
| --- | --- |
| `send_friend_nudge` | ✓ |
| `send_profile_like` | ✓ |
| `delete_friend` | ✓ |
| `get_friend_requests` | ✓ |
| `accept_friend_request` | ✓ |
| `reject_friend_request` | ✓ |

### 群组

| 动作 | 支持 |
| --- | --- |
| `set_group_name` | ✓ |
| `set_group_avatar` | ✓ |
| `set_group_member_card` | ✓ |
| `set_group_member_special_title` | ✓ |
| `set_group_member_admin` | ✓ |
| `set_group_member_mute` | ✓ |
| `set_group_whole_mute` | ✓ |
| `kick_group_member` | ✓ |
| `get_group_announcements` | ✓ |
| `send_group_announcement` | ✓ |
| `delete_group_announcement` | ✓ |
| `get_group_essence_messages` | ✓ |
| `set_group_essence_message` | ✓ |
| `quit_group` | ✓ |
| `send_group_message_reaction` | ✓ |
| `send_group_nudge` | ✓ |
| `get_group_notifications` | ✓ |
| `accept_group_request` | ✓ |
| `reject_group_request` | ✓ |
| `accept_group_invitation` | ✓ |
| `reject_group_invitation` | ✓ |

### 文件

| 动作 | 支持 |
| --- | --- |
| `upload_private_file` | ✓ |
| `upload_group_file` | ✓ |
| `get_private_file_download_url` | ✓ |
| `get_group_file_download_url` | ✓ |
| `get_group_file_count` | ✓ |
| `get_group_file_space` | ✓ |
| `get_group_files` | ✓ |
| `move_group_file` | ✓ |
| `rename_group_file` | ✓ |
| `delete_group_file` | ✓ |
| `create_group_folder` | ✓ |
| `rename_group_folder` | ✓ |
| `delete_group_folder` | ✓ |

## 事件支持列表

| 事件 | 支持 |
| --- | --- |
| `bot_offline` | ✗ |
| `message_receive` | ✓ |
| `message_recall` | ✓ |
| `friend_request` | ✓ |
| `friend_nudge` | ✓ |
| `friend_file_upload` | ✓ |
| `group_join_request` | ✓ |
| `group_invited_join_request` | ✓ |
| `group_invitation` | ✓ |
| `group_member_increase` | ✓ |
| `group_member_decrease` | ✓ |
| `group_admin_change` | ✓ |
| `group_disband` | ✓ |
| `group_name_change` | ✓ |
| `group_whole_mute` | ✓ |
| `group_mute` | ✓ |
| `group_message_reaction` | ✓ |
| `group_nudge` | ✓ |
| `group_essence_message_change` | ✓ |
| `group_file_upload` | ✓ |
| `peer_pin_change` | ✓ |

> `bot_offline` 已实现（登录态掉线时推送），但没有专门制造掉线场景回归，因此按未实测记。

## 消息

- 发送私聊、群聊消息：文本、表情、混合消息元素。
- 撤回私聊、群聊消息（私聊撤回按客户端 private_seq 生效）。
- 拉取单条消息、历史消息、漫游历史。
- 标记消息已读。
- 获取资源临时链接、解析合并转发。

## 群组与成员

- 获取群信息、群列表、成员列表、成员详情。
- 成员详情会补充性别、年龄、地区与管理员验证状态。
- 获取群公告、群文件、群精华与群通知。

## 群管理

- 修改群名、群头像。
- 全体禁言、单人禁言、设置/取消管理员。
- 踢人、退群；群主退群会解散群，并补发 `group_disband`。
- 设置精华消息、消息表情回应、戳一戳。
- 修改成员名片、专属头衔。
- 设置群公告（正文）。
- 群请求与邀请的接受/拒绝。

## 文件

- 群文件：上传、列表、数量、空间、下载地址、重命名、移动、删除。
- 群文件夹：新建、重命名、删除。
- 私聊文件：上传、获取下载地址。

## 好友与资料

- 好友列表、好友资料、申请列表与处理。
- 删除好友、资料点赞、好友戳一戳。
- 用户资料：昵称、签名、头像、状态与自定义状态等。
- 设置个人头像、昵称、签名。

## 账号与其他

- 登录信息、功能清单（`get_impl_info`）。
- 收藏表情列表与表情链接。
- Cookies、CSRF token。
- peer pin 本地标记。

## 消息段

接收段共 13 类，其中 12 类已用真实消息验证：text、mention、mention_all、face（含超级表情）、reply、image、record、video、file、forward、market_face、light_app。

xml 为有限支持：serviceId 非 35 且带 m_resid 的按合并转发处理，其余按 {service_id, xml_payload} 原样透传，不做二次解析。缺真实样本回归——QQ NT 现在多把卡片放在 light_app（com.tencent.structmsg）里，richMsg XML 在常规聊天中已很少出现；自造 richMsg 发送会被服务端拒收（result 46）。

出站段支持 text、face、mention、mention_all、reply、forward；image、record、video、light_app、market_face、xml 返回 1501。

forward 走 PbMultiMsgTransmit + SsoSendLongMsg 拿 resId，再以 com.tencent.multimsg 卡片发出，payload 是 0x01 加 zlib 压缩。节点 sender 是本账号时，会先在自己私聊里落一条同样的消息，再拼进节点，否则客户端不认。

## 已知边界

- 群公告只支持正文，暂不支持图片。
- 文件上传只接受本地路径；头像支持本地、HTTP(S) 与 base64。
- 群文件上传没有并发、回退或断点重试。
- 群头像、个人头像只有设置入口，没有独立读取接口，需由客户端确认。
- peer pin 仅保存在本地，不写回 QQ。
- 群信息、成员信息有缓存，修改设置后建议用成员列表复核。
- 设置管理员等群管理动作受账号权限限制，非管理员调用会返回 1501。
- 部分群事件（管理员变动等）只推给群主，普通成员收不到。
- 注入痕迹无法完全隐藏（进程内仍可见预加载库）。

## 尚未完成

- 群头像读取、群公告图片上传。
- 文件上传的并发、多服务器回退与断点重试。
- `bot_offline` 的真实掉线回归。
