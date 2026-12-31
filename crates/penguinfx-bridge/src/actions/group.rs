//! Group info, member, admin, announcement-adjacent and request actions.

use crate::*;
use serde_json::{json, Map, Value};

pub(crate) fn member_json(x: &penguinfx_proto::MemberSummary) -> Value {
    let sex = match x.sex {
        1 => "male",
        2 => "female",
        _ => "unknown",
    };
    let flags: Map<String, Value> = x
        .raw_flags
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    let extra_flags: Map<String, Value> = x
        .extra_flags
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    json!({
        "user_id": x.uin,
        "uid": &x.uid,
        "nickname": &x.nickname,
        "card": &x.card,
        "title": &x.title,
        "permission": x.permission,
        "join_time": x.join_time,
        "last_sent_time": x.last_msg_time,
        "shut_up_timestamp": x.shut_up_time,
        "level": x.level,
        "level_infos": x.level_infos,
        "is_robot": false,
        "sex": sex,
        "age": x.age,
        "area": &x.area,
        "unfriendly": false,
        "card_changeable": true,
        "title_expire_time": x.title_expire_time,
        "member_flag": x.member_flag,
        "member_flag_ext": x.member_flag_ext,
        "member_flag_ext2": x.member_flag_ext2,
        "credit_level": x.credit_level,
        "vip_type": x.vip_type,
        "rich_flag": x.rich_flag,
        "extra_flags": extra_flags,
        "flags": flags,
        "admin_receive_verify": x.admin_receive_verify,
    })
}

pub(crate) fn enrich_member_profile(pid: u32, member: &mut penguinfx_proto::MemberSummary) {
    if member.uin == 0 {
        return;
    }
    let env = match oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xfe1_2",
        &penguinfx_proto::encode_user_profile_uin(member.uin),
    ) {
        Some(v) if v.error_code == 0 => v,
        _ => return,
    };
    let profile = match penguinfx_proto::decode_user_profile(&env.body) {
        Some(v) => v,
        None => return,
    };
    member.sex = profile.sex;
    member.age = profile.age;
    let area = [profile.country, profile.province, profile.city]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    member.area = area;
}

pub(crate) fn act_get_group_list() -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let req = penguinfx_proto::encode_group_list_request();
    let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0xfe5_2", &req).ok()?;
    if st != 0 {
        return None;
    }
    let env = penguinfx_proto::decode_envelope(&resp)?;
    let groups = penguinfx_proto::decode_group_list(&env.body);
    let items: Vec<Value> = groups
        .iter()
        .map(|g| {
            json!({
                "group_id": g.group_uin,
                "group_name": &g.group_name,
                "member_count": g.member_count,
                "max_member_count": g.member_max,
                "remark": &g.remark,
                "created_time": g.created_time,
                "description": &g.description,
            })
        })
        .collect();
    Some(json!({ "groups": items }))
}

pub(crate) fn act_get_group_member_list(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let mut token = String::new();
    let mut all = Vec::new();
    let mut page_group_id = gid;
    let mut page_field3 = 0u32;
    let mut page_member_change_seq = 0u32;
    let mut page_member_card_change_seq = 0u32;
    for _ in 0..20 {
        let req = penguinfx_proto::encode_member_list_request(gid, &token);
        let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0xfe7_3", &req).ok()?;
        if st != 0 {
            break;
        }
        let env = penguinfx_proto::decode_envelope(&resp)?;
        let page = penguinfx_proto::decode_member_list(&env.body);
        if page.members.is_empty() {
            break;
        }
        page_group_id = page.group_uin;
        page_field3 = page.field3;
        page_member_change_seq = page.member_change_seq;
        page_member_card_change_seq = page.member_card_change_seq;
        all.extend(page.members);
        if page.token.is_empty() {
            break;
        }
        token = page.token;
    }
    let items: Vec<Value> = all.iter().map(member_json).collect();
    Some(json!({
        "group_id": page_group_id,
        "member_count": all.len(),
        "server_field3": page_field3,
        "member_list_change_seq": page_member_change_seq,
        "member_card_change_seq": page_member_card_change_seq,
        "members": items,
    }))
}

