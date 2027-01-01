//! Group detail, group list and member list decoding/encoding.

use crate::*;

pub fn encode_group_detail_request(group_uin: u64) -> Vec<u8> {
    let mut flags = Vec::new();
    put_bool(1, true, &mut flags);
    put_bool(2, true, &mut flags);
    put_bool(5, true, &mut flags);
    put_bool(6, true, &mut flags);
    put_bool(10, true, &mut flags);
    put_empty_string(15, &mut flags);
    put_empty_string(16, &mut flags);
    put_bool(21, true, &mut flags);
    put_bool(22, true, &mut flags);
    put_bool(23, true, &mut flags);
    let mut cfg = Vec::new();
    tag(1, 0, &mut cfg);
    varint(group_uin, &mut cfg);
    bytes(2, &flags, &mut cfg);
    let mut inner = Vec::new();
    uint32(1, 537099973, &mut inner);
    bytes(2, &cfg, &mut inner);
    encode_envelope(OidbCmd::GroupDetail, 0, &inner)
}

pub struct GroupDetail {
    pub group_uin: u64,
    pub owner_uid: String,
    pub create_time: u32,
    pub max_member_count: u32,
    pub member_count: u32,
    pub level: u32,
    pub name: String,
    pub last_sequence: u32,
    pub last_message_time: u32,
    pub add_type: u32,
    pub notice_preview: String,
    pub question: String,
    pub answer: String,
    pub max_admin_count: u32,
    pub shut_up_all_timestamp: u32,
    pub privilege_flag: u32,
    pub group_flag_ext4: u32,
    pub no_finger_open: u32,
    pub no_code_finger_open: u32,
}

pub(crate) fn decode_detail(sub: &[u8], g: &mut GroupDetail) -> Option<()> {
    let mut j = 0usize;
    while j < sub.len() {
        let k = rd_varint(sub, &mut j)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(sub, &mut j)?;
                match f {
                    2 => g.create_time = v as u32,
                    5 => g.max_member_count = v as u32,
                    6 => g.member_count = v as u32,
                    7 => g.add_type = v as u32,
                    10 => g.level = v as u32,
                    22 => g.last_sequence = v as u32,
                    23 => g.last_message_time = v as u32,
                    29 => g.max_admin_count = v as u32,
                    45 => g.shut_up_all_timestamp = v as u32,
                    56 => g.privilege_flag = v as u32,
                    82 => g.no_finger_open = v as u32,
                    83 => g.no_code_finger_open = v as u32,
                    101 => g.group_flag_ext4 = v as u32,
                    _ => {}
                }
            }
            2 => {
                let l = rd_varint(sub, &mut j)? as usize;
                if j + l > sub.len() {
                    return None;
                }
                let s = &sub[j..j + l];
                j += l;
                if f == 1 {
                    g.owner_uid = String::from_utf8_lossy(s).to_string();
                } else if f == 15 {
                    g.name = String::from_utf8_lossy(s).to_string();
                } else if f == 16 {
                    g.notice_preview = String::from_utf8_lossy(s).to_string();
                } else if f == 24 {
                    g.question = String::from_utf8_lossy(s).to_string();
                } else if f == 25 {
                    g.answer = String::from_utf8_lossy(s).to_string();
                }
            }
            _ => return None,
        }
    }
    Some(())
}

