//! Friends, profiles, friend/group requests and forwarded-message helpers.

use crate::*;

pub struct FriendSummary {
    pub uin: u32,
    pub uid: String,
    pub nickname: String,
    pub remark: String,
    pub category_id: u32,
    pub qid: String,
    pub sign: String,
    pub sex: u32,
    pub age: u32,
    pub level: u32,
    pub sex_known: bool,
    pub age_known: bool,
    pub level_known: bool,
}

pub struct FriendCategory {
    pub id: u32,
    pub name: String,
    pub member_count: u32,
    pub sort_id: u32,
}

pub struct UserProfile {
    pub uin: u32,
    pub uid: String,
    pub nickname: String,
    pub remark: String,
    pub qid: String,
    pub sign: String,
    pub avatar: String,
    pub sex: u32,
    pub age: u32,
    pub level: u32,
    pub country: String,
    pub province: String,
    pub city: String,
    pub college: String,
    pub email: String,
    pub phone: String,
    pub birthday_year: u32,
    pub birthday_month: u32,
    pub birthday_day: u32,
    pub reg_time: u32,
    pub vip_flag: u32,
    pub vip_level: u32,
    pub svip_flag: u32,
    pub year_vip_flag: u32,
    pub qidian_master: u32,
    pub qidian_crew: u32,
    pub status: u32,
    pub ext_status: u32,
    pub custom_status_face: u32,
    pub custom_status_msg: String,
}

pub struct FriendRequestInfo {
    pub uid: String,
    pub uin: u32,
    pub nick: String,
    pub source: String,
    pub reason: String,
    pub msg: String,
    pub group_code: String,
    pub req_time: u32,
}

pub struct GroupRequestUser {
    pub uid: String,
    pub uin: u32,
    pub name: String,
}

pub struct GroupRequestPage {
    pub requests: Vec<GroupRequestInfo>,
    pub cursor: u64,
    pub latest_seq: u64,
}

pub struct GroupRequestInfo {
    pub sequence: u64,
    pub event_type: u32,
    pub state: u32,
    pub group_id: u32,
    pub group_name: String,
    pub target: GroupRequestUser,
    pub invitor: GroupRequestUser,
    pub operator: GroupRequestUser,
    pub comment: String,
    pub field9: String,
    pub operate_trans_info: Vec<u8>,
    pub filtered: bool,
}

pub struct ForwardNode {
    pub sequence: u32,
    pub time: u32,
    pub sender_uin: u32,
    pub sender_name: String,
    pub text: String,
}

pub(crate) fn friend_req_item(kind: u32, nums: &[u32]) -> Vec<u8> {
    let mut item = Vec::new();
    uint32(1, kind, &mut item);
    bytes(2, &number_list(nums), &mut item);
    item
}

pub fn encode_friend_list_request(cookie: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    uint32(2, 300, &mut body);
    uint32(4, 0, &mut body);
    uint32(6, 1, &mut body);
    uint32(7, 0x7fff_ffff, &mut body);
    if !cookie.is_empty() {
        bytes(5, cookie, &mut body);
    }
    bytes(
        10001,
        &friend_req_item(1, &[103, 102, 20002, 27394, 20009, 20037, 105]),
        &mut body,
    );
    bytes(10001, &friend_req_item(4, &[100, 101, 102]), &mut body);
    for n in [13578u32, 13579, 13573, 13572, 13568] {
        uint32(10002, n, &mut body);
    }
    uint32(10003, 4051, &mut body);
    encode_envelope(OidbCmd::FriendList, 1, &body)
}

