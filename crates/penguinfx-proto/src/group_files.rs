//! Group file and folder OIDB payloads plus highway upload framing.

use crate::*;

pub fn encode_group_file_list(group_uin: u32, target_dir: &str, start: u32, count: u32) -> Vec<u8> {
    let mut list = Vec::new();
    uint32(1, group_uin, &mut list);
    uint32(2, 7, &mut list);
    string(3, target_dir, &mut list);
    uint32(5, count, &mut list);
    uint32(9, 1, &mut list);
    uint32(13, start, &mut list);
    let mut inner = Vec::new();
    bytes(2, &list, &mut inner);
    let mut env = Vec::new();
    uint32(1, 0x6d8, &mut env);
    uint32(2, 1, &mut env);
    bytes(4, &inner, &mut env);
    uint32(12, 1, &mut env);
    env
}

pub struct GroupFileItem {
    pub kind: u32,
    pub id: String,
    pub name: String,
    pub size: u64,
    pub bus_id: u32,
    pub uploader: String,
    pub parent: String,
}

pub(crate) fn decode_file_item(b: &[u8]) -> Option<GroupFileItem> {
    let mut it = GroupFileItem {
        kind: 0,
        id: String::new(),
        name: String::new(),
        size: 0,
        bus_id: 0,
        uploader: String::new(),
        parent: String::new(),
    };
    let mut i = 0usize;
    while i < b.len() {
        let k = rd_varint(b, &mut i)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(b, &mut i)?;
                if f == 1 {
                    it.kind = v as u32;
                }
            }
            2 => {
                let l = rd_varint(b, &mut i)? as usize;
                if i + l > b.len() {
                    return None;
                }
                let sub = &b[i..i + l];
                i += l;
                if f == 2 || f == 3 {
                    let mut j = 0usize;
                    while j < sub.len() {
                        let k2 = rd_varint(sub, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            0 => {
                                let v = rd_varint(sub, &mut j)?;
                                if f2 == 3 && it.kind == 1 {
                                    it.size = v;
                                } else if f2 == 4 && it.kind == 1 {
                                    it.bus_id = v as u32;
                                }
                            }
                            2 => {
                                let l2 = rd_varint(sub, &mut j)? as usize;
                                if j + l2 > sub.len() {
                                    return None;
                                }
                                let sv = &sub[j..j + l2];
                                j += l2;
                                let txt = String::from_utf8_lossy(sv).to_string();
                                if f2 == 1 {
                                    it.id = txt;
                                } else if f2 == 2 || f2 == 3 {
                                    it.name = txt;
                                } else if f2 == 14 {
                                    it.uploader = txt;
                                } else if f2 == 16 {
                                    it.parent = txt;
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
    Some(it)
}

pub fn decode_group_file_list(b: &[u8]) -> (Vec<GroupFileItem>, bool) {
    let mut items = Vec::new();
    let mut is_end = true;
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
                let sub = &b[i..i + l];
                i += l;
                if f == 2 {
                    let mut j = 0usize;
                    while j < sub.len() {
                        let k2 = match rd_varint(sub, &mut j) {
                            Some(v) => v,
                            None => break,
                        };
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            0 => {
                                let v = match rd_varint(sub, &mut j) {
                                    Some(v) => v,
                                    None => break,
                                };
                                if f2 == 4 {
                                    is_end = v != 0;
                                }
                            }
                            2 => {
                                let l2 = match rd_varint(sub, &mut j) {
                                    Some(v) => v as usize,
                                    None => break,
                                };
                                if j + l2 > sub.len() {
                                    break;
                                }
                                if f2 == 5 {
                                    if let Some(it) = decode_file_item(&sub[j..j + l2]) {
                                        items.push(it);
                                    }
                                }
                                j += l2;
                            }
                            _ => break,
                        }
                    }
                }
            }
            _ => break,
        }
    }
    (items, is_end)
}

pub fn encode_create_group_folder(group_uin: u32, parent_dir: &str, name: &str) -> Vec<u8> {
    let mut c = Vec::new();
    uint32(1, group_uin, &mut c);
    string(3, parent_dir, &mut c);
    string(4, name, &mut c);
    let mut inner = Vec::new();
    bytes(1, &c, &mut inner);
    let mut env = Vec::new();
    uint32(1, 0x6d7, &mut env);
    uint32(2, 0, &mut env);
    bytes(4, &inner, &mut env);
    uint32(12, 1, &mut env);
    env
}

pub fn encode_group_file_count(group_uin: u32) -> Vec<u8> {
    let mut count = Vec::new();
    uint32(1, group_uin, &mut count);
    uint32(2, 7, &mut count);
    uint32(3, 6, &mut count);
    let mut body = Vec::new();
    bytes(3, &count, &mut body);
    encode_envelope(OidbCmd::GroupFileView, 2, &body)
}

pub fn encode_group_file_space(group_uin: u32) -> Vec<u8> {
    let mut space = Vec::new();
    uint32(1, group_uin, &mut space);
    uint32(2, 7, &mut space);
    let mut body = Vec::new();
    bytes(4, &space, &mut body);
    encode_envelope(OidbCmd::GroupFileView, 3, &body)
}

pub fn encode_group_file_download(group_uin: u32, bus_id: u32, file_id: &str) -> Vec<u8> {
    let mut download = Vec::new();
    uint32(1, group_uin, &mut download);
    uint32(2, 7, &mut download);
    uint32(3, bus_id, &mut download);
    string(4, file_id, &mut download);
    let mut body = Vec::new();
    bytes(3, &download, &mut body);
    envelope_reserved(OidbCmd::GroupFile, 2, &body, 1)
}

pub fn encode_group_file_delete(group_uin: u32, bus_id: u32, file_id: &str) -> Vec<u8> {
    let mut delete = Vec::new();
    uint32(1, group_uin, &mut delete);
    uint32(3, bus_id, &mut delete);
    string(5, file_id, &mut delete);
    let mut body = Vec::new();
    bytes(4, &delete, &mut body);
    envelope_reserved(OidbCmd::GroupFile, 3, &body, 1)
}

pub fn encode_group_file_rename(
    group_uin: u32,
    bus_id: u32,
    file_id: &str,
    parent: &str,
    new_name: &str,
) -> Vec<u8> {
    let mut rename = Vec::new();
    uint32(1, group_uin, &mut rename);
    uint32(3, bus_id, &mut rename);
    string(4, file_id, &mut rename);
    string(5, parent, &mut rename);
    string(6, new_name, &mut rename);
    let mut body = Vec::new();
    bytes(5, &rename, &mut body);
    envelope_reserved(OidbCmd::GroupFile, 4, &body, 1)
}

pub fn encode_group_file_move(
    group_uin: u32,
    bus_id: u32,
    file_id: &str,
    parent: &str,
    target: &str,
) -> Vec<u8> {
    let mut mv = Vec::new();
    uint32(1, group_uin, &mut mv);
    uint32(2, 7, &mut mv);
    uint32(3, bus_id, &mut mv);
    string(4, file_id, &mut mv);
    string(5, parent, &mut mv);
    string(6, target, &mut mv);
    let mut body = Vec::new();
    bytes(6, &mv, &mut body);
    envelope_reserved(OidbCmd::GroupFile, 5, &body, 1)
}

pub fn encode_group_file_upload_preflight(
    group_uin: u32,
    bus_id: u32,
    folder_id: &str,
    file_name: &str,
    file_size: u64,
    sha1: &[u8],
    md5: &[u8],
) -> Vec<u8> {
    let mut file = Vec::new();
    uint32(1, group_uin, &mut file);
    uint32(2, 4, &mut file);
    uint32(3, bus_id, &mut file);
    uint32(4, 6, &mut file);
    string(5, folder_id, &mut file);
    string(6, file_name, &mut file);
    string(7, &format!("/{}", file_name), &mut file);
    uint64(8, file_size, &mut file);
    bytes(9, sha1, &mut file);
    bytes(10, &[], &mut file);
    bytes(11, md5, &mut file);
    tag(15, 0, &mut file);
    varint(1, &mut file);
    let mut body = Vec::new();
    bytes(1, &file, &mut body);
    envelope_reserved(OidbCmd::GroupFile, 0, &body, 1)
}

pub fn encode_group_folder_delete(group_uin: u32, folder_id: &str) -> Vec<u8> {
    let mut delete = Vec::new();
    uint32(1, group_uin, &mut delete);
    string(3, folder_id, &mut delete);
    let mut body = Vec::new();
    bytes(2, &delete, &mut body);
    envelope_reserved(OidbCmd::GroupFolder, 1, &body, 1)
}

pub fn encode_group_folder_rename(group_uin: u32, folder_id: &str, new_name: &str) -> Vec<u8> {
    let mut rename = Vec::new();
    uint32(1, group_uin, &mut rename);
    string(3, folder_id, &mut rename);
    string(4, new_name, &mut rename);
    let mut body = Vec::new();
    bytes(3, &rename, &mut body);
    envelope_reserved(OidbCmd::GroupFolder, 2, &body, 1)
}

pub struct GroupFileUploadResp {
    pub ret_code: i32,
    pub ret_msg: String,
    pub client_wording: String,
    pub upload_ip: String,
    pub server_dns: String,
    pub bus_id: i32,
    pub file_id: String,
    pub check_key: Vec<u8>,
    pub file_key: Vec<u8>,
    pub file_exist: bool,
    pub upload_port: u32,
}

pub fn decode_group_file_upload(b: &[u8]) -> Option<GroupFileUploadResp> {
    let mut upload: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            upload = Some(d);
        }
    });
    let upload = upload?;
    let mut r = GroupFileUploadResp {
        ret_code: 0,
        ret_msg: String::new(),
        client_wording: String::new(),
        upload_ip: String::new(),
        server_dns: String::new(),
        bus_id: 0,
        file_id: String::new(),
        check_key: Vec::new(),
        file_key: Vec::new(),
        file_exist: false,
        upload_port: 0,
    };
    for_each_field(upload, |f, w, v, d| match (f, w) {
        (1, 0) => r.ret_code = v as i32,
        (2, 2) => r.ret_msg = String::from_utf8_lossy(d).to_string(),
        (3, 2) => r.client_wording = String::from_utf8_lossy(d).to_string(),
        (4, 2) => r.upload_ip = String::from_utf8_lossy(d).to_string(),
        (5, 2) => r.server_dns = String::from_utf8_lossy(d).to_string(),
        (6, 0) => r.bus_id = v as i32,
        (7, 2) => r.file_id = String::from_utf8_lossy(d).to_string(),
        (8, 2) => r.check_key = d.to_vec(),
        (9, 2) => r.file_key = d.to_vec(),
        (10, 0) => r.file_exist = v != 0,
        (14, 0) => r.upload_port = v as u32,
        _ => {}
    });
    Some(r)
}