pub fn decode_group_detail(b: &[u8]) -> Option<GroupDetail> {
    let mut info: Option<&[u8]> = None;
    let mut i = 0usize;
    while i < b.len() {
        let k = rd_varint(b, &mut i)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                rd_varint(b, &mut i)?;
            }
            2 => {
                let l = rd_varint(b, &mut i)? as usize;
                if i + l > b.len() {
                    return None;
                }
                if f == 1 {
                    info = Some(&b[i..i + l]);
                }
                i += l;
            }
            _ => return None,
        }
    }
    let info = info?;
    let mut g = GroupDetail {
        group_uin: 0,
        owner_uid: String::new(),
        create_time: 0,
        max_member_count: 0,
        member_count: 0,
        level: 0,
        name: String::new(),
        last_sequence: 0,
        last_message_time: 0,
        add_type: 0,
        notice_preview: String::new(),
        question: String::new(),
        answer: String::new(),
        max_admin_count: 0,
        shut_up_all_timestamp: 0,
        privilege_flag: 0,
        group_flag_ext4: 0,
        no_finger_open: 0,
        no_code_finger_open: 0,
    };
    let mut i = 0usize;
    while i < info.len() {
        let k = rd_varint(info, &mut i)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(info, &mut i)?;
                if f == 1 {
                    g.group_uin = v;
                }
            }
            2 => {
                let l = rd_varint(info, &mut i)? as usize;
                if i + l > info.len() {
                    return None;
                }
                let sub = &info[i..i + l];
                i += l;
                if f == 3 {
                    decode_detail(sub, &mut g)?;
                }
            }
            _ => return None,
        }
    }
    Some(g)
}

pub fn encode_group_list_request() -> Vec<u8> {
    let mut c1 = Vec::new();
    for f in [
        1u32, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 23, 24, 25, 26, 27,
        28, 29, 30, 31, 32, 5001,
    ] {
        put_true(f, &mut c1);
    }
    let mut c2 = Vec::new();
    put_true(3, &mut c2);
    let mut c3 = Vec::new();
    put_true(5, &mut c3);
    put_true(6, &mut c3);
    let mut cfg = Vec::new();
    bytes(1, &c1, &mut cfg);
    bytes(2, &c2, &mut cfg);
    bytes(3, &c3, &mut cfg);
    let mut inner = Vec::new();
    bytes(1, &cfg, &mut inner);
    let mut env = Vec::new();
    uint32(1, 0xfe5, &mut env);
    uint32(2, 2, &mut env);
    bytes(4, &inner, &mut env);
    uint32(12, 1, &mut env);
    env
}

pub struct GroupSummary {
    pub group_uin: u32,
    pub group_name: String,
    pub member_count: u32,
    pub member_max: u32,
    pub created_time: u32,
    pub description: String,
    pub remark: String,
}

pub(crate) fn decode_group_item(sub: &[u8]) -> Option<GroupSummary> {
    let mut g = GroupSummary {
        group_uin: 0,
        group_name: String::new(),
        member_count: 0,
        member_max: 0,
        created_time: 0,
        description: String::new(),
        remark: String::new(),
    };
    let mut i = 0usize;
    while i < sub.len() {
        let k = rd_varint(sub, &mut i)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(sub, &mut i)?;
                if f == 3 {
                    g.group_uin = v as u32;
                }
            }
            2 => {
                let l = rd_varint(sub, &mut i)? as usize;
                if i + l > sub.len() {
                    return None;
                }
                let b = &sub[i..i + l];
                i += l;
                if f == 4 {
                    let mut j = 0usize;
                    while j < b.len() {
                        let k2 = rd_varint(b, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            0 => {
                                let v = rd_varint(b, &mut j)?;
                                match f2 {
                                    2 => g.created_time = v as u32,
                                    3 => g.member_max = v as u32,
                                    4 => g.member_count = v as u32,
                                    _ => {}
                                }
                            }
                            2 => {
                                let l2 = rd_varint(b, &mut j)? as usize;
                                if j + l2 > b.len() {
                                    return None;
                                }
                                let s2 = &b[j..j + l2];
                                j += l2;
                                if f2 == 5 {
                                    g.group_name = String::from_utf8_lossy(s2).to_string();
                                }
                                if f2 == 18 {
                                    g.description = String::from_utf8_lossy(s2).to_string();
                                }
                            }
                            _ => return None,
                        }
                    }
                } else if f == 5 {
                    let mut j = 0usize;
                    while j < b.len() {
                        let k2 = rd_varint(b, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            2 => {
                                let l2 = rd_varint(b, &mut j)? as usize;
                                if j + l2 > b.len() {
                                    return None;
                                }
                                let s2 = &b[j..j + l2];
                                j += l2;
                                if f2 == 3 {
                                    g.remark = String::from_utf8_lossy(s2).to_string();
                                }
                            }
                            _ => return None,
                        }
                    }
                }
            }
            _ => return None,
        }
    }
    Some(g)
}