pub(crate) fn act_get_group_member_info(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let uid: u32 = extract(body, "user_id")?.trim_matches('"').parse().ok()?;
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let mut token = String::new();
    for _ in 0..20 {
        let req = penguinfx_proto::encode_member_list_request(gid, &token);
        let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0xfe7_3", &req).ok()?;
        if st != 0 {
            return None;
        }
        let env = penguinfx_proto::decode_envelope(&resp)?;
        let page = penguinfx_proto::decode_member_list(&env.body);
        for mut x in page.members {
            if x.uin == uid {
                enrich_member_profile(pid, &mut x);
                if !x.uid.is_empty() {
                    if let Some(env4) = oidb_env(
                        pid,
                        "OidbSvcTrpcTcp.0xfe7_4",
                        &penguinfx_proto::encode_admin_receive_verify(gid, &x.uid),
                    ) {
                        if env4.error_code == 0 {
                            x.admin_receive_verify =
                                penguinfx_proto::decode_admin_receive_verify(&env4.body, &x.uid);
                        }
                    }
                }
                return Some(json!({ "member": member_json(&x) }));
            }
        }
        if page.token.is_empty() {
            break;
        }
        token = page.token;
    }
    None
}

pub(crate) fn resolve_uid(pid: u32, group_id: u32, user_id: u32) -> Option<String> {
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let mut token = String::new();
    for _ in 0..20 {
        let req = penguinfx_proto::encode_member_list_request(group_id, &token);
        let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0xfe7_3", &req).ok()?;
        if st != 0 {
            return None;
        }
        let env = penguinfx_proto::decode_envelope(&resp)?;
        let page = penguinfx_proto::decode_member_list(&env.body);
        for x in page.members {
            if x.uin == user_id {
                return Some(x.uid);
            }
        }
        if page.token.is_empty() {
            break;
        }
        token = page.token;
    }
    None
}

pub(crate) fn act_set_group_name(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let name = match extract(body, "group_name").or_else(|| extract(body, "name")) {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x89a_15",
        &penguinfx_proto::encode_set_group_name(gid, &name),
    )
}

pub(crate) fn act_set_whole_mute(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let on = extract(body, "enable")
        .or_else(|| extract(body, "is_mute"))
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(true);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x89a_0",
        &penguinfx_proto::encode_mute_all(gid, on),
    )
}

pub(crate) fn act_set_member_mute(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let uid: u32 = match extract(body, "user_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let dur: u32 = extract(body, "duration")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(0);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let target = match resolve_uid(pid, gid, uid) {
        Some(v) => v,
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x1253_1",
        &penguinfx_proto::encode_mute_member(gid, &target, dur),
    )
}

pub(crate) fn act_set_admin(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let uid: u32 = match extract(body, "user_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let on = extract(body, "enable")
        .or_else(|| extract(body, "is_admin"))
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(true);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let target = match resolve_uid(pid, gid, uid) {
        Some(v) => v,
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x1096_1",
        &penguinfx_proto::encode_set_admin(gid, &target, on),
    )
}

pub(crate) fn act_kick(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let uid: u32 = match extract(body, "user_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let reject = extract(body, "reject")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(false);
    let reason = extract(body, "reason").unwrap_or_default();
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let target = match resolve_uid(pid, gid, uid) {
        Some(v) => v,
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x8a0_1",
        &penguinfx_proto::encode_kick_member(gid, &target, reject, &reason),
    )
}

pub(crate) fn act_essence(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let seq: u32 = match extract(body, "sequence").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let rnd: u32 = extract(body, "random")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(0);
    let on = extract(body, "enable")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(true);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        &format!("OidbSvcTrpcTcp.0xeac_{}", if on { 1 } else { 2 }),
        &penguinfx_proto::encode_essence(gid, seq, rnd, on),
    )
}

pub(crate) fn act_reaction(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let seq: u32 = match extract(body, "sequence").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let code = match extract(body, "code").or_else(|| extract(body, "reaction")) {
        Some(v) => v,
        None => return false,
    };
    let on = extract(body, "is_set")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(true);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        &format!("OidbSvcTrpcTcp.0x9082_{}", if on { 1 } else { 2 }),
        &penguinfx_proto::encode_reaction(gid, seq, &code, on),
    )
}

