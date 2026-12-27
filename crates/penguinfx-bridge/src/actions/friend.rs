//! Friend list/info/request actions and user profile.

use crate::*;
use serde_json::{json, Value};

fn friend_json(f: &penguinfx_proto::FriendSummary, category: Value) -> Value {
    let sex = match f.sex {
        1 => "male",
        2 => "female",
        _ => "unknown",
    };
    json!({
        "user_id": f.uin,
        "uid": &f.uid,
        "nickname": &f.nickname,
        "sex": sex,
        "sex_known": f.sex_known,
        "age": f.age,
        "age_known": f.age_known,
        "qid": &f.qid,
        "sign": &f.sign,
        "remark": &f.remark,
        "level": f.level,
        "level_known": f.level_known,
        "category": category,
    })
}

pub(crate) fn act_friend_list(body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let mut cookie: Vec<u8> = Vec::new();
    let mut all = Vec::new();
    let mut cats: Vec<penguinfx_proto::FriendCategory> = Vec::new();
    for _ in 0..20 {
        let env = oidb_env(
            pid,
            "OidbSvcTrpcTcp.0xfd4_1",
            &penguinfx_proto::encode_friend_list_request(&cookie),
        )?;
        if env.error_code != 0 {
            break;
        }
        let (mut page, mut page_cats, next) = penguinfx_proto::decode_friend_list(&env.body);
        if page.is_empty() {
            break;
        }
        all.append(&mut page);
        for c in page_cats.drain(..) {
            if let Some(existing) = cats.iter_mut().find(|x| x.id == c.id) {
                *existing = c;
            } else {
                cats.push(c);
            }
        }
        if next.is_empty() {
            break;
        }
        cookie = next;
    }
    let items: Vec<Value> = all
        .iter()
        .map(|f| {
            let category = cats
                .iter()
                .find(|c| c.id == f.category_id)
                .map(|c| json!({ "category_id": c.id, "category_name": &c.name }))
                .unwrap_or(Value::Null);
            friend_json(f, category)
        })
        .collect();
    let _ = body;
    Some(json!({ "friends": items }))
}

pub(crate) fn act_friend_info(body: &str) -> Option<Value> {
    let uid: u32 =
        extract(body, "user_id").and_then(|v| v.trim().trim_matches('"').parse().ok())?;
    let pid: u32 = qq_pid().parse().ok()?;
    let mut cookie: Vec<u8> = Vec::new();
    for _ in 0..20 {
        let env = oidb_env(
            pid,
            "OidbSvcTrpcTcp.0xfd4_1",
            &penguinfx_proto::encode_friend_list_request(&cookie),
        )?;
        if env.error_code != 0 {
            break;
        }
        let (page, cats, next) = penguinfx_proto::decode_friend_list(&env.body);
        for f in page {
            if f.uin == uid {
                let category = cats
                    .iter()
                    .find(|c| c.id == f.category_id)
                    .map(|c| json!({ "category_id": c.id, "category_name": &c.name }))
                    .unwrap_or(Value::Null);
                return Some(json!({ "friend": friend_json(&f, category) }));
            }
        }
        if next.is_empty() {
            break;
        }
        cookie = next;
    }
    None
}

pub(crate) fn act_friend_requests(body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let self_uin = m.wait_login()?;
    if self_uin == 0 {
        return None;
    }
    let self_uid = resolve_uid_any(pid, self_uin as u32).unwrap_or_default();
    let limit: u32 = extract(body, "limit")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(20)
        .min(100);
    let filtered = extract(body, "is_filtered")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(false);
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xd69_0",
        &penguinfx_proto::encode_friend_requests(limit, ""),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let reqs = penguinfx_proto::decode_friend_requests(&env.body);
    let items: Vec<Value> = reqs
        .iter()
        .map(|r| {
            json!({
                "time": r.req_time,
                "initiator_id": r.uin,
                "initiator_uid": &r.uid,
                "target_user_id": self_uin,
                "target_user_uid": &self_uid,
                "state": "pending",
                "comment": &r.msg,
                "via": &r.source,
                "is_filtered": filtered,
            })
        })
        .collect();
    Some(json!({ "requests": items }))
}