pub fn decode_group_list(b: &[u8]) -> Vec<GroupSummary> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let k = match rd_varint(b, &mut i) {
            Some(v) => v,
            None => break,
        };
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                if rd_varint(b, &mut i).is_none() {
                    break;
                }
            }
            2 => {
                let l = match rd_varint(b, &mut i) {
                    Some(v) => v as usize,
                    None => break,
                };
                if i + l > b.len() {
                    break;
                }
                if f == 2 {
                    if let Some(g) = decode_group_item(&b[i..i + l]) {
                        out.push(g);
                    }
                }
                i += l;
            }
            _ => break,
        }
    }
    out
}

pub fn encode_member_list_request(group_uin: u32, token: &str) -> Vec<u8> {
    let mut body = Vec::new();
    for f in [
        10u32, 11, 12, 13, 16, 17, 18, 20, 21, 100, 101, 102, 103, 104, 105, 106, 107, 200, 201,
    ] {
        put_true(f, &mut body);
    }
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    uint32(2, 5, &mut inner);
    uint32(3, 2, &mut inner);
    bytes(4, &body, &mut inner);
    if !token.is_empty() {
        string(15, token, &mut inner);
    }
    encode_envelope(OidbCmd::GroupMemberList, 3, &inner)
}

pub struct MemberSummary {
    pub uin: u32,
    pub uid: String,
    pub nickname: String,
    pub card: String,
    pub title: String,
    pub permission: u32,
    pub join_time: u32,
    pub last_msg_time: u32,
    pub shut_up_time: u32,
    pub level: u32,
    pub sex: u32,
    pub age: u32,
    pub area: String,
    pub level_infos: Vec<u32>,
    pub title_expire_time: u32,
    /// 0xFE7_3 member flags. The names below follow QQ NT's MemberInfo
    /// fields where the wire values line up; anything not confidently
    /// mapped stays in `extra_flags` and `raw_flags`.
    pub member_flag: Option<u64>,
    pub member_flag_ext: Option<u64>,
    pub member_flag_ext2: Option<u64>,
    pub credit_level: Option<u64>,
    pub vip_type: Option<u64>,
    pub rich_flag: Option<u64>,
    pub extra_flags: Vec<(u32, u64)>,
    pub raw_flags: Vec<(u32, u64)>,
    pub admin_receive_verify: Option<bool>,
}