pub(crate) fn act_poke(body: &str) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let group: u32 = extract(body, "group_id")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(0);
    let target: u32 = extract(body, "user_id")
        .or_else(|| extract(body, "target_id"))
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(group);
    let req = if group != 0 {
        penguinfx_proto::encode_poke(target, group, 0, 0)
    } else {
        penguinfx_proto::encode_poke(target, 0, target, 0)
    };
    oidb_ok(pid, "OidbSvcTrpcTcp.0xed3_1", &req)
}

pub(crate) fn act_essence_list(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let page_index = extract(body, "page_index")
        .and_then(|v| v.trim_matches('"').parse::<u32>().ok())
        .unwrap_or(0);
    let page_size = extract(body, "page_size")
        .and_then(|v| v.trim_matches('"').parse::<u32>().ok())
        .unwrap_or(50)
        .clamp(1, 50);
    let pid: u32 = qq_pid().parse().ok()?;
    let action = webnotice::NoticeAction::Essence {
        group_id: gid,
        page_index: page_index as i64,
        page_size: page_size as i64,
    };
    notice_request(pid, action)
}

pub(crate) fn act_set_group_avatar(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let path = match avatar_source(body) {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut m = match mojo::Mojo::connect(pid, "control") {
        Ok(v) => v,
        Err(_) => return false,
    };
    let uin = match m.wait_login() {
        Some(v) if v > 0 => v,
        _ => return false,
    };
    let data = match load_uri(&path) {
        Some(v) => v,
        None => return false,
    };
    let ext = penguinfx_proto::encode_group_avatar_extra(gid);
    upload_avatar(pid, uin, &data, 3000, &ext)
}

pub(crate) fn act_member_card(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let uid: u32 = match extract(body, "user_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let card = extract(body, "card")
        .or_else(|| extract(body, "name"))
        .unwrap_or_default();
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let target = match resolve_uid(pid, gid, uid) {
        Some(v) => v,
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x8fc_3",
        &penguinfx_proto::encode_member_card(gid, &target, &card),
    )
}

pub(crate) fn act_member_title(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let uid: u32 = match extract(body, "user_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let title = extract(body, "title")
        .or_else(|| extract(body, "special_title"))
        .unwrap_or_default();
    let expire: i32 = extract(body, "expire_time")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(-1);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let target = match resolve_uid(pid, gid, uid) {
        Some(v) => v,
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x8fc_2",
        &penguinfx_proto::encode_member_title(gid, &target, &title, expire),
    )
}

pub(crate) fn act_get_group_info(body: &str) -> Option<Value> {
    let gid: u64 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let req = penguinfx_proto::encode_group_detail_request(gid);
    let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0x88d_0", &req).ok()?;
    if st != 0 {
        return None;
    }
    let env = penguinfx_proto::decode_envelope(&resp)?;
    let g = penguinfx_proto::decode_group_detail(&env.body)?;
    let mut description = String::new();
    let mut remark = String::new();
    if let Some(list_env) = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xfe5_2",
        &penguinfx_proto::encode_group_list_request(),
    ) {
        if list_env.error_code == 0 {
            for item in penguinfx_proto::decode_group_list(&list_env.body) {
                if item.group_uin as u64 == gid {
                    description = item.description;
                    remark = item.remark;
                    break;
                }
            }
        }
    }
    Some(json!({
        "group_id": g.group_uin,
        "group_name": &g.name,
        "member_count": g.member_count,
        "max_member_count": g.max_member_count,
        "owner_id": &g.owner_uid,
        "create_time": g.create_time,
        "level": g.level,
        "notice_preview": &g.notice_preview,
        "description": description,
        "remark": remark,
        "question": &g.question,
        "answer": &g.answer,
        "max_admin_count": g.max_admin_count,
        "shut_up_all_timestamp": g.shut_up_all_timestamp,
        "privilege_flag": g.privilege_flag,
        "group_flag_ext4": g.group_flag_ext4,
        "add_type": g.add_type,
        "last_sequence": g.last_sequence,
        "last_message_time": g.last_message_time,
        "no_finger_open": g.no_finger_open,
        "no_code_finger_open": g.no_code_finger_open,
    }))
}

/// True when the logged-in account owns the group, in which case quitting
/// makes QQ disband it. The server only tells the actor "you left", so the
/// disband event has to be produced here.
pub(crate) fn quit_group_owner(body: &str) -> bool {
    let gid: u32 =
        match extract(body, "group_id").and_then(|v| v.trim().trim_matches('"').parse().ok()) {
            Some(v) => v,
            None => return false,
        };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let req = penguinfx_proto::encode_group_detail_request(gid as u64);
    let mut m = match mojo::Mojo::connect(pid, "control") {
        Ok(v) => v,
        Err(_) => return false,
    };
    let (st, _msg, resp) = match m.send("OidbSvcTrpcTcp.0x88d_0", &req) {
        Ok(v) => v,
        Err(_) => return false,
    };
    if st != 0 {
        return false;
    }
    let env = match penguinfx_proto::decode_envelope(&resp) {
        Some(v) => v,
        None => return false,
    };
    let g = match penguinfx_proto::decode_group_detail(&env.body) {
        Some(v) => v,
        None => return false,
    };
    let self_uin = crate::session::login_state().map(|(u, _)| u).unwrap_or(0);
    self_uin > 0 && crate::milky::uin_of(&g.owner_uid) == self_uin
}

pub(crate) fn act_quit_group(body: &str) -> bool {
    let gid: u32 =
        match extract(body, "group_id").and_then(|v| v.trim().trim_matches('"').parse().ok()) {
            Some(v) => v,
            None => return false,
        };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x1097_1",
        &penguinfx_proto::encode_quit_group(gid),
    )
}

pub(crate) fn group_request_type(event_type: u32) -> Option<&'static str> {
    match event_type {
        1 => Some("join_request"),
        2 | 22 => Some("invited_join_request"),
        _ => None,
    }
}