pub(crate) fn decode_friend_props(
    layer1: &[u8],
    nickname: &mut String,
    remark: &mut String,
    qid: &mut String,
    sign: &mut String,
    sex: &mut u32,
    age: &mut u32,
    level: &mut u32,
    sex_known: &mut bool,
    age_known: &mut bool,
    level_known: &mut bool,
) {
    for_each_field(layer1, |f, w, _v, d| {
        if f == 1 && w == 2 {
            let mut key = 0u32;
            let mut val = 0u64;
            for_each_field(d, |f2, w2, v2, _d2| match (f2, w2) {
                (1, 0) => key = v2 as u32,
                (2, 0) => val = v2,
                _ => {}
            });
            match key {
                20009 => {
                    *sex = val as u32;
                    *sex_known = true;
                }
                20037 => {
                    *age = val as u32;
                    *age_known = true;
                }
                105 => {
                    *level = val as u32;
                    *level_known = true;
                }
                _ => {}
            }
        } else if f == 2 && w == 2 {
            let mut code = 0u32;
            let mut val: &[u8] = &[];
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 0) => code = v2 as u32,
                (2, 2) => val = d2,
                _ => {}
            });
            match code {
                20002 => *nickname = String::from_utf8_lossy(val).to_string(),
                103 => *remark = String::from_utf8_lossy(val).to_string(),
                27394 => *qid = String::from_utf8_lossy(val).to_string(),
                102 => *sign = String::from_utf8_lossy(val).to_string(),
                _ => {}
            }
        }
    });
}

pub fn decode_friend_list(b: &[u8]) -> (Vec<FriendSummary>, Vec<FriendCategory>, Vec<u8>) {
    let mut friends = Vec::new();
    let mut categories = Vec::new();
    let mut cookie = Vec::new();
    for_each_field(b, |f, w, _v, d| match (f, w) {
        (2, 2) => cookie = d.to_vec(),
        (101, 2) => {
            let mut fr = FriendSummary {
                uin: 0,
                uid: String::new(),
                nickname: String::new(),
                remark: String::new(),
                category_id: 0,
                qid: String::new(),
                sign: String::new(),
                sex: 0,
                age: 0,
                level: 0,
                sex_known: false,
                age_known: false,
                level_known: false,
            };
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 2) => fr.uid = String::from_utf8_lossy(d2).to_string(),
                (2, 0) => fr.category_id = v2 as u32,
                (3, 0) => fr.uin = v2 as u32,
                (10001, 2) => {
                    let mut kind = 0u32;
                    let mut layer: &[u8] = &[];
                    for_each_field(d2, |f3, w3, v3, d3| match (f3, w3) {
                        (1, 0) => kind = v3 as u32,
                        (2, 2) => layer = d3,
                        _ => {}
                    });
                    if kind == 1 {
                        decode_friend_props(
                            layer,
                            &mut fr.nickname,
                            &mut fr.remark,
                            &mut fr.qid,
                            &mut fr.sign,
                            &mut fr.sex,
                            &mut fr.age,
                            &mut fr.level,
                            &mut fr.sex_known,
                            &mut fr.age_known,
                            &mut fr.level_known,
                        );
                    }
                }
                _ => {}
            });
            if fr.nickname.is_empty() {
                fr.nickname = fr.uin.to_string();
            }
            friends.push(fr);
        }
        (102, 2) => {
            let mut c = FriendCategory {
                id: 0,
                name: String::new(),
                member_count: 0,
                sort_id: 0,
            };
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 0) => c.id = v2 as u32,
                (2, 2) => c.name = String::from_utf8_lossy(d2).to_string(),
                (3, 0) => c.member_count = v2 as u32,
                (4, 0) => c.sort_id = v2 as u32,
                _ => {}
            });
            categories.push(c);
        }
        _ => {}
    });
    (friends, categories, cookie)
}

pub(crate) fn profile_keys() -> Vec<u8> {
    let mut keys = Vec::new();
    for k in [
        20002u32, 27394, 20009, 20031, 101, 103, 102, 20020, 20003, 20026, 105, 27372, 27406, 20037,
    ] {
        let mut item = Vec::new();
        uint32(1, k, &mut item);
        bytes(3, &item, &mut keys);
    }
    keys
}

pub fn encode_user_profile_uin(uin: u32) -> Vec<u8> {
    let mut body = Vec::new();
    uint32(1, uin, &mut body);
    body.extend_from_slice(&profile_keys());
    encode_envelope_reserved(OidbCmd::UserProfile, 2, 1, &body)
}

pub fn encode_user_profile_uid(uid: &str) -> Vec<u8> {
    let mut body = Vec::new();
    string(1, uid, &mut body);
    body.extend_from_slice(&profile_keys());
    encode_envelope_reserved(OidbCmd::SetProfile, 2, 0, &body)
}

