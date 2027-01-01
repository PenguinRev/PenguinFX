//! Milky event mapping.
//!
//! The receive loop hands us raw OlPush packets. Downstream bots speak Milky,
//! so every push we understand is translated here into the event shape the
//! Milky adapters expect. Anything we cannot map stays on the raw packet
//! stream untouched.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::util::{fill_temp_urls_vec, qq_pid};

use crate::mojo::Frame;
use penguinfx_proto as proto;

const MSG_PUSH_CMD: &str = "trpc.msg.olpush.OlPushService.MsgPush";

/// Segment types the Milky adapters can parse. Anything else is dropped so a
/// single unknown element cannot make the whole event unparseable downstream.
const KNOWN_SEGMENTS: &[&str] = &[
    "text",
    "mention",
    "mention_all",
    "face",
    "market_face",
    "reply",
    "image",
    "record",
    "video",
    "file",
    "light_app",
    "xml",
    "markdown",
    "forward",
];

// ---------------------------------------------------------------------------
// uid -> uin cache
// ---------------------------------------------------------------------------

static IDENTITY: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

pub fn remember(uid: &str, uin: u64) {
    if uid.is_empty() || uin == 0 {
        return;
    }
    if let Ok(mut guard) = IDENTITY.lock() {
        let map = guard.get_or_insert_with(HashMap::new);
        map.insert(uid.to_string(), uin);
    }
}

pub fn uin_of(uid: &str) -> u64 {
    if uid.is_empty() {
        return 0;
    }
    IDENTITY
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|m| m.get(uid).copied()))
        .unwrap_or(0)
}

fn uin_or_zero(uid: &str) -> u64 {
    uin_of(uid)
}

/// Fill the cache from the contact lists once the account is logged in.
///
/// Push packets identify group actors by UID only, so without this the group
/// events would carry `user_id = 0`. Runs once in the background; a failure
/// leaves the events unresolved and the bridge keeps running.
pub fn start_refresh() {
    std::thread::spawn(move || {
        for _ in 0..60 {
            if let Some((uin, true)) = crate::session::login_state() {
                if uin > 0 {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        if let Some(list) = crate::actions::act_get_group_list() {
            let groups: Vec<u64> = list
                .get("groups")
                .and_then(|g| g.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|g| g.get("group_id").and_then(|v| v.as_u64()))
                        .collect()
                })
                .unwrap_or_default();
            for gid in groups {
                let body = format!("{{\"group_id\":{gid}}}");
                if let Some(members) = crate::actions::act_get_group_member_list(&body) {
                    if let Some(arr) = members.get("members").and_then(|m| m.as_array()) {
                        for m in arr {
                            let uid = m.get("uid").and_then(|v| v.as_str()).unwrap_or("");
                            let uin = m.get("user_id").and_then(|v| v.as_u64()).unwrap_or(0);
                            remember(uid, uin);
                        }
                    }
                }
            }
            eprintln!("[bridge] identity cache primed");
        }
    });
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn segments_of(raw: &str) -> Vec<Value> {
    let parsed: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
    let mut out: Vec<Value> = parsed
        .into_iter()
        .filter(|item| {
            item.get("type")
                .and_then(|t| t.as_str())
                .map(|t| KNOWN_SEGMENTS.contains(&t))
                .unwrap_or(false)
        })
        .collect();
    if out.is_empty() {
        let text = if raw.is_empty() { "[非文本]" } else { raw };
        out.push(json!({ "type": "text", "data": { "text": text } }));
    }
    out
}

/// The notification sequence the server uses for approvals lives in the
/// notification list; the push packet carries the packet sequence. Look the
/// pending entry up so `accept_group_request` gets a usable value, and fall
/// back to the packet sequence while the list catches up.
fn resolve_notification_seq(group_id: u32, kind: &str, initiator: u64) -> Option<u64> {
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        let body = format!("{{\"group_id\":{group_id}}}");
        let Some(value) = crate::actions::act_group_notifications(&body) else {
            continue;
        };
        let Some(items) = value.get("notifications").and_then(|v| v.as_array()) else {
            continue;
        };
        for item in items {
            if item.get("type").and_then(|v| v.as_str()) != Some(kind) {
                continue;
            }
            if item.get("state").and_then(|v| v.as_str()) != Some("pending") {
                continue;
            }
            let gid = item.get("group_id").and_then(|v| v.as_u64()).unwrap_or(0);
            if gid != group_id as u64 {
                continue;
            }
            let ini = item
                .get("initiator_id")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if initiator != 0 && ini != initiator {
                continue;
            }
            if let Some(seq) = item.get("notification_seq").and_then(|v| v.as_u64()) {
                return Some(seq);
            }
        }
    }
    None
}

fn scene_of(group_id: u32) -> &'static str {
    if group_id > 0 {
        "group"
    } else {
        "friend"
    }
}

