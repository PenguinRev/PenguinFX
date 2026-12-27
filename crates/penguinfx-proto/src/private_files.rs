//! Private (C2C) file upload/download payloads and file messages.

use crate::*;

pub fn encode_private_file_upload_preflight(
    sender_uid: &str,
    receiver_uid: &str,
    file_name: &str,
    file_size: u64,
    sha1: &[u8],
    md5: &[u8],
    md5_10m: &[u8],
) -> Vec<u8> {
    let mut up = Vec::new();
    string(10, sender_uid, &mut up);
    string(20, receiver_uid, &mut up);
    uint64(30, file_size, &mut up);
    string(40, file_name, &mut up);
    bytes(50, md5_10m, &mut up);
    bytes(60, sha1, &mut up);
    string(70, "/", &mut up);
    bytes(110, md5, &mut up);
    bytes(120, &[], &mut up);
    let mut body = Vec::new();
    uint32(1, 1700, &mut body);
    uint32(2, 0, &mut body);
    bytes(19, &up, &mut body);
    uint32(101, 3, &mut body);
    uint32(102, 1, &mut body);
    uint32(200, 1, &mut body);
    encode_envelope(OidbCmd::PrivateFile, 1700, &body)
}

pub struct PrivateFileUploadResp {
    pub ret_code: i32,
    pub ret_msg: String,
    pub upload_ip: String,
    pub upload_domain: String,
    pub upload_port: u32,
    pub uuid: String,
    pub upload_key: Vec<u8>,
    pub file_exist: bool,
    pub upload_ip_list: Vec<String>,
    pub upload_https_port: u32,
    pub upload_https_domain: String,
    pub upload_dns: String,
    pub upload_lanip: String,
    pub file_addon: String,
    pub rtp_in_ip: String,
    pub rtp_in_port: u32,
    pub media_platform_upload_key: Vec<u8>,
}

pub fn decode_private_file_upload(b: &[u8]) -> Option<PrivateFileUploadResp> {
    let mut up: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 19 && w == 2 {
            up = Some(d);
        }
    });
    let up = up?;
    let mut r = PrivateFileUploadResp {
        ret_code: 0,
        ret_msg: String::new(),
        upload_ip: String::new(),
        upload_domain: String::new(),
        upload_port: 0,
        uuid: String::new(),
        upload_key: Vec::new(),
        file_exist: false,
        upload_ip_list: Vec::new(),
        upload_https_port: 0,
        upload_https_domain: String::new(),
        upload_dns: String::new(),
        upload_lanip: String::new(),
        file_addon: String::new(),
        rtp_in_ip: String::new(),
        rtp_in_port: 0,
        media_platform_upload_key: Vec::new(),
    };
    for_each_field(up, |f, w, v, d| match (f, w) {
        (10, 0) => r.ret_code = v as i32,
        (20, 2) => r.ret_msg = String::from_utf8_lossy(d).to_string(),
        (60, 2) => r.upload_ip = String::from_utf8_lossy(d).to_string(),
        (70, 2) => r.upload_domain = String::from_utf8_lossy(d).to_string(),
        (80, 0) => r.upload_port = v as u32,
        (90, 2) => r.uuid = String::from_utf8_lossy(d).to_string(),
        (100, 2) => r.upload_key = d.to_vec(),
        (110, 0) => r.file_exist = v != 0,
        (130, 2) => r
            .upload_ip_list
            .push(String::from_utf8_lossy(d).to_string()),
        (140, 0) => r.upload_https_port = v as u32,
        (150, 2) => r.upload_https_domain = String::from_utf8_lossy(d).to_string(),
        (160, 2) => r.upload_dns = String::from_utf8_lossy(d).to_string(),
        (170, 2) => r.upload_lanip = String::from_utf8_lossy(d).to_string(),
        (200, 2) => r.file_addon = String::from_utf8_lossy(d).to_string(),
        (210, 2) => {
            let mut in_ip = 0u32;
            let mut in_port = 0u32;
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (3, 0) => in_ip = v2 as u32,
                (4, 0) => in_port = v2 as u32,
                (3, 5) if d2.len() == 4 => in_ip = u32::from_le_bytes([d2[0], d2[1], d2[2], d2[3]]),
                _ => {}
            });
            if in_ip != 0 && in_port > 0 {
                r.rtp_in_ip = ipv4_string(in_ip);
                r.rtp_in_port = in_port;
            }
        }
        (220, 2) => r.media_platform_upload_key = d.to_vec(),
        _ => {}
    });
    Some(r)
}