pub fn decode_user_profile(b: &[u8]) -> Option<UserProfile> {
    let mut body: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            body = Some(d);
        }
    });
    let body = body?;
    let mut p = UserProfile {
        uin: 0,
        uid: String::new(),
        nickname: String::new(),
        remark: String::new(),
        qid: String::new(),
        sign: String::new(),
        avatar: String::new(),
        sex: 0,
        age: 0,
        level: 0,
        country: String::new(),
        province: String::new(),
        city: String::new(),
        college: String::new(),
        email: String::new(),
        phone: String::new(),
        birthday_year: 0,
        birthday_month: 0,
        birthday_day: 0,
        reg_time: 0,
        vip_flag: 0,
        vip_level: 0,
        svip_flag: 0,
        year_vip_flag: 0,
        qidian_master: 0,
        qidian_crew: 0,
        status: 0,
        ext_status: 0,
        custom_status_face: 0,
        custom_status_msg: String::new(),
    };
    for_each_field(body, |f, w, v, d| match (f, w) {
        (1, 2) => p.uid = String::from_utf8_lossy(d).to_string(),
        (3, 0) => p.uin = v as u32,
        (2, 2) => {
            for_each_field(d, |f2, w2, _v2, d2| match (f2, w2) {
                (1, 2) => {
                    let mut key = 0u32;
                    let mut val = 0u64;
                    for_each_field(d2, |f3, w3, v3, _d3| match (f3, w3) {
                        (1, 0) => key = v3 as u32,
                        (2, 0) => val = v3,
                        _ => {}
                    });
                    match key {
                        20009 => p.sex = val as u32,
                        20037 => p.age = val as u32,
                        105 => p.level = val as u32,
                        20026 => p.reg_time = val as u32,
                        41756 => {
                            p.vip_flag = (val & 1) as u32;
                            p.year_vip_flag = ((val >> 1) & 1) as u32;
                            p.svip_flag = ((val >> 8) & 1) as u32;
                        }
                        41757 => {
                            let mask = (val & 0xfff) as u32;
                            p.vip_level = if mask != 0 {
                                32 - mask.leading_zeros()
                            } else {
                                0
                            };
                        }
                        42241 => {
                            if val == 1 {
                                p.vip_level = p.vip_level.max(1);
                            }
                        }
                        40410 => p.qidian_crew = val as u32,
                        42031 => p.qidian_master = val as u32,
                        27372 => {
                            // QQ 的在线状态字：低 8 位是基础状态，高 16 位是扩展状态。
                            // <=10 时服务端直接给基础状态码；否则组合成扩展状态。
                            if val <= 10 {
                                p.status = (val as u32) * 10;
                                p.ext_status = 0;
                            } else {
                                // 与 SnowLuma 的 unpackStatusWord 一致：
                                // status 固定为基础状态 10，扩展状态放在 ext_status。
                                p.status = 10;
                                p.ext_status = ((val & 0xff00) + ((val >> 16) & 0xff)) as u32;
                            }
                        }
                        _ => {}
                    }
                }
                (2, 2) => {
                    let mut code = 0u32;
                    let mut val: &[u8] = &[];
                    for_each_field(d2, |f3, w3, v3, d3| match (f3, w3) {
                        (1, 0) => code = v3 as u32,
                        (2, 2) => val = d3,
                        _ => {}
                    });
                    match code {
                        20002 => p.nickname = String::from_utf8_lossy(val).to_string(),
                        103 => p.remark = String::from_utf8_lossy(val).to_string(),
                        102 => p.sign = String::from_utf8_lossy(val).to_string(),
                        27394 => p.qid = String::from_utf8_lossy(val).to_string(),
                        20003 => p.country = String::from_utf8_lossy(val).to_string(),
                        20004 => p.province = String::from_utf8_lossy(val).to_string(),
                        20020 => p.city = String::from_utf8_lossy(val).to_string(),
                        20021 => p.college = String::from_utf8_lossy(val).to_string(),
                        20011 => p.email = String::from_utf8_lossy(val).to_string(),
                        20016 => p.phone = String::from_utf8_lossy(val).to_string(),
                        20031 => {
                            if val.len() == 4 {
                                p.birthday_year = ((val[0] as u32) << 8) | val[1] as u32;
                                p.birthday_month = val[2] as u32;
                                p.birthday_day = val[3] as u32;
                            }
                        }
                        27406 => {
                            for_each_field(val, |f4, w4, v4, d4| match (f4, w4) {
                                (1, 0) => p.custom_status_face = v4 as u32,
                                (2, 2) => {
                                    p.custom_status_msg = String::from_utf8_lossy(d4).to_string()
                                }
                                _ => {}
                            });
                        }
                        101 => {
                            let mut url = String::new();
                            for_each_field(val, |f4, w4, _v4, d4| {
                                if f4 == 5 && w4 == 2 {
                                    url = String::from_utf8_lossy(d4).to_string();
                                }
                            });
                            if !url.is_empty() {
                                p.avatar = format!("{}640", url);
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            });
        }
        _ => {}
    });
    Some(p)
}

pub struct CustomFaceList {
    pub ret_code: u32,
    pub message: String,
    pub face_ids: Vec<String>,
}

/// Faceroam.OpReq opType=1 — 拉取当前账号收藏表情 id 列表。
/// 这是 raw trpc 服务，不走 OIDB 信封。
pub fn encode_custom_face_list_request(uin: u64) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, 1, &mut inner);
    string(2, "10.0.26200", &mut inner);
    string(3, "9.9.28-46928", &mut inner);

    let mut out = Vec::new();
    bytes(1, &inner, &mut out);
    uint64(2, uin, &mut out);
    uint32(3, 1, &mut out);
    uint32(6, 1, &mut out);
    out
}

pub fn decode_custom_face_list(b: &[u8]) -> CustomFaceList {
    let mut out = CustomFaceList {
        ret_code: 0,
        message: String::new(),
        face_ids: Vec::new(),
    };
    for_each_field(b, |f, w, v, d| match (f, w) {
        (1, 0) => out.ret_code = v as u32,
        (2, 2) => out.message = String::from_utf8_lossy(d).to_string(),
        (4, 2) => {
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    out.face_ids.push(String::from_utf8_lossy(d2).to_string());
                }
            });
        }
        _ => {}
    });
    out
}