fn base(event_type: &str, ts: u64, self_uin: u64, data: Value) -> Value {
    json!({
        "event_type": event_type,
        "time": ts,
        "self_id": self_uin,
        "data": data,
    })
}

// ---------------------------------------------------------------------------
// dispatch
// ---------------------------------------------------------------------------

pub fn event_for(frame: &Frame) -> Option<Value> {
    if frame.cmd != MSG_PUSH_CMD {
        return None;
    }
    let push = proto::decode_push_event(&frame.body)?;
    let (self_uin, logged_in) = crate::session::login_state()?;
    if !logged_in || self_uin == 0 {
        return None;
    }

    let ts = if push.timestamp > 0 {
        push.timestamp as u64
    } else {
        now_secs()
    };
    let seq = if push.seq > 0 {
        push.seq as u64
    } else {
        frame.value0
    };

    // Every message push carries a UID/UIN pair for its sender: free identity.
    remember(&push.from_uid, push.from_uin);

    if proto::is_friend_message(push.msg_type)
        || push.msg_type == proto::PKG_GROUP_MESSAGE
        || push.msg_type == proto::PKG_TEMP_MESSAGE
    {
        if let Some(event) = file_upload(&push, self_uin, ts, seq) {
            return Some(event);
        }
        return message_receive(&push, self_uin, ts, seq);
    }

    match push.msg_type {
        proto::PKG_GROUP_ADMIN_CHANGED => group_admin_change(&push, self_uin, ts, seq),
        proto::PKG_GROUP_MEMBER_INCREASE => member_change(&push, true, self_uin, ts, seq),
        proto::PKG_GROUP_MEMBER_DECREASE => member_change(&push, false, self_uin, ts, seq),
        proto::PKG_GROUP_SELF_JOINED => self_joined(&push, self_uin, ts, seq),
        proto::PKG_GROUP_JOIN_REQUEST => join_request(&push, self_uin, ts, seq),
        proto::PKG_GROUP_INVITATION => invitation(&push, self_uin, ts, seq),
        proto::PKG_GROUP_INVITE => invite(&push, self_uin, ts, seq),
        proto::PKG_EVENT_0X210 => event_0x210(&push, self_uin, ts, seq),
        proto::PKG_EVENT_0X2DC => event_0x2dc(&push, self_uin, ts, seq),
        _ => None,
    }
}

/// Login state dropped: the account is offline.
pub fn offline_event(self_uin: u64, reason: &str) -> Value {
    base(
        "bot_offline",
        now_secs(),
        self_uin,
        json!({ "reason": reason }),
    )
}

fn message_receive(push: &proto::PushEvent, self_uin: u64, ts: u64, seq: u64) -> Option<Value> {
    let group = push.group_id > 0;
    let scene = scene_of(push.group_id);
    let peer_id = if group {
        push.group_id as u64
    } else {
        push.from_uin
    };
    if !group && push.msg_id > 0 && seq > 0 {
        crate::state::remember_msg_seq(peer_id as u32, push.msg_id, seq as u32);
    }
    let mut segments = segments_of(&proto::segments_json(&push.rich));
    if let Ok(pid) = qq_pid().parse::<u32>() {
        if pid > 0 {
            let group_uin = if group { Some(push.group_id) } else { None };
            let peer_uid = if group {
                String::new()
            } else {
                push.from_uid.clone()
            };
            fill_temp_urls_vec(&mut segments, pid, group_uin, &peer_uid);
        }
    }
    Some(json!({
        "event_type": "message_receive",
        "time": ts,
        "self_id": self_uin,
        "to_me": !group,
        "data": {
            "message_scene": scene,
            "peer_id": peer_id,
            "message_seq": seq,
            "sender_id": push.from_uin,
            "time": ts,
            "segments": segments,
        }
    }))
}

