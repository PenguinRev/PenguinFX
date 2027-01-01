//! NTV2 rich media upload: highway session, upload application and the
//! httpconn transfer frame.

use crate::*;

fn pb_u64(b: &[u8], f: u32) -> Option<u64> {
    fields(b)
        .into_iter()
        .find(|(n, w, _, _)| *n == f && *w == 0)
        .map(|(_, _, v, _)| v)
}

fn pb_bytes(b: &[u8], f: u32) -> Option<Vec<u8>> {
    fields(b)
        .into_iter()
        .find(|(n, w, _, _)| *n == f && *w == 2)
        .map(|(_, _, _, d)| d)
}

fn pb_str(b: &[u8], f: u32) -> Option<String> {
    pb_bytes(b, f).map(|d| String::from_utf8_lossy(&d).to_string())
}

fn ipv4_string(v: u64) -> String {
    format!(
        "{}.{}.{}.{}",
        v & 0xff,
        (v >> 8) & 0xff,
        (v >> 16) & 0xff,
        (v >> 24) & 0xff
    )
}

/// HttpConn.0x6ff_501 request body.
pub fn encode_fetch_highway() -> Vec<u8> {
    let mut body = Vec::new();
    uint32(3, 16, &mut body);
    uint32(4, 1, &mut body);
    uint32(6, 3, &mut body);
    let mut packed = Vec::new();
    for v in [1u64, 5, 10, 21] {
        varint(v, &mut packed);
    }
    bytes(7, &packed, &mut body);
    uint32(9, 2, &mut body);
    uint32(10, 9, &mut body);
    uint32(11, 8, &mut body);
    string(15, "1.0.1", &mut body);
    let mut req = Vec::new();
    bytes(0x501, &body, &mut req);
    req
}

/// Highway session: sigSession plus the servers of service type 1.
pub fn decode_fetch_highway(b: &[u8]) -> Option<(Vec<u8>, Vec<(String, u16)>)> {
    let body = pb_bytes(b, 0x501)?;
    let sig = pb_bytes(&body, 1).unwrap_or_default();
    let mut servers: Vec<(String, u16)> = Vec::new();
    for (f, w, _, d) in fields(&body) {
        if f != 3 || w != 2 {
            continue;
        }
        let service_type = pb_u64(&d, 1).unwrap_or(0);
        for (f2, w2, _, addr) in fields(&d) {
            if f2 != 2 || w2 != 2 {
                continue;
            }
            let ip = fields(&addr)
                .into_iter()
                .find(|(n, w, _, _)| *n == 2 && (*w == 5 || *w == 0))
                .map(|(_, _, v, _)| v)
                .unwrap_or(0);
            let port = pb_u64(&addr, 3).unwrap_or(0) as u16;
            if port == 0 {
                continue;
            }
            if service_type == 1 || servers.is_empty() {
                servers.push((ipv4_string(ip), port));
            }
        }
    }
    if sig.is_empty() || servers.is_empty() {
        return None;
    }
    Some((sig, servers))
}

pub struct UploadResponse {
    pub u_key: String,
    pub msg_info: Vec<u8>,
    pub compat_q_msg: Vec<u8>,
    pub servers: Vec<(String, u16)>,
    pub subs: Vec<(Vec<u8>, Vec<(String, u16)>)>,
}

fn encode_scene(
    request_type: u32,
    business_type: u32,
    group: Option<u32>,
    target_uid: &str,
) -> Vec<u8> {
    let mut scene = Vec::new();
    uint32(101, request_type, &mut scene);
    uint32(102, business_type, &mut scene);
    uint32(200, if group.is_some() { 2 } else { 1 }, &mut scene);
    if let Some(gid) = group {
        let mut g = Vec::new();
        uint32(1, gid, &mut g);
        bytes(202, &g, &mut scene);
    } else {
        let mut c = Vec::new();
        uint32(1, 2, &mut c);
        string(2, target_uid, &mut c);
        bytes(201, &c, &mut scene);
    }
    scene
}

fn wrap_upload(head: &[u8], upload: &[u8], cmd: u32) -> Vec<u8> {
    let mut body = Vec::new();
    bytes(1, head, &mut body);
    bytes(2, upload, &mut body);
    let mut env = Vec::new();
    uint32(1, cmd, &mut env);
    uint32(2, 100, &mut env);
    bytes(4, &body, &mut env);
    uint32(12, 1, &mut env);
    env
}