pub fn encode_friend_requests(count: u32, cookie: &str) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, count, &mut inner);
    string(2, cookie, &mut inner);
    let mut body = Vec::new();
    uint32(1, 1, &mut body);
    bytes(2, &inner, &mut body);
    encode_envelope_reserved(OidbCmd::DoubtFriend, 0, 1, &body)
}

pub fn decode_friend_requests(b: &[u8]) -> Vec<FriendRequestInfo> {
    let mut list: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 2 && w == 2 {
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    list = Some(d2);
                }
            });
        }
    });
    let mut out = Vec::new();
    if let Some(list) = list {
        for_each_field(list, |f, w, _v, d| {
            if f != 1 || w != 2 {
                return;
            }
            let mut r = FriendRequestInfo {
                uid: String::new(),
                uin: 0,
                nick: String::new(),
                source: String::new(),
                reason: String::new(),
                msg: String::new(),
                group_code: String::new(),
                req_time: 0,
            };
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 0) => r.uin = v2 as u32,
                (1, 2) => r.uid = String::from_utf8_lossy(d2).to_string(),
                (2, 2) => r.nick = String::from_utf8_lossy(d2).to_string(),
                (5, 2) => r.msg = String::from_utf8_lossy(d2).to_string(),
                (6, 2) => r.source = String::from_utf8_lossy(d2).to_string(),
                (7, 2) => r.reason = String::from_utf8_lossy(d2).to_string(),
                (8, 0) => r.req_time = v2 as u32,
                (9, 0) => r.group_code = v2.to_string(),
                _ => {}
            });
            out.push(r);
        });
    }
    out
}

pub fn encode_friend_request_action(target_uid: &str, approve: bool) -> Vec<u8> {
    let mut body = Vec::new();
    uint32(1, if approve { 3 } else { 5 }, &mut body);
    string(2, target_uid, &mut body);
    encode_envelope_reserved(OidbCmd::FriendRequest, 44, 0, &body)
}