pub(crate) fn group_request_state(state: u32) -> &'static str {
    match state {
        1 => "pending",
        2 => "accepted",
        3 => "rejected",
        4 => "ignored",
        _ => "pending",
    }
}

pub(crate) fn fetch_group_requests(
    pid: u32,
    filtered: bool,
    count: u32,
    cursor: u64,
) -> penguinfx_proto::GroupRequestPage {
    let env = match oidb_env(
        pid,
        &format!("OidbSvcTrpcTcp.0x10c0_{}", if filtered { 2 } else { 1 }),
        &penguinfx_proto::encode_group_request_list(count, cursor, filtered),
    ) {
        Some(v) => v,
        None => {
            return penguinfx_proto::GroupRequestPage {
                requests: Vec::new(),
                cursor: 0,
                latest_seq: 0,
            }
        }
    };
    if env.error_code != 0 {
        return penguinfx_proto::GroupRequestPage {
            requests: Vec::new(),
            cursor: 0,
            latest_seq: 0,
        };
    }
    penguinfx_proto::decode_group_request_page(&env.body, filtered)
}

pub(crate) fn act_group_notifications(body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let limit: u32 = extract(body, "limit")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(20)
        .min(100);
    let filtered = extract(body, "is_filtered")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(false);
    let cursor: u64 = extract(body, "start_notification_seq")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(0);
    let page = fetch_group_requests(pid, filtered, limit, cursor);
    let mut reqs = page.requests;
    reqs.sort_by(|a, b| b.sequence.cmp(&a.sequence));
    reqs.truncate(limit as usize);
    let mut items = Vec::new();
    let mut last_seq = None;
    for r in &reqs {
        let ty = match group_request_type(r.event_type) {
            Some(v) => v,
            None => continue,
        };
        let initiator = if ty == "join_request" {
            &r.target
        } else {
            &r.invitor
        };
        let initiator_id = if initiator.uin > 0 {
            initiator.uin
        } else {
            r.target.uin
        };
        items.push(json!({
            "type": ty,
            "group_id": r.group_id,
            "group_name": &r.group_name,
            "notification_seq": r.sequence,
            "event_type": r.event_type,
            "is_filtered": r.filtered,
            "initiator_id": initiator_id,
            "initiator_uid": &initiator.uid,
            "initiator_name": &initiator.name,
            "state": group_request_state(r.state),
            "target_user_id": r.target.uin,
            "target_uid": &r.target.uid,
            "target_name": &r.target.name,
            "invitor_user_id": r.invitor.uin,
            "invitor_uid": &r.invitor.uid,
            "invitor_name": &r.invitor.name,
            "operator_id": r.operator.uin,
            "operator_uid": &r.operator.uid,
            "operator_name": &r.operator.name,
            "field9": &r.field9,
            "operate_trans_info": hex_upper(&r.operate_trans_info),
            "comment": &r.comment,
        }));
        last_seq = Some(r.sequence);
    }
    let next = if page.cursor > 0 {
        Some(page.cursor)
    } else {
        last_seq.map(|v| v.saturating_sub(1))
    };
    Some(json!({
        "notifications": items,
        "next_notification_seq": next,
    }))
}