pub(crate) fn act_friend_request_action(body: &str, approve: bool) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let uid = extract(body, "initiator_uid")
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| {
            extract(body, "user_id")
                .and_then(|v| v.trim().trim_matches('"').parse::<u32>().ok())
                .and_then(|u| resolve_uid_any(pid, u))
        });
    let uid = match uid {
        Some(v) => v,
        None => return false,
    };
    let filtered = extract(body, "is_filtered")
        .map(|v| v.trim() != "false" && v.trim() != "0")
        .unwrap_or(false);
    if filtered {
        if approve {
            let mut m = match mojo::Mojo::connect(pid, "control") {
                Ok(v) => v,
                Err(_) => return false,
            };
            let self_uin = match m.wait_login() {
                Some(v) if v > 0 => v,
                _ => return false,
            };
            let self_uid = match resolve_uid_any(pid, self_uin as u32) {
                Some(v) => v,
                None => return false,
            };
            oidb_ok(
                pid,
                "OidbSvcTrpcTcp.0xd72_0",
                &penguinfx_proto::encode_filtered_friend_approve(&self_uid, &uid),
            )
        } else {
            oidb_ok(
                pid,
                "OidbSvcTrpcTcp.0xd69_0",
                &penguinfx_proto::encode_filtered_friend_reject(&uid),
            )
        }
    } else {
        oidb_ok(
            pid,
            "OidbSvcTrpcTcp.0xb5d_44",
            &penguinfx_proto::encode_friend_request_action(&uid, approve),
        )
    }
}

pub(crate) fn act_delete_friend(body: &str) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let user: u32 =
        match extract(body, "user_id").and_then(|v| v.trim().trim_matches('"').parse().ok()) {
            Some(v) => v,
            None => return false,
        };
    let uid = match resolve_uid_any(pid, user) {
        Some(v) => v,
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x126b_0",
        &penguinfx_proto::encode_delete_friend(&uid, false),
    )
}

pub(crate) fn act_profile_like(body: &str) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let user: u32 =
        match extract(body, "user_id").and_then(|v| v.trim().trim_matches('"').parse().ok()) {
            Some(v) => v,
            None => return false,
        };
    let uid = match resolve_uid_any(pid, user) {
        Some(v) => v,
        None => return false,
    };
    let count: u32 = extract(body, "count")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(1)
        .clamp(1, 20);
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x7e5_104",
        &penguinfx_proto::encode_profile_like(&uid, count),
    )
}

pub(crate) fn act_user_profile(body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let user: u32 =
        extract(body, "user_id").and_then(|v| v.trim().trim_matches('"').parse().ok())?;
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xfe1_2",
        &penguinfx_proto::encode_user_profile_uin(user),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let p = penguinfx_proto::decode_user_profile(&env.body)?;
    let sex = match p.sex {
        1 => "male",
        2 => "female",
        _ => "unknown",
    };
    Some(json!({
        "nickname": &p.nickname,
        "qid": &p.qid,
        "avatar": &p.avatar,
        "age": p.age,
        "sex": sex,
        "remark": &p.remark,
        "bio": &p.sign,
        "level": p.level,
        "country": &p.country,
        "province": &p.province,
        "city": &p.city,
        "school": &p.college,
        "email": &p.email,
        "phone": &p.phone,
        "birthday": {
            "year": p.birthday_year,
            "month": p.birthday_month,
            "day": p.birthday_day,
        },
        "reg_time": p.reg_time,
        "vip_flag": p.vip_flag,
        "vip_level": p.vip_level,
        "svip_flag": p.svip_flag,
        "year_vip_flag": p.year_vip_flag,
        "qidian_master": p.qidian_master,
        "qidian_crew": p.qidian_crew,
        "status": p.status,
        "ext_status": p.ext_status,
        "custom_status": {
            "face_id": p.custom_status_face,
            "wording": &p.custom_status_msg,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_json_keeps_api_shape() {
        let friend = penguinfx_proto::FriendSummary {
            uin: 10001,
            uid: "u_test".to_string(),
            nickname: "nick".to_string(),
            remark: "remark".to_string(),
            category_id: 2,
            qid: "qid".to_string(),
            sign: "sign".to_string(),
            sex: 1,
            age: 20,
            level: 5,
            sex_known: true,
            age_known: false,
            level_known: true,
        };
        let value = friend_json(
            &friend,
            json!({ "category_id": 2, "category_name": "friends" }),
        );
        assert_eq!(value["user_id"], 10001);
        assert_eq!(value["uid"], "u_test");
        assert_eq!(value["sex"], "male");
        assert_eq!(value["age_known"], false);
        assert_eq!(value["category"]["category_name"], "friends");
    }
}