pub(crate) fn decode_member_item(sub: &[u8]) -> Option<MemberSummary> {
    let mut m = MemberSummary {
        uin: 0,
        uid: String::new(),
        nickname: String::new(),
        card: String::new(),
        title: String::new(),
        permission: 0,
        join_time: 0,
        last_msg_time: 0,
        shut_up_time: 0,
        level: 0,
        sex: 0,
        age: 0,
        area: String::new(),
        level_infos: Vec::new(),
        title_expire_time: 0,
        member_flag: None,
        member_flag_ext: None,
        member_flag_ext2: None,
        credit_level: None,
        vip_type: None,
        rich_flag: None,
        extra_flags: Vec::new(),
        raw_flags: Vec::new(),
        admin_receive_verify: None,
    };
    let mut i = 0usize;
    while i < sub.len() {
        let k = rd_varint(sub, &mut i)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(sub, &mut i)?;
                match f {
                    13 => m.member_flag = Some(v),
                    16 => m.member_flag_ext = Some(v),
                    21 => m.rich_flag = Some(v),
                    103 | 200 | 201 => {
                        m.extra_flags.push((f, v));
                    }
                    104 => m.member_flag_ext2 = Some(v),
                    105 => m.credit_level = Some(v),
                    106 => m.vip_type = Some(v),
                    18 => m.title_expire_time = v as u32,
                    100 => m.join_time = v as u32,
                    101 => m.last_msg_time = v as u32,
                    102 => m.shut_up_time = v as u32,
                    107 => m.permission = v as u32,
                    _ => {}
                }
                if matches!(f, 13 | 16 | 20 | 21 | 103 | 104 | 105 | 106 | 200 | 201) {
                    m.raw_flags.push((f, v));
                }
            }
            2 => {
                let l = rd_varint(sub, &mut i)? as usize;
                if i + l > sub.len() {
                    return None;
                }
                let b = &sub[i..i + l];
                i += l;
                if f == 10 {
                    m.nickname = String::from_utf8_lossy(b).to_string();
                } else if f == 17 {
                    m.title = String::from_utf8_lossy(b).to_string();
                } else if f == 1 {
                    let mut j = 0usize;
                    while j < b.len() {
                        let k2 = rd_varint(b, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            0 => {
                                let v = rd_varint(b, &mut j)?;
                                if f2 == 4 {
                                    m.uin = v as u32;
                                }
                            }
                            2 => {
                                let l2 = rd_varint(b, &mut j)? as usize;
                                if j + l2 > b.len() {
                                    return None;
                                }
                                if f2 == 2 {
                                    m.uid = String::from_utf8_lossy(&b[j..j + l2]).to_string();
                                }
                                j += l2;
                            }
                            _ => return None,
                        }
                    }
                } else if f == 12 {
                    let mut j = 0usize;
                    while j < b.len() {
                        let k2 = rd_varint(b, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            0 => {
                                let v = rd_varint(b, &mut j)?;
                                if f2 == 2 {
                                    m.level = v as u32;
                                } else if f2 == 1 {
                                    m.level_infos.push(v as u32);
                                }
                            }
                            2 => {
                                let l2 = rd_varint(b, &mut j)? as usize;
                                if j + l2 > b.len() {
                                    return None;
                                }
                                let packed = &b[j..j + l2];
                                j += l2;
                                if f2 == 1 {
                                    let mut q = 0usize;
                                    while q < packed.len() {
                                        let v = rd_varint(packed, &mut q)?;
                                        m.level_infos.push(v as u32);
                                    }
                                }
                            }
                            _ => return None,
                        }
                    }
                } else if f == 11 {
                    let mut j = 0usize;
                    while j < b.len() {
                        let k2 = rd_varint(b, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            2 => {
                                let l2 = rd_varint(b, &mut j)? as usize;
                                if j + l2 > b.len() {
                                    return None;
                                }
                                if f2 == 2 {
                                    m.card = decode_member_card(&b[j..j + l2]);
                                }
                                j += l2;
                            }
                            _ => return None,
                        }
                    }
                }
            }
            _ => return None,
        }
    }
    Some(m)
}

pub struct MemberListPage {
    pub group_uin: u32,
    /// Server field 3. Despite the name used by some clients, this is NOT
    /// the total member count: a 71-member group still returns 5 here.
    /// Callers should use `members.len()` for the fetched total.
    pub field3: u32,
    pub member_change_seq: u32,
    pub member_card_change_seq: u32,
    pub token: String,
    pub members: Vec<MemberSummary>,
}

