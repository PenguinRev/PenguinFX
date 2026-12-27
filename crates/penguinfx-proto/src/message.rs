//! Message body construction: routing heads, text/face elements, send params.

use crate::*;

pub(crate) fn routing_c2c(uin: u32) -> Vec<u8> {
    let mut c2c = Vec::new();
    uint32(1, uin, &mut c2c);
    let mut rh = Vec::new();
    bytes(1, &c2c, &mut rh);
    rh
}

pub(crate) fn content_head() -> Vec<u8> {
    let mut ch = Vec::new();
    uint32(1, 1, &mut ch);
    uint32(2, 0, &mut ch);
    uint32(3, 11, &mut ch);
    ch
}

pub(crate) fn text_elem(s: &str) -> Vec<u8> {
    let mut text = Vec::new();
    string(1, s, &mut text);
    let mut elem = Vec::new();
    bytes(1, &text, &mut elem);
    elem
}

pub(crate) fn rich_text(elems: &[Vec<u8>]) -> Vec<u8> {
    let mut rt = Vec::new();
    for e in elems {
        bytes(2, e, &mut rt);
    }
    rt
}

pub(crate) fn message_body(rt: &[u8]) -> Vec<u8> {
    let mut mb = Vec::new();
    bytes(1, rt, &mut mb);
    mb
}

pub(crate) fn ctrl(msg_flag: i32) -> Vec<u8> {
    let mut c = Vec::new();
    uint32(1, msg_flag as u32, &mut c);
    c
}

pub struct SendParams {
    pub uin: u32,
    pub text: String,
    pub client_seq: u32,
    pub random: u32,
    pub msg_flag: i32,
}

pub fn encode_private_text(p: &SendParams) -> Vec<u8> {
    let rt = rich_text(&[text_elem(&p.text)]);
    let mb = message_body(&rt);
    let mut out = Vec::new();
    bytes(1, &routing_c2c(p.uin), &mut out);
    bytes(2, &content_head(), &mut out);
    bytes(3, &mb, &mut out);
    uint32(4, p.client_seq, &mut out);
    uint32(5, p.random, &mut out);
    bytes(6, &[], &mut out);
    uint32(8, 0, &mut out);
    uint32(9, 0, &mut out);
    bytes(12, &ctrl(p.msg_flag), &mut out);
    uint32(14, 0, &mut out);
    out
}

pub(crate) fn routing_grp(group_uin: u32) -> Vec<u8> {
    let mut g = Vec::new();
    uint32(1, group_uin, &mut g);
    let mut rh = Vec::new();
    bytes(2, &g, &mut rh);
    rh
}

pub(crate) fn content_head_group() -> Vec<u8> {
    let mut ch = Vec::new();
    uint32(1, 1, &mut ch);
    uint32(2, 0, &mut ch);
    ch
}

pub fn encode_group_text(p: &SendParams) -> Vec<u8> {
    let rt = rich_text(&[text_elem(&p.text)]);
    let mb = message_body(&rt);
    let mut out = Vec::new();
    bytes(1, &routing_grp(p.uin), &mut out);
    bytes(2, &content_head_group(), &mut out);
    bytes(3, &mb, &mut out);
    uint32(4, p.client_seq, &mut out);
    uint32(5, p.random, &mut out);
    bytes(6, &[], &mut out);
    uint32(8, 0, &mut out);
    uint32(9, 0, &mut out);
    bytes(12, &ctrl(p.msg_flag), &mut out);
    uint32(14, 0, &mut out);
    out
}

pub struct SendResponse {
    pub result: i32,
    pub err_msg: String,
    pub private_seq: u32,
    pub group_seq: u32,
}

pub fn decode_send_response(b: &[u8]) -> SendResponse {
    let mut r = SendResponse {
        result: 0,
        err_msg: String::new(),
        private_seq: 0,
        group_seq: 0,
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
                    1 => r.result = v as i32,
                    11 => r.group_seq = v as u32,
                    14 => r.private_seq = v as u32,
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
                    r.err_msg = String::from_utf8_lossy(&b[i..i + l]).to_string();
                }
                i += l;
            }
            1 => i += 8,
            5 => i += 4,
            _ => break,
        }
    }
    r
}

pub struct SuperFace {
    pub qsid: i32,
    pub pack_id: String,
    pub sticker_id: String,
    pub sticker_type: i32,
}

pub(crate) fn qface_extra(f: &SuperFace) -> Vec<u8> {
    let mut b = Vec::new();
    string(1, &f.pack_id, &mut b);
    string(2, &f.sticker_id, &mut b);
    uint32(3, f.qsid as u32, &mut b);
    uint32(4, 1, &mut b);
    uint32(5, f.sticker_type as u32, &mut b);
    uint32(9, 1, &mut b);
    b
}