fn member_change(
    push: &proto::PushEvent,
    increase: bool,
    self_uin: u64,
    ts: u64,
    seq: u64,
) -> Option<Value> {
    let change = proto::decode_group_change(&push.content);
    let group_id = if change.group_id > 0 {
        change.group_id
    } else {
        push.group_id
    };
    if group_id == 0 {
        return None;
    }
    let user_id = uin_or_zero(&change.member_uid);
    let operator_id = uin_or_zero(&change.operator_uid);

    if increase {
        // Operation type 3 (after masking the high bit) means "invited".
        let invited = change
            .decrease_type
            .wrapping_sub(change.decrease_type & 128)
            == 3;
        let mut data = json!({
            "group_id": group_id,
            "user_id": user_id,
        });
        if invited {
            data["invitor_id"] = json!(operator_id);
        } else if operator_id > 0 {
            data["operator_id"] = json!(operator_id);
        }
        return Some(base("group_member_increase", ts, self_uin, data));
    }

    let leave_type = match change.decrease_type {
        129 => "disband",
        0 | 130 => "leave",
        _ => "kick",
    };
    let operator = if leave_type == "leave" {
        user_id
    } else {
        operator_id
    };
    let mut data = json!({
        "group_id": group_id,
        "user_id": user_id,
    });
    if operator > 0 {
        data["operator_id"] = json!(operator);
    }
    let _ = seq;
    Some(base("group_member_decrease", ts, self_uin, data))
}

fn self_joined(push: &proto::PushEvent, self_uin: u64, ts: u64, _seq: u64) -> Option<Value> {
    let change = proto::decode_self_join(&push.content);
    let group_id = if change.group_id > 0 {
        change.group_id
    } else {
        push.group_id
    };
    if group_id == 0 {
        return None;
    }
    let operator_id = uin_or_zero(&change.operator_uid);
    let mut data = json!({
        "group_id": group_id,
        "user_id": self_uin,
    });
    if operator_id > 0 {
        data["operator_id"] = json!(operator_id);
    }
    Some(base("group_member_increase", ts, self_uin, data))
}

fn join_request(push: &proto::PushEvent, self_uin: u64, ts: u64, seq: u64) -> Option<Value> {
    let info = proto::decode_group_join(&push.content);
    let group_id = if info.group_id > 0 {
        info.group_id
    } else {
        push.group_id
    };
    if group_id == 0 {
        return None;
    }
    let initiator = uin_or_zero(&info.uid);
    let seq = resolve_notification_seq(group_id, "join_request", initiator).unwrap_or(seq);
    Some(base(
        "group_join_request",
        ts,
        self_uin,
        json!({
            "group_id": group_id,
            "notification_seq": seq,
            "is_filtered": false,
            "initiator_id": initiator,
            "comment": "",
        }),
    ))
}

fn invitation(push: &proto::PushEvent, self_uin: u64, ts: u64, seq: u64) -> Option<Value> {
    let info = proto::decode_group_invitation(&push.content);
    let group_id = if info.group_id > 0 {
        info.group_id
    } else {
        push.group_id
    };
    if group_id == 0 {
        return None;
    }
    let initiator = uin_or_zero(&info.uid);
    let seq = resolve_notification_seq(group_id, "invited_join_request", initiator).unwrap_or(seq);
    Some(base(
        "group_invited_join_request",
        ts,
        self_uin,
        json!({
            "group_id": group_id,
            "notification_seq": seq,
            "initiator_id": initiator,
            "target_user_id": uin_or_zero(&info.target_uid),
        }),
    ))
}

fn invite(push: &proto::PushEvent, self_uin: u64, ts: u64, seq: u64) -> Option<Value> {
    let info = proto::decode_group_invite(&push.content);
    let group_id = if info.group_id > 0 {
        info.group_id
    } else {
        push.group_id
    };
    if group_id == 0 {
        return None;
    }
    Some(base(
        "group_invitation",
        ts,
        self_uin,
        json!({
            "group_id": group_id,
            "invitation_seq": seq,
            "initiator_id": uin_or_zero(&info.uid),
        }),
    ))
}