pub struct GroupFileDownloadResp {
    pub ret_code: u32,
    pub ret_msg: String,
    pub client_wording: String,
    pub download_ip: String,
    pub download_dns: String,
    pub download_url: Vec<u8>,
    pub save_file_name: String,
}

pub fn decode_group_file_download(b: &[u8]) -> Option<GroupFileDownloadResp> {
    let mut download: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 3 && w == 2 {
            download = Some(d);
        }
    });
    let download = download?;
    let mut r = GroupFileDownloadResp {
        ret_code: 0,
        ret_msg: String::new(),
        client_wording: String::new(),
        download_ip: String::new(),
        download_dns: String::new(),
        download_url: Vec::new(),
        save_file_name: String::new(),
    };
    for_each_field(download, |f, w, v, d| match (f, w) {
        (1, 0) => r.ret_code = v as u32,
        (2, 2) => r.ret_msg = String::from_utf8_lossy(d).to_string(),
        (3, 2) => r.client_wording = String::from_utf8_lossy(d).to_string(),
        (4, 2) => r.download_ip = String::from_utf8_lossy(d).to_string(),
        (5, 2) => r.download_dns = String::from_utf8_lossy(d).to_string(),
        (6, 2) => r.download_url = d.to_vec(),
        (11, 2) => r.save_file_name = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    Some(r)
}

pub struct GroupFileRetResp {
    pub ret_code: u32,
    pub ret_msg: String,
    pub client_wording: String,
}

pub fn decode_group_file_ret(b: &[u8], which: u32) -> Option<GroupFileRetResp> {
    let mut ret: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == which && w == 2 {
            ret = Some(d);
        }
    });
    let ret = ret?;
    let mut r = GroupFileRetResp {
        ret_code: 0,
        ret_msg: String::new(),
        client_wording: String::new(),
    };
    for_each_field(ret, |f, w, v, d| match (f, w) {
        (1, 0) => r.ret_code = v as u32,
        (2, 2) => r.ret_msg = String::from_utf8_lossy(d).to_string(),
        (3, 2) => r.client_wording = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    Some(r)
}

pub struct GroupFolderRet {
    pub ret_code: u32,
    pub ret_msg: String,
    pub client_wording: String,
    pub folder_id: String,
    pub folder_path: String,
    pub folder_name: String,
    pub create_time: u32,
    pub modify_time: u32,
    pub create_uin: u32,
    pub modify_uin: u32,
}

pub fn decode_group_folder_ret(b: &[u8], which: u32) -> Option<GroupFolderRet> {
    let mut ret: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == which && w == 2 {
            ret = Some(d);
        }
    });
    let ret = ret?;
    let mut r = GroupFolderRet {
        ret_code: 0,
        ret_msg: String::new(),
        client_wording: String::new(),
        folder_id: String::new(),
        folder_path: String::new(),
        folder_name: String::new(),
        create_time: 0,
        modify_time: 0,
        create_uin: 0,
        modify_uin: 0,
    };
    for_each_field(ret, |f, w, v, d| match (f, w) {
        (1, 0) => r.ret_code = v as u32,
        (2, 2) => r.ret_msg = String::from_utf8_lossy(d).to_string(),
        (3, 2) => r.client_wording = String::from_utf8_lossy(d).to_string(),
        (4, 2) => {
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 2) => r.folder_id = String::from_utf8_lossy(d2).to_string(),
                (2, 2) => r.folder_path = String::from_utf8_lossy(d2).to_string(),
                (3, 2) => r.folder_name = String::from_utf8_lossy(d2).to_string(),
                (4, 0) => r.create_time = v2 as u32,
                (5, 0) => r.modify_time = v2 as u32,
                (6, 0) => r.create_uin = v2 as u32,
                (9, 0) => r.modify_uin = v2 as u32,
                _ => {}
            });
        }
        _ => {}
    });
    Some(r)
}