/// Image upload application: returns the OIDB service and envelope.
pub fn encode_image_upload(
    group: Option<u32>,
    target_uid: &str,
    size: u64,
    md5_hex: &str,
    sha1_hex: &str,
    file_name: &str,
    width: u32,
    height: u32,
    pic_format: u32,
    sub_type: u32,
    summary: &str,
) -> (String, Vec<u8>) {
    let cmd = if group.is_some() { 0x11c4 } else { 0x11c5 };
    let mut common = Vec::new();
    uint32(1, 1, &mut common);
    uint32(2, 100, &mut common);
    let mut client = Vec::new();
    uint32(1, 2, &mut client);
    let mut head = Vec::new();
    bytes(1, &common, &mut head);
    bytes(2, &encode_scene(2, 1, group, target_uid), &mut head);
    bytes(3, &client, &mut head);

    let mut file_type = Vec::new();
    uint32(1, 1, &mut file_type);
    uint32(2, pic_format, &mut file_type);
    let mut info = Vec::new();
    uint64(1, size, &mut info);
    string(2, md5_hex, &mut info);
    string(3, sha1_hex, &mut info);
    string(4, file_name, &mut info);
    bytes(5, &file_type, &mut info);
    uint32(6, width, &mut info);
    uint32(7, height, &mut info);
    uint32(9, 1, &mut info);
    let mut upload_info = Vec::new();
    bytes(1, &info, &mut upload_info);

    let mut reserve_c2c = Vec::new();
    uint32(1, sub_type, &mut reserve_c2c);
    let mut reserve_troop = Vec::new();
    uint32(1, sub_type, &mut reserve_troop);
    let mut pic = Vec::new();
    uint32(1, sub_type, &mut pic);
    let text = if summary.is_empty() {
        if sub_type == 1 {
            "[动画表情]"
        } else {
            "[图片]"
        }
    } else {
        summary
    };
    string(2, text, &mut pic);
    if group.is_none() {
        bytes(11, &reserve_c2c, &mut pic);
    } else {
        bytes(12, &reserve_troop, &mut pic);
    }
    let mut ext = Vec::new();
    bytes(1, &pic, &mut ext);

    let mut upload = Vec::new();
    bytes(1, &upload_info, &mut upload);
    put_true(2, &mut upload);
    bytes(6, &ext, &mut upload);
    uint32(7, 0, &mut upload);

    (
        format!("OidbSvcTrpcTcp.0x{:x}_100", cmd),
        wrap_upload(&head, &upload, cmd),
    )
}

pub fn decode_upload_response(b: &[u8]) -> Option<UploadResponse> {
    let upload = pb_bytes(b, 2)?;
    let u_key = pb_str(&upload, 1).unwrap_or_default();
    let msg_info = pb_bytes(&upload, 6).unwrap_or_default();
    let compat_q_msg = pb_bytes(&upload, 8).unwrap_or_default();
    let mut servers = Vec::new();
    for (f, w, _, d) in fields(&upload) {
        if f != 3 || w != 2 {
            continue;
        }
        let ip = pb_u64(&d, 1).unwrap_or(0);
        let port = pb_u64(&d, 2).unwrap_or(0) as u16;
        if port != 0 {
            servers.push((ipv4_string(ip), port));
        }
    }
    let mut subs: Vec<(Vec<u8>, Vec<(String, u16)>)> = Vec::new();
    for (f, w, _, d) in fields(&upload) {
        if f != 10 || w != 2 {
            continue;
        }
        let sub_key = pb_str(&d, 2).unwrap_or_default().into_bytes();
        let mut sub_servers = Vec::new();
        for (f2, w2, _, ip) in fields(&d) {
            if f2 != 4 || w2 != 2 {
                continue;
            }
            let addr = pb_u64(&ip, 1).unwrap_or(0);
            let port = pb_u64(&ip, 2).unwrap_or(0) as u16;
            if port != 0 {
                sub_servers.push((ipv4_string(addr), port));
            }
        }
        subs.push((sub_key, sub_servers));
    }
    Some(UploadResponse {
        u_key,
        msg_info,
        compat_q_msg,
        servers,
        subs,
    })
}