fn event_0x210(push: &proto::PushEvent, self_uin: u64, ts: u64, _seq: u64) -> Option<Value> {
    match push.sub_type {
        proto::SUB_0X210_FRIEND_REQUEST => {
            let info = proto::decode_friend_request(&push.content);
            // A friend request can be pushed more than once; the extra copies
            // carry no source UID and no comment. Drop those, so downstream
            // sees one event per request.
            if info.uid.is_empty() && info.message.is_empty() {
                return None;
            }
            Some(base(
                "friend_request",
                ts,
                self_uin,
                json!({
                    "initiator_id": uin_or_zero(&info.uid),
                    "initiator_uid": info.uid,
                    "comment": info.message,
                    "via": "",
                }),
            ))
        }
        proto::SUB_0X210_FRIEND_POKE => {
            let poke = proto::decode_friend_poke(&push.content);
            if poke.sender_uin == 0 && poke.target_uin == 0 {
                return None;
            }
            // The grey tip templates carry the real actor; fromUin is often 0.
            let sent_by_self =
                poke.sender_uin == self_uin || (poke.sender_uin == 0 && push.from_uin == self_uin);
            let peer = if sent_by_self {
                poke.target_uin
            } else {
                poke.sender_uin
            };
            if peer == 0 {
                return None;
            }
            Some(base(
                "friend_nudge",
                ts,
                self_uin,
                json!({
                    "user_id": peer,
                    "is_self_send": sent_by_self,
                    "is_self_receive": !sent_by_self && poke.target_uin == self_uin,
                    "display_action": poke.action,
                    "display_suffix": poke.suffix,
                    "display_action_img_url": poke.action_img,
                }),
            ))
        }
        proto::SUB_0X210_FRIEND_RECALL | proto::SUB_0X210_FRIEND_RECALL_SELF => {
            let by_self = push.sub_type == proto::SUB_0X210_FRIEND_RECALL_SELF;
            let info = proto::decode_friend_recall(&push.content, by_self);
            let peer = uin_or_zero(&info.peer_uid);
            let ts = if info.time > 0 { info.time as u64 } else { ts };
            let recall_seq = if info.seq > 0 {
                info.seq
            } else {
                crate::state::lookup_msg_seq(peer as u32, info.msg_id).unwrap_or(0)
            };
            Some(base(
                "message_recall",
                ts,
                self_uin,
                json!({
                    "message_scene": "friend",
                    "peer_id": peer,
                    "sender_id": peer,
                    "message_seq": recall_seq,
                    "operator_id": peer,
                    "display_suffix": "",
                }),
            ))
        }
        _ => None,
    }
}