pub fn decode_group_file_count(b: &[u8]) -> Option<(u32, u32)> {
    let mut count: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 3 && w == 2 {
            count = Some(d);
        }
    });
    let count = count?;
    let mut file_count = 0u32;
    let mut max_count = 10000u32;
    for_each_field(count, |f, w, v, _d| {
        if w == 0 {
            if f == 4 {
                file_count = v as u32;
            } else if f == 6 {
                max_count = v as u32;
            }
        }
    });
    Some((file_count, max_count))
}

pub fn decode_group_file_space(b: &[u8]) -> Option<(u64, u64)> {
    let mut space: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 4 && w == 2 {
            space = Some(d);
        }
    });
    let space = space?;
    let mut total = 0u64;
    let mut used = 0u64;
    for_each_field(space, |f, w, v, _d| {
        if w == 0 {
            if f == 4 {
                total = v;
            } else if f == 5 {
                used = v;
            }
        }
    });
    Some((used, total))
}

pub fn encode_highway_session_request() -> Vec<u8> {
    let mut hc = Vec::new();
    uint32(1, 0, &mut hc);
    uint32(2, 0, &mut hc);
    uint32(3, 16, &mut hc);
    uint32(4, 1, &mut hc);
    uint32(6, 3, &mut hc);
    for v in [1u32, 5, 10, 21] {
        uint32(7, v, &mut hc);
    }
    uint32(9, 2, &mut hc);
    uint32(10, 9, &mut hc);
    uint32(11, 8, &mut hc);
    string(15, "1.0.1", &mut hc);
    let mut out = Vec::new();
    bytes(0x501, &hc, &mut out);
    out
}