/// httpconn frame: 4-byte big-endian head length, ReqDataHighwayHead, payload.
pub fn encode_highway_frame(
    command: &str,
    cmd_id: u32,
    uin: u64,
    app_id: u32,
    seq: u32,
    file_size: u64,
    offset: u64,
    length: u32,
    ticket: &[u8],
    login_sig: &[u8],
    md5: &[u8],
    file_md5: &[u8],
    extend: &[u8],
    data: &[u8],
) -> Vec<u8> {
    let _ = app_id;
    let _ = login_sig;
    let highway_app_id: u32 = 1_600_001_604;
    let mut base = Vec::new();
    uint32(1, 1, &mut base);
    string(2, &uin.to_string(), &mut base);
    string(3, command, &mut base);
    uint32(4, seq, &mut base);
    uint32(6, highway_app_id, &mut base);
    uint32(7, 16, &mut base);
    uint32(8, cmd_id, &mut base);

    let mut seg = Vec::new();
    uint64(2, file_size, &mut seg);
    uint64(3, offset, &mut seg);
    uint32(4, length, &mut seg);
    uint32(5, 0, &mut seg);
    bytes(6, ticket, &mut seg);
    uint32(7, 0, &mut seg);
    bytes(8, md5, &mut seg);
    bytes(9, file_md5, &mut seg);

    let mut sig_head = Vec::new();
    uint32(1, 8, &mut sig_head);
    uint32(3, highway_app_id, &mut sig_head);

    let mut head = Vec::new();
    bytes(1, &base, &mut head);
    bytes(2, &seg, &mut head);
    if !extend.is_empty() {
        bytes(3, extend, &mut head);
    }
    bytes(5, &sig_head, &mut head);

    let mut frame = Vec::new();
    frame.push(0x28);
    frame.extend_from_slice(&(head.len() as u32).to_be_bytes());
    frame.extend_from_slice(&(data.len() as u32).to_be_bytes());
    frame.extend_from_slice(&head);
    frame.extend_from_slice(data);
    frame.push(0x29);
    frame
}

pub fn decode_highway_resp(b: &[u8]) -> Option<(u32, u64, u32, u32)> {
    if b.len() < 9 {
        return None;
    }
    let head_len = u32::from_be_bytes([b[1], b[2], b[3], b[4]]) as usize;
    if b.len() < 9 + head_len {
        return None;
    }
    let head = &b[9..9 + head_len];
    let error_code = pb_u64(head, 3).unwrap_or(0) as u32;
    let range = pb_u64(head, 9).unwrap_or(0);
    let is_reset = pb_u64(head, 10).unwrap_or(0) as u32;
    let seg = pb_bytes(head, 2).unwrap_or_default();
    let ret_code = pb_u64(&seg, 5).unwrap_or(0) as u32;
    Some((error_code, range, is_reset, ret_code))
}

/// First MsgInfoBody of an upload response: (fileUuid, raw body, appId).
pub fn msg_info_index(buf: &[u8]) -> Option<(String, Vec<Vec<u8>>, u32)> {
    let mut bodies = Vec::new();
    let mut uuid = String::new();
    let mut app_id = 0u32;
    for (f, w, _, d) in fields(buf) {
        if f != 1 || w != 2 {
            continue;
        }
        if uuid.is_empty() {
            if let Some(index) = pb_bytes(&d, 1) {
                uuid = pb_str(&index, 2).unwrap_or_default();
                app_id = pb_u64(&index, 7).unwrap_or(0) as u32;
            }
        }
        bodies.push(d);
    }
    if bodies.is_empty() {
        return None;
    }
    Some((uuid, bodies, app_id))
}

/// File uuid carried by a single MsgInfoBody.
pub fn body_uuid(body: &[u8]) -> Option<String> {
    let index = pb_bytes(body, 1)?;
    let uuid = pb_str(&index, 2)?;
    if uuid.is_empty() {
        None
    } else {
        Some(uuid)
    }
}