pub(crate) fn common_elem(f: &SuperFace) -> Vec<u8> {
    let mut c = Vec::new();
    uint32(1, 37, &mut c);
    bytes(2, &qface_extra(f), &mut c);
    uint32(
        3,
        if f.sticker_type < 4 {
            f.sticker_type as u32
        } else {
            1
        },
        &mut c,
    );
    c
}

pub fn encode_super_face_message(p: &SendParams, group: bool, f: &SuperFace) -> Vec<u8> {
    let mut elem = Vec::new();
    bytes(53, &common_elem(f), &mut elem);
    let rt = rich_text(&[elem]);
    let mb = message_body(&rt);
    let mut out = Vec::new();
    if group {
        bytes(1, &routing_grp(p.uin), &mut out);
        bytes(2, &content_head_group(), &mut out);
    } else {
        bytes(1, &routing_c2c(p.uin), &mut out);
        bytes(2, &content_head(), &mut out);
    }
    bytes(3, &mb, &mut out);
    uint32(4, p.client_seq, &mut out);
    uint32(5, p.random, &mut out);
    bytes(6, &[], &mut out);
    uint32(8, 0, &mut out);
    uint32(9, 0, &mut out);
    bytes(12, &ctrl(p.msg_flag), &mut out);
    uint32(14, 0, &mut out);
    out
}

pub(crate) fn face_elem(face_id: i32) -> Vec<u8> {
    let mut f = Vec::new();
    uint32(1, face_id as u32, &mut f);
    let mut e = Vec::new();
    bytes(2, &f, &mut e);
    e
}

pub(crate) fn small_face_elem(face_id: i32) -> Vec<u8> {
    let mut q = Vec::new();
    uint32(1, face_id as u32, &mut q);
    string(2, "", &mut q);
    string(3, "", &mut q);
    let mut c = Vec::new();
    uint32(1, 33, &mut c);
    bytes(2, &q, &mut c);
    uint32(3, 1, &mut c);
    let mut e = Vec::new();
    bytes(53, &c, &mut e);
    e
}

pub(crate) fn build_text_message(p: &SendParams, group: bool, elem: &[u8]) -> Vec<u8> {
    let rt = rich_text(&[elem.to_vec()]);
    let mb = message_body(&rt);
    let mut out = Vec::new();
    if group {
        bytes(1, &routing_grp(p.uin), &mut out);
        bytes(2, &content_head_group(), &mut out);
    } else {
        bytes(1, &routing_c2c(p.uin), &mut out);
        bytes(2, &content_head(), &mut out);
    }
    bytes(3, &mb, &mut out);
    uint32(4, p.client_seq, &mut out);
    uint32(5, p.random, &mut out);
    bytes(6, &[], &mut out);
    uint32(8, 0, &mut out);
    uint32(9, 0, &mut out);
    bytes(12, &ctrl(p.msg_flag), &mut out);
    uint32(14, 0, &mut out);
    out
}

pub fn encode_face_message(
    p: &SendParams,
    group: bool,
    face_id: i32,
    sf: Option<&SuperFace>,
) -> Vec<u8> {
    let elem = if let Some(f) = sf {
        let mut e = Vec::new();
        bytes(53, &common_elem(f), &mut e);
        e
    } else if face_id < 260 {
        face_elem(face_id)
    } else {
        small_face_elem(face_id)
    };
    build_text_message(p, group, &elem)
}

pub fn elem_text(s: &str) -> Vec<u8> {
    let mut t = Vec::new();
    string(1, s, &mut t);
    let mut e = Vec::new();
    bytes(1, &t, &mut e);
    e
}

pub fn elem_face(face_id: i32, sf: Option<&SuperFace>) -> Vec<u8> {
    if let Some(f) = sf {
        let mut e = Vec::new();
        bytes(53, &common_elem(f), &mut e);
        e
    } else if face_id < 260 {
        face_elem(face_id)
    } else {
        small_face_elem(face_id)
    }
}

pub fn encode_elems_message(p: &SendParams, group: bool, elems: &[Vec<u8>]) -> Vec<u8> {
    let rt = rich_text(elems);
    let mb = message_body(&rt);
    let mut out = Vec::new();
    if group {
        bytes(1, &routing_grp(p.uin), &mut out);
        bytes(2, &content_head_group(), &mut out);
    } else {
        bytes(1, &routing_c2c(p.uin), &mut out);
        bytes(2, &content_head(), &mut out);
    }
    bytes(3, &mb, &mut out);
    uint32(4, p.client_seq, &mut out);
    uint32(5, p.random, &mut out);
    bytes(6, &[], &mut out);
    uint32(8, 0, &mut out);
    uint32(9, 0, &mut out);
    bytes(12, &ctrl(p.msg_flag), &mut out);
    uint32(14, 0, &mut out);
    out
}