pub fn encode_private_file_download(receiver_uid: &str, file_id: &str, file_hash: &str) -> Vec<u8> {
    let mut inner = Vec::new();
    string(10, receiver_uid, &mut inner);
    string(20, file_id, &mut inner);
    uint32(30, 2, &mut inner);
    string(60, file_hash, &mut inner);
    uint32(601, 0, &mut inner);
    let mut body = Vec::new();
    uint32(1, 1200, &mut body);
    uint32(2, 1, &mut body);
    bytes(14, &inner, &mut body);
    uint32(101, 3, &mut body);
    uint32(102, 103, &mut body);
    uint32(200, 1, &mut body);
    bytes(99999, &[0xc0, 0x85, 0x2c, 0x01], &mut body);
    encode_envelope(OidbCmd::PrivateFile, 1200, &body)
}

pub fn decode_private_file_download(b: &[u8]) -> Option<(String, u32, String)> {
    let mut body: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 14 && w == 2 {
            body = Some(d);
        }
    });
    let body = body?;
    let mut server = String::new();
    let mut port = 0u32;
    let mut url = String::new();
    for_each_field(body, |f, w, _v, d| {
        if f == 30 && w == 2 {
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (20, 2) => server = String::from_utf8_lossy(d2).to_string(),
                (40, 0) => port = v2 as u32,
                (50, 2) => url = String::from_utf8_lossy(d2).to_string(),
                _ => {}
            });
        }
    });
    if server.is_empty() || port == 0 || url.is_empty() {
        None
    } else {
        Some((server, port, url))
    }
}

pub fn encode_private_file_finalize(
    sender_uid: &str,
    receiver_uid: &str,
    file_uuid: &str,
    file_hash: &str,
) -> Vec<u8> {
    let mut inner = Vec::new();
    string(10, sender_uid, &mut inner);
    string(20, receiver_uid, &mut inner);
    string(30, file_uuid, &mut inner);
    string(40, file_hash, &mut inner);
    let mut body = Vec::new();
    uint32(1, 800, &mut body);
    uint32(2, 0, &mut body);
    bytes(10, &inner, &mut body);
    uint32(101, 3, &mut body);
    uint32(102, 1, &mut body);
    uint32(200, 1, &mut body);
    encode_envelope(OidbCmd::PrivateFile, 800, &body)
}

pub struct PrivateFileMetadata {
    pub field3: u32,
    pub field100: Vec<u8>,
    pub field101: Vec<u8>,
    pub field110: u32,
    pub timestamp1: u32,
}

pub fn decode_private_file_finalize(b: &[u8]) -> Option<PrivateFileMetadata> {
    let mut body: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 10 && w == 2 {
            body = Some(d);
        }
    });
    let body = body?;
    let mut meta: Option<&[u8]> = None;
    for_each_field(body, |f, w, _v, d| {
        if f == 30 && w == 2 {
            meta = Some(d);
        }
    });
    let meta = meta?;
    let mut m = PrivateFileMetadata {
        field3: 0,
        field100: Vec::new(),
        field101: Vec::new(),
        field110: 0,
        timestamp1: 0,
    };
    for_each_field(meta, |f, w, v, d| match (f, w) {
        (3, 0) => m.field3 = v as u32,
        (100, 2) => m.field100 = d.to_vec(),
        (101, 2) => m.field101 = d.to_vec(),
        (110, 0) => m.field110 = v as u32,
        (130, 0) => m.timestamp1 = v as u32,
        _ => {}
    });
    Some(m)
}