/// HTTPS slice upload (`/sliceupload`) request body.
pub fn encode_slice_upload(
    app_id: u32,
    file_uuid: &[u8],
    u_key: &str,
    start: u64,
    end: u64,
    sha1: &[u8],
    states: Option<&[Vec<u8>]>,
    data: &[u8],
) -> Vec<u8> {
    let mut body = Vec::new();
    bytes(1, file_uuid, &mut body);
    string(2, u_key, &mut body);
    uint64(3, start, &mut body);
    uint64(4, end, &mut body);
    bytes(5, sha1, &mut body);
    if let Some(list) = states {
        let mut st = Vec::new();
        for one in list {
            bytes(1, one, &mut st);
        }
        bytes(6, &st, &mut body);
    }
    bytes(7, data, &mut body);
    let mut req = Vec::new();
    uint32(1, 0, &mut req);
    uint32(2, app_id, &mut req);
    uint64(3, 2, &mut req);
    bytes(107, &body, &mut req);
    req
}

/// Slice upload response: (ret_code, ret_msg, new_u_key, slice_bitmap).
pub fn decode_slice_upload(b: &[u8]) -> Option<(u32, String, String, Vec<u8>)> {
    let ret = pb_u64(b, 4).unwrap_or(0) as u32;
    let msg = pb_str(b, 5).unwrap_or_default();
    let body = pb_bytes(b, 107).unwrap_or_default();
    let new_key = pb_str(&body, 7).unwrap_or_default();
    let bitmap = pb_bytes(&body, 5).unwrap_or_default();
    Some((ret, msg, new_key, bitmap))
}