pub fn encode_filtered_friend_approve(self_uid: &str, target_uid: &str) -> Vec<u8> {
    let mut body = Vec::new();
    string(1, self_uid, &mut body);
    string(2, target_uid, &mut body);
    uint32(3, 0, &mut body);
    string(4, "", &mut body);
    encode_envelope_reserved(OidbCmd::DoubtApprove, 0, 0, &body)
}

pub fn encode_filtered_friend_reject(target_uid: &str) -> Vec<u8> {
    let mut inner = Vec::new();
    string(1, target_uid, &mut inner);
    let mut body = Vec::new();
    uint32(1, 3, &mut body);
    bytes(3, &inner, &mut body);
    encode_envelope_reserved(OidbCmd::DoubtFriend, 0, 1, &body)
}

pub fn encode_delete_friend(target_uid: &str, block: bool) -> Vec<u8> {
    let mut f3 = Vec::new();
    uint32(1, 8, &mut f3);
    uint32(2, 8, &mut f3);
    uint32(3, 50, &mut f3);
    let mut f2 = Vec::new();
    uint32(1, 130, &mut f2);
    uint32(2, 109, &mut f2);
    bytes(3, &f3, &mut f2);
    let mut f1 = Vec::new();
    string(1, target_uid, &mut f1);
    bytes(2, &f2, &mut f1);
    uint32(3, if block { 1 } else { 0 }, &mut f1);
    uint32(4, 1, &mut f1);
    let mut body = Vec::new();
    bytes(1, &f1, &mut body);
    encode_envelope_reserved(OidbCmd::DeleteFriend, 0, 0, &body)
}

pub fn encode_profile_like(target_uid: &str, count: u32) -> Vec<u8> {
    let mut body = Vec::new();
    string(11, target_uid, &mut body);
    uint32(12, 71, &mut body);
    uint32(13, count, &mut body);
    encode_envelope_reserved(OidbCmd::ProfileLike, 104, 0, &body)
}

pub fn encode_group_request_list(count: u32, cursor: u64, filtered: bool) -> Vec<u8> {
    let mut body = Vec::new();
    uint32(1, count, &mut body);
    uint64(2, cursor, &mut body);
    encode_envelope_reserved(
        OidbCmd::GroupRequest,
        if filtered { 2 } else { 1 },
        1,
        &body,
    )
}

pub(crate) fn decode_group_request_user(d: &[u8]) -> GroupRequestUser {
    let mut u = GroupRequestUser {
        uid: String::new(),
        uin: 0,
        name: String::new(),
    };
    for_each_field(d, |f, w, v, d2| match (f, w) {
        (1, 0) => u.uin = v as u32,
        (1, 2) => u.uid = String::from_utf8_lossy(d2).to_string(),
        (2, 2) => u.name = String::from_utf8_lossy(d2).to_string(),
        _ => {}
    });
    u
}

pub fn decode_group_request_page(b: &[u8], filtered: bool) -> GroupRequestPage {
    let mut cursor = 0u64;
    let mut latest_seq = 0u64;
    for_each_field(b, |f, w, v, _d| match (f, w) {
        (2, 0) => cursor = v,
        (3, 0) => latest_seq = v,
        _ => {}
    });
    GroupRequestPage {
        requests: decode_group_requests(b, filtered),
        cursor,
        latest_seq,
    }
}

pub fn decode_group_requests(b: &[u8], filtered: bool) -> Vec<GroupRequestInfo> {
    let mut out = Vec::new();
    for_each_field(b, |f, w, _v, d| {
        if f != 1 || w != 2 {
            return;
        }
        let mut r = GroupRequestInfo {
            sequence: 0,
            event_type: 0,
            state: 0,
            group_id: 0,
            group_name: String::new(),
            target: GroupRequestUser {
                uid: String::new(),
                uin: 0,
                name: String::new(),
            },
            invitor: GroupRequestUser {
                uid: String::new(),
                uin: 0,
                name: String::new(),
            },
            operator: GroupRequestUser {
                uid: String::new(),
                uin: 0,
                name: String::new(),
            },
            comment: String::new(),
            field9: String::new(),
            operate_trans_info: Vec::new(),
            filtered,
        };
        for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
            (1, 0) => r.sequence = v2,
            (2, 0) => r.event_type = v2 as u32,
            (3, 0) => r.state = v2 as u32,
            (4, 2) => {
                for_each_field(d2, |f3, w3, v3, d3| match (f3, w3) {
                    (1, 0) => r.group_id = v3 as u32,
                    (2, 2) => r.group_name = String::from_utf8_lossy(d3).to_string(),
                    _ => {}
                });
            }
            (5, 2) => r.target = decode_group_request_user(d2),
            (6, 2) => r.invitor = decode_group_request_user(d2),
            (7, 2) => r.operator = decode_group_request_user(d2),
            (9, 2) => r.field9 = String::from_utf8_lossy(d2).to_string(),
            (10, 2) => r.comment = String::from_utf8_lossy(d2).to_string(),
            (14, 2) => r.operate_trans_info = d2.to_vec(),
            _ => {}
        });
        out.push(r);
    });
    out
}