pub struct HighwaySession {
    pub sig_session: Vec<u8>,
    pub servers: Vec<(String, u32)>,
}

pub(crate) fn ipv4_string(v: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        v & 0xff,
        (v >> 8) & 0xff,
        (v >> 16) & 0xff,
        (v >> 24) & 0xff
    )
}

pub fn decode_highway_session(b: &[u8]) -> Option<HighwaySession> {
    let mut hc: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 0x501 && w == 2 {
            hc = Some(d);
        }
    });
    let hc = hc?;
    let mut sig = Vec::new();
    let mut servers = Vec::new();
    for_each_field(hc, |f, w, _v, d| {
        if w != 2 {
            return;
        }
        if f == 1 {
            sig = d.to_vec();
        } else if f == 3 {
            let mut service_type = 0u32;
            let mut addrs: Vec<(String, u32)> = Vec::new();
            for_each_field(d, |f2, w2, v2, d2| {
                if w2 == 0 && f2 == 1 {
                    service_type = v2 as u32;
                } else if w2 == 2 && f2 == 2 {
                    let mut ip = 0u32;
                    let mut port = 0u32;
                    for_each_field(d2, |f3, w3, v3, d3| {
                        if f3 == 2 && w3 == 5 && d3.len() == 4 {
                            ip = u32::from_le_bytes([d3[0], d3[1], d3[2], d3[3]]);
                        } else if f3 == 3 && w3 == 0 {
                            port = v3 as u32;
                        }
                    });
                    if ip != 0 && port > 0 {
                        addrs.push((ipv4_string(ip), port));
                    }
                }
            });
            if service_type == 1 {
                servers.extend(addrs);
            }
        }
    });
    if sig.is_empty() || servers.is_empty() {
        None
    } else {
        Some(HighwaySession {
            sig_session: sig,
            servers,
        })
    }
}