/// 20-byte file uuid carried by a base64 msgInfo index string.
pub fn file_uuid_bytes(index_b64: &str) -> Vec<u8> {
    use base64::Engine;
    let mut t: String = index_b64.replace('-', "+").replace('_', "/");
    while t.len() % 4 != 0 {
        t.push('=');
    }
    match base64::engine::general_purpose::STANDARD.decode(t) {
        Ok(raw) => pb_bytes(&raw, 2).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

/// NTV2RichMediaHighwayExt carried in the httpconn frame.
pub fn encode_highway_ext(
    file_uuid: &str,
    u_key: &[u8],
    servers: &[(String, u16)],
    msg_info_bodies: &[Vec<u8>],
    block_size: u32,
    sha1: &[u8],
) -> Vec<u8> {
    let mut network = Vec::new();
    for (ip, port) in servers {
        let mut domain = Vec::new();
        put_true(1, &mut domain);
        string(2, ip, &mut domain);
        let mut v4 = Vec::new();
        bytes(1, &domain, &mut v4);
        uint32(2, *port as u32, &mut v4);
        bytes(1, &v4, &mut network);
    }
    let mut hash = Vec::new();
    bytes(1, sha1, &mut hash);

    let mut ext = Vec::new();
    string(1, file_uuid, &mut ext);
    bytes(2, u_key, &mut ext);
    bytes(5, &network, &mut ext);
    for body in msg_info_bodies {
        bytes(6, body, &mut ext);
    }
    uint32(10, block_size, &mut ext);
    bytes(11, &hash, &mut ext);
    ext
}

/// Elem carrying a group media item (commonElem serviceType 48).
pub fn elem_common_msg_info(msg_info: &[u8], business_type: u32) -> Vec<u8> {
    let mut ce = Vec::new();
    uint32(1, 48, &mut ce);
    bytes(2, msg_info, &mut ce);
    uint32(3, business_type, &mut ce);
    let mut elem = Vec::new();
    bytes(53, &ce, &mut elem);
    elem
}

/// Elem carrying a private image (notOnlineImage, field 4).
pub fn elem_not_online_image(compat: &[u8]) -> Vec<u8> {
    let mut elem = Vec::new();
    bytes(4, compat, &mut elem);
    elem
}

/// Record (voice) upload application.
pub fn encode_record_upload(
    group: Option<u32>,
    target_uid: &str,
    size: u64,
    md5_hex: &str,
    sha1_hex: &str,
    duration: u32,
) -> (String, Vec<u8>) {
    let cmd = if group.is_some() { 0x126e } else { 0x126d };
    let mut common = Vec::new();
    uint32(1, 1, &mut common);
    uint32(2, 100, &mut common);
    let mut client = Vec::new();
    uint32(1, 2, &mut client);
    let mut head = Vec::new();
    bytes(1, &common, &mut head);
    bytes(2, &encode_scene(1, 3, group, target_uid), &mut head);
    bytes(3, &client, &mut head);

    let mut file_type = Vec::new();
    uint32(1, 3, &mut file_type);
    uint32(4, 1, &mut file_type);
    let mut info = Vec::new();
    uint64(1, size, &mut info);
    string(2, md5_hex, &mut info);
    string(3, sha1_hex, &mut info);
    string(4, &format!("{}.amr", md5_hex), &mut info);
    bytes(5, &file_type, &mut info);
    uint32(8, duration, &mut info);
    let mut upload_info = Vec::new();
    bytes(1, &info, &mut upload_info);

    let mut ptt = Vec::new();
    if group.is_some() {
        bytes(12, &[0x08, 0x00, 0x38, 0x00], &mut ptt);
        bytes(
            13,
            &[0x9a, 0x01, 0x07, 0xaa, 0x03, 0x04, 0x08, 0x08, 0x12, 0x00],
            &mut ptt,
        );
    } else {
        bytes(11, &[0x08, 0x00, 0x38, 0x00], &mut ptt);
        bytes(
            13,
            &[
                0x9a, 0x01, 0x0b, 0xaa, 0x03, 0x08, 0x08, 0x04, 0x12, 0x04, 0x00, 0x00, 0x00, 0x00,
            ],
            &mut ptt,
        );
    }
    let mut ext = Vec::new();
    bytes(3, &ptt, &mut ext);

    let mut upload = Vec::new();
    bytes(1, &upload_info, &mut upload);
    put_true(2, &mut upload);
    bytes(6, &ext, &mut upload);

    (
        format!("OidbSvcTrpcTcp.0x{:x}_100", cmd),
        wrap_upload(&head, &upload, cmd),
    )
}

/// Video upload application (main file plus optional thumbnail sub-file).
pub fn encode_video_upload(
    group: Option<u32>,
    target_uid: &str,
    size: u64,
    md5_hex: &str,
    sha1_hex: &str,
    width: u32,
    height: u32,
    duration: u32,
    thumb: Option<(u64, &str, &str, &str, u32, u32, u32)>,
) -> (String, Vec<u8>) {
    let cmd = if group.is_some() { 0x11ea } else { 0x11e9 };
    let mut common = Vec::new();
    uint32(1, 1, &mut common);
    uint32(2, 100, &mut common);
    let mut client = Vec::new();
    uint32(1, 2, &mut client);
    let mut head = Vec::new();
    bytes(1, &common, &mut head);
    bytes(2, &encode_scene(2, 2, group, target_uid), &mut head);
    bytes(3, &client, &mut head);

    let mut file_type = Vec::new();
    uint32(1, 2, &mut file_type);
    let mut info = Vec::new();
    uint64(1, size, &mut info);
    string(2, md5_hex, &mut info);
    string(3, sha1_hex, &mut info);
    string(4, "video.mp4", &mut info);
    bytes(5, &file_type, &mut info);
    uint32(6, width, &mut info);
    uint32(7, height, &mut info);
    uint32(8, duration, &mut info);
    let mut upload_info = Vec::new();
    bytes(1, &info, &mut upload_info);

    let mut upload = Vec::new();
    bytes(1, &upload_info, &mut upload);
    if let Some((tsize, tmd5, tsha1, text, fmt, tw, th)) = thumb {
        let mut ttype = Vec::new();
        uint32(1, 1, &mut ttype);
        uint32(2, fmt, &mut ttype);
        let mut tinfo = Vec::new();
        uint64(1, tsize, &mut tinfo);
        string(2, tmd5, &mut tinfo);
        string(3, tsha1, &mut tinfo);
        string(4, &format!("video.{}", text), &mut tinfo);
        bytes(5, &ttype, &mut tinfo);
        uint32(6, tw, &mut tinfo);
        uint32(7, th, &mut tinfo);
        let mut tupload = Vec::new();
        bytes(1, &tinfo, &mut tupload);
        uint32(2, 100, &mut tupload);
        bytes(1, &tupload, &mut upload);
    }
    put_true(2, &mut upload);

    let mut pic = Vec::new();
    string(2, "", &mut pic);
    let mut video = Vec::new();
    bytes(3, &[0x80, 0x01, 0x00], &mut video);
    let mut ext = Vec::new();
    bytes(1, &pic, &mut ext);
    bytes(2, &video, &mut ext);
    bytes(6, &ext, &mut upload);

    (
        format!("OidbSvcTrpcTcp.0x{:x}_100", cmd),
        wrap_upload(&head, &upload, cmd),
    )
}