pub fn encode_group_request_action(
    sequence: u64,
    event_type: u32,
    group_id: u32,
    approve: bool,
    filtered: bool,
    reason: &str,
) -> Vec<u8> {
    let mut inner = Vec::new();
    uint64(1, sequence, &mut inner);
    uint32(2, event_type, &mut inner);
    uint32(3, group_id, &mut inner);
    string(4, if reason.is_empty() { " " } else { reason }, &mut inner);
    let mut body = Vec::new();
    uint32(1, if approve { 1 } else { 2 }, &mut body);
    bytes(2, &inner, &mut body);
    encode_envelope_reserved(
        OidbCmd::GroupRequestAction,
        if filtered { 2 } else { 1 },
        1,
        &body,
    )
}

pub fn encode_recv_long_msg(self_uid: &str, res_id: &str) -> Vec<u8> {
    let mut uid = Vec::new();
    string(2, self_uid, &mut uid);
    let mut info = Vec::new();
    bytes(1, &uid, &mut info);
    string(2, res_id, &mut info);
    uint32(3, 1, &mut info);
    let mut settings = Vec::new();
    uint32(1, 2, &mut settings);
    uint32(2, 0, &mut settings);
    uint32(3, 0, &mut settings);
    uint32(4, 0, &mut settings);
    let mut body = Vec::new();
    bytes(1, &info, &mut body);
    bytes(15, &settings, &mut body);
    body
}

pub fn decode_recv_long_msg(b: &[u8]) -> Option<Vec<u8>> {
    let mut payload: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 4 && w2 == 2 {
                    payload = Some(d2);
                }
            });
        }
    });
    payload.map(|p| p.to_vec())
}

pub fn decode_forward_nodes(long_msg: &[u8]) -> Vec<ForwardNode> {
    let mut out = Vec::new();
    for_each_field(long_msg, |f, w, _v, d| {
        if f != 2 || w != 2 {
            return;
        }
        let mut cmd = String::new();
        let mut bodies: Vec<&[u8]> = Vec::new();
        for_each_field(d, |f2, w2, _v2, d2| match (f2, w2) {
            (1, 2) => cmd = String::from_utf8_lossy(d2).to_string(),
            (2, 2) => {
                for_each_field(d2, |f3, w3, _v3, d3| {
                    if f3 == 1 && w3 == 2 {
                        bodies.push(d3);
                    }
                });
            }
            _ => {}
        });
        if cmd != "MultiMsg" {
            return;
        }
        for body in bodies {
            let m = decode_push_msg(body);
            out.push(ForwardNode {
                sequence: m.sequence,
                time: m.timestamp,
                sender_uin: m.sender_uin,
                sender_name: m.sender_name,
                text: m.text,
            });
        }
    });
    out
}

pub fn encode_set_profile(uin: u32, nickname: Option<&str>, bio: Option<&str>) -> Vec<u8> {
    let mut body = Vec::new();
    uint64(1, uin as u64, &mut body);
    if let Some(n) = nickname {
        let mut item = Vec::new();
        uint32(1, 20002, &mut item);
        string(2, n, &mut item);
        bytes(2, &item, &mut body);
    }
    if let Some(b) = bio {
        let mut item = Vec::new();
        uint32(1, 102, &mut item);
        string(2, b, &mut item);
        bytes(2, &item, &mut body);
    }
    encode_envelope_reserved(OidbCmd::SetProfile, 2, 0, &body)
}