fn event_0x2dc(push: &proto::PushEvent, self_uin: u64, ts: u64, _seq: u64) -> Option<Value> {
    match push.sub_type {
        proto::SUB_0X2DC_GROUP_MUTE => {
            let mute = proto::decode_group_mute(&push.content);
            let group_id = if mute.group_id > 0 {
                mute.group_id
            } else {
                push.group_id
            };
            if group_id == 0 {
                return None;
            }
            let operator = uin_or_zero(&mute.operator_uid);
            if mute.target_uid.is_empty() {
                return Some(base(
                    "group_whole_mute",
                    ts,
                    self_uin,
                    json!({
                        "group_id": group_id,
                        "operator_id": operator,
                        "is_mute": mute.duration > 0,
                    }),
                ));
            }
            Some(base(
                "group_mute",
                ts,
                self_uin,
                json!({
                    "group_id": group_id,
                    "user_id": uin_or_zero(&mute.target_uid),
                    "duration": if mute.duration == u32::MAX { i32::MAX as i64 } else { mute.duration as i64 },
                    "operator_id": operator,
                }),
            ))
        }
        proto::SUB_0X2DC_GROUP_ESSENCE => {
            let ess = proto::decode_group_essence(&push.content);
            let group_id = if ess.group_id > 0 {
                ess.group_id
            } else {
                push.group_id
            };
            if group_id == 0 {
                return None;
            }
            Some(base(
                "group_essence_message_change",
                ts,
                self_uin,
                json!({
                    "group_id": group_id,
                    "message_seq": ess.msg_seq,
                    "operator_id": ess.operator_uin,
                    "is_set": ess.is_set,
                }),
            ))
        }
        proto::SUB_0X2DC_GROUP_RECALL => {
            let info = proto::decode_group_recall(&push.content);
            let group_id = if info.group_id > 0 {
                info.group_id
            } else {
                push.group_id
            };
            if group_id == 0 {
                return None;
            }
            let ts = if info.time > 0 { info.time as u64 } else { ts };
            Some(base(
                "message_recall",
                ts,
                self_uin,
                json!({
                    "message_scene": "group",
                    "peer_id": group_id,
                    "sender_id": uin_or_zero(&info.author_uid),
                    "message_seq": info.seq,
                    "operator_id": uin_or_zero(&info.operator_uid),
                    "display_suffix": "",
                }),
            ))
        }
        proto::SUB_0X2DC_REACTION => {
            if proto::notify_discriminator(&push.content) == proto::SUBTYPE16_GROUP_NAME_CHANGE {
                let info = proto::decode_group_name_change(&push.content);
                let group_id = if info.group_id > 0 {
                    info.group_id
                } else {
                    push.group_id
                };
                if group_id == 0 || info.name.is_empty() {
                    return None;
                }
                return Some(base(
                    "group_name_change",
                    ts,
                    self_uin,
                    json!({
                        "group_id": group_id,
                        "new_group_name": info.name,
                        "operator_id": uin_or_zero(&info.operator_uid),
                    }),
                ));
            }
            let info = proto::decode_group_reaction(&push.content);
            let group_id = if info.group_id > 0 {
                info.group_id
            } else {
                push.group_id
            };
            if group_id == 0 || info.code.is_empty() {
                return None;
            }
            Some(base(
                "group_message_reaction",
                ts,
                self_uin,
                json!({
                    "group_id": group_id,
                    "user_id": uin_or_zero(&info.operator_uid),
                    "message_seq": info.seq,
                    "face_id": info.code,
                    "reaction_type": "emoji",
                    "is_add": info.is_add,
                }),
            ))
        }
        proto::SUB_0X2DC_GREY_TIP => {
            let info = proto::decode_group_nudge(&push.content);
            let group_id = if info.group_id > 0 {
                info.group_id
            } else {
                push.group_id
            };
            if group_id == 0 || (info.sender_uin == 0 && info.target_uin == 0) {
                return None;
            }
            Some(base(
                "group_nudge",
                ts,
                self_uin,
                json!({
                    "group_id": group_id,
                    "sender_id": info.sender_uin,
                    "receiver_id": info.target_uin,
                    "display_action": info.action,
                    "display_suffix": info.suffix,
                    "display_action_img_url": info.action_img,
                }),
            ))
        }
        _ => None,
    }
}

fn file_upload(push: &proto::PushEvent, self_uin: u64, ts: u64, seq: u64) -> Option<Value> {
    let _ = seq;
    if push.msg_type == proto::PKG_PRIVATE_FILE_MESSAGE {
        let file = proto::decode_private_file(&push.content);
        if file.file_name.is_empty() && file.file_id.is_empty() {
            return None;
        }
        let peer = push.from_uin;
        return Some(base(
            "friend_file_upload",
            ts,
            self_uin,
            json!({
                "user_id": peer,
                "file_id": file.file_id,
                "file_name": file.file_name,
                "file_size": file.file_size,
                "file_hash": file.file_hash,
                "is_self": peer == self_uin,
            }),
        ));
    }
    let file = proto::decode_group_file_elem(&push.rich)?;
    let group_id = push.group_id;
    if group_id == 0 {
        return None;
    }
    Some(base(
        "group_file_upload",
        ts,
        self_uin,
        json!({
            "group_id": group_id,
            "user_id": push.from_uin,
            "file_id": file.file_id,
            "file_name": file.file_name,
            "file_size": file.file_size,
        }),
    ))
}

fn group_admin_change(push: &proto::PushEvent, self_uin: u64, ts: u64, _seq: u64) -> Option<Value> {
    let info = proto::decode_group_admin(&push.content);
    let group_id = if info.group_id > 0 {
        info.group_id
    } else {
        push.group_id
    };
    if group_id == 0 || info.admin_uid.is_empty() {
        return None;
    }
    Some(base(
        "group_admin_change",
        ts,
        self_uin,
        json!({
            "group_id": group_id,
            "user_id": uin_or_zero(&info.admin_uid),
            "operator_id": 0,
            "is_set": info.is_set,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_keep_known_types_only() {
        let out =
            segments_of(r#"[{"type":"text","data":{"text":"hi"}},{"type":"weird","data":{}}]"#);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["type"], "text");
    }

    #[test]
    fn identity_cache_roundtrip() {
        remember("u_test", 4242);
        assert_eq!(uin_of("u_test"), 4242);
        assert_eq!(uin_of("u_missing"), 0);
    }
}