pub(crate) fn decode_member_card(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }

    // 名片有两种形态：普通 UTF-8 文本，或 RichGroupCard。
    // RichGroupCard 的外层是 repeated part=1，part 内 control=1、text=2。
    // 普通文本里也可能出现 0x0a（换行），所以先尝试结构化解析，失败再按文本处理。
    let mut parts: Vec<(Option<Vec<u8>>, Option<Vec<u8>>)> = Vec::new();
    let mut i = 0usize;
    let mut ok = true;
    while i < bytes.len() {
        let k = match rd_varint(bytes, &mut i) {
            Some(v) => v,
            None => {
                ok = false;
                break;
            }
        };
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                if rd_varint(bytes, &mut i).is_none() {
                    ok = false;
                    break;
                }
            }
            1 => {
                if i + 8 > bytes.len() {
                    ok = false;
                    break;
                }
                i += 8;
            }
            5 => {
                if i + 4 > bytes.len() {
                    ok = false;
                    break;
                }
                i += 4;
            }
            2 => {
                let l = match rd_varint(bytes, &mut i) {
                    Some(v) => v as usize,
                    None => {
                        ok = false;
                        break;
                    }
                };
                if i + l > bytes.len() {
                    ok = false;
                    break;
                }
                let sub = &bytes[i..i + l];
                i += l;
                if f != 1 {
                    continue;
                }
                let mut control: Option<Vec<u8>> = None;
                let mut text: Option<Vec<u8>> = None;
                let mut j = 0usize;
                while j < sub.len() {
                    let k2 = match rd_varint(sub, &mut j) {
                        Some(v) => v,
                        None => {
                            ok = false;
                            break;
                        }
                    };
                    let f2 = (k2 >> 3) as u32;
                    match (k2 & 7) as u8 {
                        0 => {
                            if rd_varint(sub, &mut j).is_none() {
                                ok = false;
                                break;
                            }
                        }
                        1 => {
                            if j + 8 > sub.len() {
                                ok = false;
                                break;
                            }
                            j += 8;
                        }
                        5 => {
                            if j + 4 > sub.len() {
                                ok = false;
                                break;
                            }
                            j += 4;
                        }
                        2 => {
                            let l2 = match rd_varint(sub, &mut j) {
                                Some(v) => v as usize,
                                None => {
                                    ok = false;
                                    break;
                                }
                            };
                            if j + l2 > sub.len() {
                                ok = false;
                                break;
                            }
                            let d = sub[j..j + l2].to_vec();
                            j += l2;
                            if f2 == 1 {
                                control = Some(d);
                            } else if f2 == 2 {
                                text = Some(d);
                            }
                        }
                        _ => {
                            // Unknown wire type in a card part: mark the card
                            // as unrecognised.
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    break;
                }
                parts.push((control, text));
            }
            _ => {
                ok = false;
                break;
            }
        }
    }

    if ok && !parts.is_empty() {
        let mut text = Vec::new();
        for (control, part_text) in parts {
            if control.is_none() {
                if let Some(t) = part_text {
                    text.extend_from_slice(&t);
                }
            }
        }
        if text.is_empty() {
            return String::new();
        }
        if let Ok(s) = std::str::from_utf8(&text) {
            if !s.chars().any(|c| {
                matches!(c, '\u{00}'..='\u{08}' | '\u{0b}' | '\u{0c}' | '\u{0e}'..='\u{1f}' | '\u{7f}')
            }) {
                return s.to_string();
            }
        }
        return String::new();
    }

    // 普通文本名片：严格 UTF-8，并拒绝二进制控制字符，避免把帧头当名字。
    match std::str::from_utf8(bytes) {
        Ok(s) if !s.chars().any(|c| {
            matches!(c, '\u{00}'..='\u{08}' | '\u{0b}' | '\u{0c}' | '\u{0e}'..='\u{1f}' | '\u{7f}')
        }) => s.to_string(),
        _ => String::new(),
    }
}