pub fn encode_file_upload_ext(
    sender_uin: u64,
    group_uin: u64,
    bus_id: u32,
    file_name: &str,
    file_size: u64,
    md5: &[u8],
    file_id: &str,
    upload_key: &[u8],
    check_key: &[u8],
    upload_host: &str,
    upload_port: u32,
) -> Vec<u8> {
    let mut busi = Vec::new();
    uint32(1, bus_id, &mut busi);
    uint64(100, sender_uin, &mut busi);
    uint64(200, group_uin, &mut busi);
    uint64(400, group_uin, &mut busi);

    let mut fe = Vec::new();
    uint64(100, file_size, &mut fe);
    bytes(200, md5, &mut fe);
    bytes(300, check_key, &mut fe);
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
    uint32(200, 0, &mut out);
    out
}

pub fn encode_highway_head(
    uin: &str,
    command_id: u32,
    file_size: u64,
    offset: u64,
    length: u32,
    chunk_md5: &[u8],
    file_md5: &[u8],
    sig_session: &[u8],
    extend: &[u8],
) -> Vec<u8> {
    let mut base = Vec::new();
    uint32(1, 1, &mut base);
    string(2, uin, &mut base);
    string(3, "PicUp.DataUp", &mut base);
    uint32(4, 0, &mut base);
    uint32(5, 0, &mut base);
    uint32(6, 1600001604, &mut base);
    uint32(7, 16, &mut base);
    uint32(8, command_id, &mut base);

    let mut seg = Vec::new();
    uint32(1, 0, &mut seg);
    uint64(2, file_size, &mut seg);
    uint64(3, offset, &mut seg);
    uint32(4, length, &mut seg);
    uint32(5, 0, &mut seg);
    bytes(6, sig_session, &mut seg);
    uint32(7, 0, &mut seg);
    bytes(8, chunk_md5, &mut seg);
    bytes(9, file_md5, &mut seg);
    uint32(10, 0, &mut seg);
    uint32(13, 0, &mut seg);

    let mut sig = Vec::new();
    uint32(1, 8, &mut sig);
    uint32(3, 1600001604, &mut sig);

    let mut out = Vec::new();
    bytes(1, &base, &mut out);
    bytes(2, &seg, &mut out);
    bytes(3, extend, &mut out);
    uint64(4, 0, &mut out);
    bytes(5, &sig, &mut out);
    out
}

pub fn pack_highway_frame(head: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + head.len() + body.len() + 1);
    out.push(0x28);
    out.extend_from_slice(&(head.len() as u32).to_be_bytes());
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(head);
    out.extend_from_slice(body);
    out.push(0x29);
    out
}

pub fn decode_highway_response_head(b: &[u8]) -> Option<(u32, u32)> {
    let mut error_code = 0u32;
    let mut seg_ret = 0u32;
    for_each_field(b, |f, w, v, d| {
        if f == 3 && w == 0 {
            error_code = v as u32;
        } else if f == 2 && w == 2 {
            for_each_field(d, |f2, w2, v2, _d2| {
                if f2 == 5 && w2 == 0 {
                    seg_ret = v2 as u32;
                }
            });
        }
    });
    Some((error_code, seg_ret))
}

pub fn encode_group_file_publish(
    group_uin: u32,
    file_id: &str,
    bus_id: u32,
    random: u32,
) -> Vec<u8> {
    let mut info = Vec::new();
    uint32(1, bus_id, &mut info);
    string(2, file_id, &mut info);
    uint32(3, random & 0x7fffffff, &mut info);
    tag(5, 0, &mut info);
    varint(1, &mut info);
    let mut body = Vec::new();
    uint32(1, group_uin, &mut body);
    uint32(2, 2, &mut body);
    bytes(3, &info, &mut body);
    let mut inner = Vec::new();
    bytes(5, &body, &mut inner);
    encode_envelope(OidbCmd::GroupSendFile, 4, &inner)
}