pub fn encode_private_file_upload_ext(
    sender_uin: u64,
    file_name: &str,
    file_size: u64,
    md5: &[u8],
    sha1: &[u8],
    file_id: &str,
    upload_key: &[u8],
    upload_host: &str,
    upload_port: u32,
) -> Vec<u8> {
    let mut busi = Vec::new();
    uint64(100, sender_uin, &mut busi);

    let mut fe = Vec::new();
    uint64(100, file_size, &mut fe);
    bytes(200, md5, &mut fe);
    bytes(300, sha1, &mut fe);
    bytes(400, md5, &mut fe);
    string(600, file_id, &mut fe);
    bytes(700, upload_key, &mut fe);

    let mut ci = Vec::new();
    uint32(100, 3, &mut ci);
    string(200, "100", &mut ci);
    uint32(300, 3, &mut ci);
    string(400, "1.1.1", &mut ci);
    uint32(600, 4, &mut ci);

    let mut ni = Vec::new();
    string(100, file_name, &mut ni);

    let mut url = Vec::new();
    uint32(1, 1, &mut url);
    string(2, upload_host, &mut url);
    let mut host = Vec::new();
    bytes(1, &url, &mut host);
    uint32(2, upload_port, &mut host);
    let mut hosts = Vec::new();
    bytes(200, &host, &mut hosts);

    let mut entry = Vec::new();
    bytes(100, &busi, &mut entry);
    bytes(200, &fe, &mut entry);
    bytes(300, &ci, &mut entry);
    bytes(400, &ni, &mut entry);
    bytes(500, &hosts, &mut entry);

    let mut out = Vec::new();
    uint32(1, 100, &mut out);
    uint32(2, 1, &mut out);
    bytes(100, &entry, &mut out);
    uint32(3, 0, &mut out);
    uint32(200, 1, &mut out);
    out
}

pub fn encode_c2c_file_message(
    user_uid: &str,
    file_id: &str,
    file_name: &str,
    file_size: u64,
    md5: &[u8],
    file_hash: &str,
    meta: Option<&PrivateFileMetadata>,
    self_uid: &str,
    client_seq: u32,
    random: u32,
    msg_flag: i32,
) -> Vec<u8> {
    let now = msg_flag as u32;
    let expire = now + 7 * 24 * 60 * 60;
    let mut nof = Vec::new();
    uint32(1, 0, &mut nof);
    string(3, file_id, &mut nof);
    bytes(4, md5, &mut nof);
    string(5, file_name, &mut nof);
    uint64(6, file_size, &mut nof);
    uint32(9, 1, &mut nof);
    uint32(50, 0, &mut nof);
    uint32(55, expire, &mut nof);
    string(57, file_hash, &mut nof);

    let mut extra = Vec::new();
    bytes(1, &nof, &mut extra);
    if let Some(m) = meta {
        let mut f2 = Vec::new();
        uint32(1, m.field110, &mut f2);
        string(4, file_id, &mut f2);
        string(5, file_name, &mut f2);
        uint32(6, m.field3, &mut f2);
        bytes(7, &m.field101, &mut f2);
        bytes(8, &m.field100, &mut f2);
        uint32(9, m.timestamp1, &mut f2);
        string(14, file_hash, &mut f2);
        string(15, self_uid, &mut f2);
        string(16, user_uid, &mut f2);
        let mut f6 = Vec::new();
        bytes(2, &f2, &mut f6);
        bytes(6, &f6, &mut extra);
    }

    let mut trans = Vec::new();
    uint32(2, 4, &mut trans);
    string(8, user_uid, &mut trans);
    let mut rh = Vec::new();
    bytes(15, &trans, &mut rh);

    let mut ch = Vec::new();
    uint32(1, 1, &mut ch);
    uint32(2, 0, &mut ch);

    let mut mb = Vec::new();
    bytes(2, &extra, &mut mb);

    let mut c = Vec::new();
    uint32(1, msg_flag as u32, &mut c);

    let mut out = Vec::new();
    bytes(1, &rh, &mut out);
    bytes(2, &ch, &mut out);
    bytes(3, &mb, &mut out);
    uint32(4, client_seq, &mut out);
    uint32(5, random, &mut out);
    bytes(6, &[], &mut out);
    uint32(8, 0, &mut out);
    uint32(9, 0, &mut out);
    bytes(12, &c, &mut out);
    uint32(14, 0, &mut out);
    out
}