pub fn decode_member_list(b: &[u8]) -> MemberListPage {
    let mut out = MemberListPage {
        group_uin: 0,
        field3: 0,
        member_change_seq: 0,
        member_card_change_seq: 0,
        token: String::new(),
        members: Vec::new(),
    };
    let mut i = 0usize;
    while i < b.len() {
        let k = match rd_varint(b, &mut i) {
            Some(v) => v,
            None => break,
        };
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = match rd_varint(b, &mut i) {
                    Some(v) => v,
                    None => break,
                };
                match f {
                    1 => out.group_uin = v as u32,
                    3 => out.field3 = v as u32,
                    5 => out.member_change_seq = v as u32,
                    6 => out.member_card_change_seq = v as u32,
                    _ => {}
                }
            }
            2 => {
                let l = match rd_varint(b, &mut i) {
                    Some(v) => v as usize,
                    None => break,
                };
                if i + l > b.len() {
                    break;
                }
                if f == 2 {
                    if let Some(m) = decode_member_item(&b[i..i + l]) {
                        out.members.push(m);
                    }
                } else if f == 15 {
                    out.token = String::from_utf8_lossy(&b[i..i + l]).to_string();
                }
                i += l;
            }
            _ => break,
        }
    }
    out
}

pub fn encode_admin_receive_verify(group_id: u32, uid: &str) -> Vec<u8> {
    // 0xFE7_4 — 管理员接收验证。请求是 UID 形式，不设 reserved。
    let mut filter = Vec::new();
    uint32(104, 1, &mut filter);
    let mut identity = Vec::new();
    string(2, uid, &mut identity);
    let mut body = Vec::new();
    uint64(1, group_id as u64, &mut body);
    uint32(2, 3, &mut body);
    uint32(3, 0, &mut body);
    bytes(4, &filter, &mut body);
    bytes(5, &identity, &mut body);
    encode_envelope(OidbCmd::GroupMemberList, 4, &body)
}

/// 解析 0xFE7_4 响应。返回 None 表示没有匹配成员或字段缺失；
/// Some(true) 表示允许接收，Some(false) 表示拒绝接收。
pub fn decode_admin_receive_verify(b: &[u8], uid: &str) -> Option<bool> {
    let mut result = None;
    for_each_field(b, |f, w, _v, d| {
        if f != 2 || w != 2 || result.is_some() {
            return;
        }
        let mut member_uid = String::new();
        let mut flag: Option<u64> = None;
        for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
            (1, 2) => {
                for_each_field(d2, |f3, w3, _v3, d3| {
                    if f3 == 2 && w3 == 2 {
                        member_uid = String::from_utf8_lossy(d3).to_string();
                    }
                });
            }
            (104, 0) => flag = Some(v2),
            _ => {}
        });
        if member_uid == uid {
            result = flag.map(|v| (v & 64) == 0);
        }
    });
    result
}

pub fn encode_set_group_name(group_uin: u32, name: &str) -> Vec<u8> {
    let mut body = Vec::new();
    string(3, name, &mut body);
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    bytes(2, &body, &mut inner);
    encode_envelope(OidbCmd::GroupName, 15, &inner)
}

pub fn encode_mute_all(group_uin: u32, enable: bool) -> Vec<u8> {
    let mut st = Vec::new();
    tag(17, 0, &mut st);
    varint(if enable { 0xffffffff } else { 0 }, &mut st);
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    bytes(2, &st, &mut inner);
    encode_envelope(OidbCmd::GroupName, 0, &inner)
}

pub fn encode_mute_member(group_uin: u32, target_uid: &str, duration: u32) -> Vec<u8> {
    let mut b = Vec::new();
    string(1, target_uid, &mut b);
    uint32(2, duration, &mut b);
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    uint32(2, 1, &mut inner);
    bytes(3, &b, &mut inner);
    encode_envelope(OidbCmd::GroupMemberBan, 1, &inner)
}

pub fn encode_quit_group(group_uin: u32) -> Vec<u8> {
    let mut body = Vec::new();
    uint32(1, group_uin, &mut body);
    encode_envelope_reserved(OidbCmd::QuitGroup, 1, 0, &body)
}