pub(crate) fn act_group_request(body: &str, approve: bool, invitation: bool) -> bool {
    let gid: u32 =
        match extract(body, "group_id").and_then(|v| v.trim().trim_matches('"').parse().ok()) {
            Some(v) => v,
            None => return false,
        };
    let seq: u64 = match extract(body, "notification_seq")
        .or_else(|| extract(body, "invitation_seq"))
        .or_else(|| extract(body, "sequence"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
    {
        Some(v) => v,
        None => return false,
    };
    let filtered = extract(body, "is_filtered")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(false);
    let reason = extract(body, "reason")
        .map(|v| v.trim().trim_matches('"').to_string())
        .unwrap_or_default();
    let event_type = if invitation {
        2
    } else {
        match extract(body, "notification_type")
            .map(|v| v.trim().trim_matches('"').to_string())
            .as_deref()
        {
            Some("invited_join_request") => 22,
            Some("join_request") => 1,
            _ => 1,
        }
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        &format!("OidbSvcTrpcTcp.0x10c8_{}", if filtered { 2 } else { 1 }),
        &penguinfx_proto::encode_group_request_action(
            seq, event_type, gid, approve, filtered, &reason,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_json_keeps_types_and_dynamic_flags() {
        let member = penguinfx_proto::MemberSummary {
            uin: 10001,
            uid: "u".to_string(),
            nickname: "n".to_string(),
            card: "c".to_string(),
            title: "t".to_string(),
            permission: 1,
            join_time: 2,
            last_msg_time: 3,
            shut_up_time: 4,
            level: 5,
            sex: 2,
            age: 20,
            area: "a".to_string(),
            level_infos: vec![1, 2],
            title_expire_time: 6,
            member_flag: Some(7),
            member_flag_ext: None,
            member_flag_ext2: Some(0),
            credit_level: Some(8),
            vip_type: None,
            rich_flag: Some(9),
            extra_flags: vec![(200, 1)],
            raw_flags: vec![(20, 3)],
            admin_receive_verify: Some(true),
        };
        let value = member_json(&member);
        assert_eq!(value["sex"], "female");
        assert_eq!(value["level_infos"], json!([1, 2]));
        assert_eq!(value["admin_receive_verify"], json!(true));
        assert_eq!(value["member_flag_ext"], Value::Null);
        assert_eq!(value["flags"]["20"], json!(3));
        assert_eq!(value["extra_flags"]["200"], json!(1));
    }
}
