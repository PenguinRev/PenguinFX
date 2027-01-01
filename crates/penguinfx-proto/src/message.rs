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

pub fn elem_text_reserved(s: &str, reserve: Option<&[u8]>) -> Vec<u8> {
    let mut text = Vec::new();
    string(1, s, &mut text);
    if let Some(r) = reserve {
        bytes(12, r, &mut text);
    }
    let mut elem = Vec::new();
    bytes(1, &text, &mut elem);
    elem
}

/// Mention ("at") rides on a text element whose pbReserve(12) carries
/// MentionExtraSend {3: type, 4: uin, 5: 0, 9: uid}.
pub fn elem_mention(s: &str, uin: u32, uid: &str, all: bool) -> Vec<u8> {
    let mut extra = Vec::new();
    uint32(3, if all { 1 } else { 2 }, &mut extra);
    uint32(4, if all { 0 } else { uin }, &mut extra);
    uint32(5, 0, &mut extra);
    string(9, if all { "all" } else { uid }, &mut extra);
    elem_text_reserved(s, Some(&extra))
}

/// Quote/reply element: Elem.srcMsg(45) { 1: origSeqs, 2: senderUin, 3: time }.
pub fn elem_reply(seq: u32, sender_uin: u64, time: u32) -> Vec<u8> {
    let mut src = Vec::new();
    uint32(1, seq, &mut src);
    if sender_uin > 0 {
        uint64(2, sender_uin, &mut src);
    }
    if time > 0 {
        uint32(3, time, &mut src);
    }
    let mut elem = Vec::new();
    bytes(45, &src, &mut elem);
    elem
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

fn pb_bytes(b: &[u8], field: u32) -> Option<Vec<u8>> {
    fields(b)
        .into_iter()
        .find(|(f, w, _, _)| *f == field && *w == 2)
        .map(|(_, _, _, d)| d)
}

fn pb_str(b: &[u8], field: u32) -> Option<String> {
    pb_bytes(b, field).map(|d| String::from_utf8_lossy(&d).to_string())
}

/// Split a decoded resource id into the FileId fields that decide which rich
/// media download service QQ expects: store(3), app(4), ttl(10).
pub fn decode_file_id(b: &[u8]) -> (u32, u32, u32, u32) {
    let mut store = 0;
    let mut app = 0;
    let mut ttl = 0;
    let mut upload = 0;
    for (f, w, v, _d) in fields(b) {
        if w != 0 {
            continue;
        }
        match f {
            4 => app = v as u32,
            5 => upload = (v / 1_000_000) as u32,
            10 => ttl = v as u32,
            _ => {}
        }
    }
    let _ = &mut store;
    (store, app, ttl, upload)
}

/// NTV2 rich media download request: the OIDB command, request/business type
/// and scene all follow from the resource's app id.
pub fn encode_rich_media_download(
    app_id: u32,
    store_id: u32,
    ttl: u32,
    upload_time: u32,
    resource: &str,
    group_uin: Option<u32>,
    target_uid: &str,
) -> Option<(String, Vec<u8>)> {
    let (cmd, req_type, biz_type, scene_type) = match app_id {
        1402 => (0x126d, 1, 3, 1),
        1403 => (0x126e, 1, 3, 2),
        1406 => (0x11c5, 2, 1, 1),
        1407 => (0x11c4, 2, 1, 2),
        1413 | 1414 => (0x11e9, 2, 2, 1),
        1415 | 1416 => (0x11ea, 2, 2, 2),
        _ => return None,
    };
    let sub_type = if app_id == 1414 || app_id == 1416 {
        100
    } else {
        0
    };

    let mut node = Vec::new();
    string(2, resource, &mut node);
    uint32(3, store_id, &mut node);
    if upload_time != 0 {
        uint32(4, upload_time, &mut node);
    }
    uint32(5, ttl, &mut node);
    uint32(6, sub_type, &mut node);
    let mut download = Vec::new();
    bytes(1, &node, &mut download);

    let mut common = Vec::new();
    uint32(1, 1, &mut common);
    uint32(2, 200, &mut common);

    let mut scene = Vec::new();
    uint32(101, req_type, &mut scene);
    uint32(102, biz_type, &mut scene);
    uint32(200, scene_type, &mut scene);
    if scene_type == 2 {
        let gid = group_uin?;
        let mut group = Vec::new();
        uint32(1, gid, &mut group);
        bytes(202, &group, &mut scene);
    } else if !target_uid.is_empty() {
        let mut c2c = Vec::new();
        uint32(1, 2, &mut c2c);
        string(2, target_uid, &mut c2c);
        bytes(201, &c2c, &mut scene);
    }

    let mut client = Vec::new();
    uint32(1, 2, &mut client);

    let mut head = Vec::new();
    bytes(1, &common, &mut head);
    bytes(2, &scene, &mut head);
    bytes(3, &client, &mut head);

    let mut body = Vec::new();
    bytes(1, &head, &mut body);
    bytes(3, &download, &mut body);

    let mut env = Vec::new();
    uint32(1, cmd, &mut env);
    uint32(2, 200, &mut env);
    bytes(4, &body, &mut env);
    uint32(12, 0, &mut env);
    Some((format!("OidbSvcTrpcTcp.0x{:x}_200", cmd), env))
}

/// NTV2 rich media download response -> `https://domain + urlPath + rKeyParam`.
pub fn decode_rich_media_download(b: &[u8]) -> Option<String> {
    let download = pb_bytes(b, 3)?;
    let rkey = pb_str(&download, 1).unwrap_or_default();
    let info = pb_bytes(&download, 3)?;
    let domain = pb_str(&info, 1).unwrap_or_default();
    let path = pb_str(&info, 2).unwrap_or_default();
    if domain.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("https://{}{}{}", domain, path, rkey))
}

