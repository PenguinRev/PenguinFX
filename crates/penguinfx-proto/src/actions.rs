//! Small group-management OIDB encoders (mute, kick, essence, reaction, poke, recall, card, title).

use crate::*;

pub fn encode_set_admin(group_uin: u32, uid: &str, enable: bool) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    string(2, uid, &mut inner);
    tag(3, 0, &mut inner);
    varint(if enable { 1 } else { 0 }, &mut inner);
    encode_envelope(OidbCmd::GroupAdmin, 1, &inner)
}

pub fn encode_kick_member(group_uin: u32, uid: &str, reject: bool, reason: &str) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    string(3, uid, &mut inner);
    tag(4, 0, &mut inner);
    varint(if reject { 1 } else { 0 }, &mut inner);
    string(5, reason, &mut inner);
    encode_envelope(OidbCmd::GroupKick, 1, &inner)
}

pub fn encode_essence(group_uin: u32, sequence: u32, random: u32, enable: bool) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    uint32(2, sequence, &mut inner);
    uint32(3, random, &mut inner);
    encode_envelope(OidbCmd::GroupEssence, if enable { 1 } else { 2 }, &inner)
}

pub fn encode_reaction(group_uin: u32, sequence: u32, code: &str, is_set: bool) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(2, group_uin, &mut inner);
    uint32(3, sequence, &mut inner);
    string(4, code, &mut inner);
    uint32(5, if code.len() > 3 { 2 } else { 1 }, &mut inner);
    tag(6, 0, &mut inner);
    varint(0, &mut inner);
    tag(7, 0, &mut inner);
    varint(0, &mut inner);
    encode_envelope(OidbCmd::GroupReaction, if is_set { 1 } else { 2 }, &inner)
}

pub fn encode_poke(uin: u32, group_uin: u32, friend_uin: u32, ext: u32) -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, uin, &mut inner);
    uint32(2, group_uin, &mut inner);
    uint32(5, friend_uin, &mut inner);
    uint32(6, ext, &mut inner);
    encode_envelope(OidbCmd::Poke, 1, &inner)
}

pub fn encode_group_recall(group_uin: u32, sequence: u32) -> Vec<u8> {
    let mut info = Vec::new();
    uint32(1, sequence, &mut info);
    uint32(2, 0, &mut info);
    uint32(3, 0, &mut info);
    let mut settings = Vec::new();
    uint32(1, 0, &mut settings);
    let mut out = Vec::new();
    uint32(1, 1, &mut out);
    uint32(2, group_uin, &mut out);
    bytes(3, &info, &mut out);
    bytes(4, &settings, &mut out);
    out
}

pub fn encode_c2c_recall(
    target_uid: &str,
    client_seq: u32,
    msg_seq: u32,
    random: u32,
    timestamp: u32,
) -> Vec<u8> {
    let mut info = Vec::new();
    uint32(1, client_seq, &mut info);
    uint32(2, random, &mut info);
    uint64(3, (0x01000000u64 << 32) | (random as u64), &mut info);
    uint32(4, timestamp, &mut info);
    uint32(5, 0, &mut info);
    uint32(6, msg_seq, &mut info);
    let mut settings = Vec::new();
    tag(1, 0, &mut settings);
    varint(0, &mut settings);
    tag(2, 0, &mut settings);
    varint(0, &mut settings);
    let mut out = Vec::new();
    uint32(1, 1, &mut out);
    string(3, target_uid, &mut out);
    bytes(4, &info, &mut out);
    bytes(5, &settings, &mut out);
    tag(6, 0, &mut out);
    varint(0, &mut out);
    out
}

pub fn encode_group_avatar_extra(group_uin: u32) -> Vec<u8> {
    let mut f3 = Vec::new();
    uint32(1, 1, &mut f3);
    let mut out = Vec::new();
    uint32(1, 101, &mut out);
    uint32(2, group_uin, &mut out);
    bytes(3, &f3, &mut out);
    uint32(5, 3, &mut out);
    uint32(6, 1, &mut out);
    out
}

pub fn encode_member_card(group_uin: u32, target_uid: &str, card: &str) -> Vec<u8> {
    let mut body = Vec::new();
    string(1, target_uid, &mut body);
    string(8, card, &mut body);
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    bytes(3, &body, &mut inner);
    encode_envelope(OidbCmd::GroupCard, 3, &inner)
}

pub fn encode_member_title(
    group_uin: u32,
    target_uid: &str,
    title: &str,
    expire_time: i32,
) -> Vec<u8> {
    let mut body = Vec::new();
    string(1, target_uid, &mut body);
    string(5, title, &mut body);
    tag(6, 0, &mut body);
    varint(expire_time as u64, &mut body);
    string(7, title, &mut body);
    let mut inner = Vec::new();
    uint32(1, group_uin, &mut inner);
    bytes(3, &body, &mut inner);
    encode_envelope(OidbCmd::GroupCard, 2, &inner)
}