/// One node of a merged forward, as QQ's long-message service expects it.
pub fn encode_forward_node(
    sender_uid: &str,
    sender_name: &str,
    group: Option<u32>,
    peer_uid: &str,
    elems: &[Vec<u8>],
    seq: u32,
    now: u32,
) -> Vec<u8> {
    let mut routing = Vec::new();
    if !sender_uid.is_empty() {
        string(2, sender_uid, &mut routing);
    }
    if let Some(gid) = group {
        let mut g = Vec::new();
        uint32(1, gid, &mut g);
        string(4, sender_name, &mut g);
        uint32(5, 2, &mut g);
        bytes(8, &g, &mut routing);
    } else {
        if !peer_uid.is_empty() {
            string(6, peer_uid, &mut routing);
        }
        let mut c = Vec::new();
        string(6, sender_name, &mut c);
        bytes(7, &c, &mut routing);
    }

    let mut head = Vec::new();
    uint32(1, if group.is_some() { 82 } else { 166 }, &mut head);
    uint32(4, seq.wrapping_mul(2654435761) & 0x7fff_ffff, &mut head);
    uint32(5, seq, &mut head);
    uint32(6, now, &mut head);
    uint32(7, 1, &mut head);
    uint32(11, seq, &mut head);
    let msg_uid = 1_000_000_000_000u64 + (seq as u64 % 9_000_000_000_000);
    uint32(12, msg_uid as u32, &mut head);
    if !sender_uid.is_empty() {
        bytes(15, &[], &mut head);
    }

    let mut rich = Vec::new();
    for e in elems {
        bytes(2, e, &mut rich);
    }
    let mut body = Vec::new();
    bytes(1, &rich, &mut body);

    let mut msg = Vec::new();
    bytes(1, &routing, &mut msg);
    bytes(2, &head, &mut msg);
    bytes(3, &body, &mut msg);
    msg
}

/// PbMultiMsgTransmit with a single `MultiMsg` bundle holding every node.
pub fn encode_multimsg_payload(nodes: &[Vec<u8>]) -> Vec<u8> {
    let mut new = Vec::new();
    for node in nodes {
        bytes(1, node, &mut new);
    }
    let mut item = Vec::new();
    string(1, "MultiMsg", &mut item);
    bytes(2, &new, &mut item);
    let mut transmit = Vec::new();
    bytes(2, &item, &mut transmit);
    transmit
}

pub fn gzip_bytes(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    if enc.write_all(data).is_ok() {
        if let Ok(out) = enc.finish() {
            return out;
        }
    }
    Vec::new()
}

/// SsoSendLongMsg request: group forwards use msgType 3, private ones 1.
pub fn encode_long_msg_send(group: Option<u32>, peer_uid: &str, payload: &[u8]) -> Vec<u8> {
    let mut peer = Vec::new();
    string(2, peer_uid, &mut peer);

    let mut send = Vec::new();
    uint32(1, if group.is_some() { 3 } else { 1 }, &mut send);
    bytes(2, &peer, &mut send);
    if let Some(gid) = group {
        uint32(3, gid, &mut send);
    }
    bytes(4, payload, &mut send);

    let mut attr = Vec::new();
    uint32(1, 4, &mut attr);
    uint32(2, 1, &mut attr);
    uint32(3, 6, &mut attr);

    let mut req = Vec::new();
    bytes(2, &send, &mut req);
    bytes(15, &attr, &mut req);
    req
}

pub fn decode_long_msg_res_id(b: &[u8]) -> Option<String> {
    let send = pb_bytes(b, 2)?;
    let res = pb_str(&send, 3)?;
    if res.is_empty() {
        None
    } else {
        Some(res)
    }
}

/// lightAppElem carrying a forward card: 0x01 marker + raw deflate.
pub fn elem_light_app(json: &str) -> Vec<u8> {
    use std::io::Write;
    let mut data = vec![0x01u8];
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    if enc.write_all(json.as_bytes()).is_ok() {
        if let Ok(out) = enc.finish() {
            data.extend_from_slice(&out);
        }
    }
    let mut la = Vec::new();
    bytes(1, &data, &mut la);
    let mut elem = Vec::new();
    bytes(51, &la, &mut elem);
    elem
}
