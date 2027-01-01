//! Message send/receive/history/recall actions.

use crate::*;
use serde_json::{json, Value};

pub(crate) fn send_face(peer: u32, face_id: i32, group: bool) -> Option<i64> {
    let pid: u32 = qq_pid().parse().ok()?;
    let faces = fetch_faces(pid).unwrap_or_default();
    let key = face_id.to_string();
    let hit = faces
        .iter()
        .find(|f| (f.qsid == key || f.em_code == key) && f.pack_id != 0 && f.sticker_id != 0);
    eprintln!(
        "face: catalog={} id={} super={} qsid={:?}",
        faces.len(),
        face_id,
        hit.is_some(),
        hit.map(|h| h.qsid.clone())
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as u32;
    let random = (now ^ (peer.rotate_left(7))) & 0x7fffffff;
    let p = penguinfx_proto::SendParams {
        uin: peer,
        text: String::new(),
        client_seq: now & 0x7fffffff,
        random,
        msg_flag: now as i32,
    };
    let sf = hit.map(|h| penguinfx_proto::SuperFace {
        qsid: h.qsid.parse::<i32>().unwrap_or(face_id),
        pack_id: h.pack_id.to_string(),
        sticker_id: h.sticker_id.to_string(),
        sticker_type: h.sticker_type,
    });
    let body = penguinfx_proto::encode_face_message(&p, group, face_id, sf.as_ref());
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let (st, _msg, resp) = m.send("MessageSvc.PbSendMsg", &body).ok()?;
    if st != 0 {
        eprintln!("face: pipe st={}", st);
        return None;
    }
    let r = penguinfx_proto::decode_send_response(&resp);
    eprintln!("face: result={} err={}", r.result, r.err_msg);
    if r.result != 0 {
        return None;
    }
    Some(if group {
        r.group_seq as i64
    } else if random != 0 {
        random as i64
    } else {
        r.private_seq as i64
    })
}

pub(crate) fn send_mixed(peer: u32, text: &str, face_id: i32, group: bool) -> Option<i64> {
    let pid: u32 = qq_pid().parse().ok()?;
    let faces = fetch_faces(pid).unwrap_or_default();
    let key = face_id.to_string();
    let hit = faces
        .iter()
        .find(|f| (f.qsid == key || f.em_code == key) && f.pack_id != 0 && f.sticker_id != 0);
    let sf = hit.map(|h| penguinfx_proto::SuperFace {
        qsid: h.qsid.parse::<i32>().unwrap_or(face_id),
        pack_id: h.pack_id.to_string(),
        sticker_id: h.sticker_id.to_string(),
        sticker_type: h.sticker_type,
    });
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as u32;
    let random = (now ^ (peer.rotate_left(7))) & 0x7fffffff;
    let p = penguinfx_proto::SendParams {
        uin: peer,
        text: String::new(),
        client_seq: now & 0x7fffffff,
        random,
        msg_flag: now as i32,
    };
    let elems = vec![
        penguinfx_proto::elem_text(text),
        penguinfx_proto::elem_face(face_id, sf.as_ref()),
    ];
    let body = penguinfx_proto::encode_elems_message(&p, group, &elems);
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let (st, _msg, resp) = m.send("MessageSvc.PbSendMsg", &body).ok()?;
    if st != 0 {
        return None;
    }
    let r = penguinfx_proto::decode_send_response(&resp);
    eprintln!("mixed: result={} err={}", r.result, r.err_msg);
    if r.result != 0 {
        return None;
    }
    Some(if group {
        r.group_seq as i64
    } else if random != 0 {
        random as i64
    } else {
        r.private_seq as i64
    })
}

pub(crate) fn send_text(peer: u32, text: &str, group: bool) -> Option<i64> {
    send_elems(peer, vec![penguinfx_proto::elem_text(text)], group)
}

/// Milky segment array -> wire elements. Ok(None) means "not a segment array,
/// fall back to plain text"; Err(kind) marks a segment type we cannot encode,
/// so the caller fails loudly instead of shipping raw JSON.
pub(crate) fn segments_elems(body: &str) -> Result<Option<Vec<Vec<u8>>>, String> {
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let items = match value.get("message").and_then(|m| m.as_array()) {
        Some(v) => v,
        None => return Ok(None),
    };
    let out = elems_of(items)?;
    if out.is_empty() {
        Ok(None)
    } else {
        Ok(Some(out))
    }
}

fn elems_of(items: &[serde_json::Value]) -> Result<Vec<Vec<u8>>, String> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for item in items {
        let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let data = item.get("data");
        match kind {
            "text" => {
                if let Some(t) = data.and_then(|d| d.get("text")).and_then(|v| v.as_str()) {
                    if !t.is_empty() {
                        out.push(penguinfx_proto::elem_text(t));
                    }
                }
            }
            "face" => {
                let raw = data.and_then(|d| d.get("face_id"));
                let fid = raw
                    .and_then(|v| v.as_str())
                    .and_then(|v| v.trim().parse::<i32>().ok())
                    .or_else(|| raw.and_then(|v| v.as_i64()).map(|v| v as i32));
                match fid {
                    Some(f) => out.push(penguinfx_proto::elem_face(f, None)),
                    None => return Err("face".to_string()),
                }
            }
            "mention" => {
                let uid = data
                    .and_then(|d| d.get("user_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let all = uid == "all" || uid.is_empty();
                let uin = if all {
                    0
                } else {
                    uid.parse::<u32>().unwrap_or(0)
                };
                let name = data.and_then(|d| d.get("name")).and_then(|v| v.as_str());
                let disp = match name {
                    Some(n) => format!("@{} ", n),
                    None if all => "@全体成员 ".to_string(),
                    None => format!("@{} ", uid),
                };
                out.push(penguinfx_proto::elem_mention(&disp, uin, uid, all));
            }
            "light_app" => {
                if let Some(payload) = data
                    .and_then(|d| d.get("json_payload"))
                    .and_then(|v| v.as_str())
                {
                    if !payload.is_empty() {
                        out.push(penguinfx_proto::elem_light_app(payload));
                    }
                }
            }
            "reply" => {
                let seq = data
                    .and_then(|d| d.get("message_seq"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if seq > 0 {
                    out.push(penguinfx_proto::elem_reply(seq as u32, 0, 0));
                }
            }
            other => return Err(other.to_string()),
        }
    }
    Ok(out)
}

fn message_items(body: &str) -> Option<Vec<serde_json::Value>> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value
        .get("message")
        .and_then(|m| m.as_array())
        .map(|a| a.to_vec())
}

fn single_forward(body: &str) -> Option<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let items = value.get("message").and_then(|m| m.as_array())?;
    if items.len() != 1 || items[0].get("type").and_then(|v| v.as_str()) != Some("forward") {
        return None;
    }
    Some(items[0].clone())
}

fn node_text(node: &serde_json::Value) -> String {
    node.get("segments")
        .and_then(|v| v.as_array())
        .map(|segs| {
            segs.iter()
                .filter_map(|s| {
                    if s.get("type").and_then(|t| t.as_str()) == Some("text") {
                        s.pointer("/data/text").and_then(|t| t.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
}

/// Send a merged forward: nodes are bundled into PbMultiMsgTransmit, uploaded
/// through SsoSendLongMsg, then announced with a `com.tencent.multimsg` card.
fn send_forward_segment(peer: u32, seg: &serde_json::Value, group: bool) -> Option<i64> {
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let self_uin = m.wait_login()?;
    if self_uin == 0 {
        return None;
    }
    let self_uid = resolve_uid_any(pid, self_uin as u32)?;
    let peer_uid = if group {
        String::new()
    } else {
        resolve_uid_any(pid, peer)?
    };
    let data = seg.get("data")?;
    let nodes = data.get("messages").and_then(|v| v.as_array())?;
    if nodes.is_empty() {
        return None;
    }
    let title = data
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("群聊的聊天记录");
    let prompt = data
        .get("prompt")
        .and_then(|v| v.as_str())
        .unwrap_or("[聊天记录]");
    let summary = data
        .get("summary")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("查看{}条转发消息", nodes.len()));
    let now = now_secs() as u32;

    let mut encoded: Vec<Vec<u8>> = Vec::new();
    let mut preview: Vec<String> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let uin = node.get("user_id").and_then(|v| v.as_i64()).unwrap_or(0) as u32;
        let name = node
            .get("sender_name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let segs = node
            .get("segments")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let elems = elems_of(&segs).ok()?;
        // A node authored by this account only renders when the message really
        // exists, so materialise it in the bot's own chat first.
        if uin as u64 == self_uin {
            send_elems(self_uin as u32, elems.clone(), false);
        }
        let uid = if uin as u64 == self_uin {
            self_uid.clone()
        } else {
            resolve_uid_any(pid, uin).unwrap_or_default()
        };
        let group_uin = if group { Some(peer) } else { None };
        encoded.push(penguinfx_proto::encode_forward_node(
            &uid,
            name,
            group_uin,
            &peer_uid,
            &elems,
            index as u32 + 1,
            now,
        ));
        let text = node_text(node);
        preview.push(if name.is_empty() {
            text
        } else {
            format!("{}: {}", name, text)
        });
    }

    let payload = penguinfx_proto::gzip_bytes(&penguinfx_proto::encode_multimsg_payload(&encoded));
    if payload.is_empty() {
        return None;
    }
    let request = penguinfx_proto::encode_long_msg_send(
        if group { Some(peer) } else { None },
        &peer_uid,
        &payload,
    );
    let raw = raw_send(
        pid,
        "trpc.group.long_msg_interface.MsgService.SsoSendLongMsg",
        &request,
    )?;
    let res_id = penguinfx_proto::decode_long_msg_res_id(&raw)?;

    let uuid = format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        now,
        peer & 0xffff,
        (now >> 8) & 0xffff,
        (now >> 16) & 0xffff,
        peer as u64 * 2654435761u64 & 0xffffffffffff
    );
    let news: Vec<serde_json::Value> = preview.iter().map(|text| json!({ "text": text })).collect();
    let extra = json!({ "filename": uuid, "tsum": encoded.len() }).to_string();
    let light = json!({
        "app": "com.tencent.multimsg",
        "config": { "autosize": 1, "forward": 1, "round": 1, "type": "normal", "width": 300 },
        "meta": {
            "detail": {
                "news": news,
                "resid": res_id,
                "source": title,
                "summary": summary,
                "uniseq": uuid
            }
        },
        "desc": "[聊天记录]",
        "extra": extra,
        "prompt": prompt,
        "ver": "0.0.0.5",
        "view": "contact"
    });
    let elem = penguinfx_proto::elem_light_app(&light.to_string());
    send_elems(peer, vec![elem], group)
}

fn read_uri(uri: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    if let Some(path) = uri.strip_prefix("file://") {
        return std::fs::read(path).ok();
    }
    if uri.starts_with("http://") || uri.starts_with("https://") {
        return reqwest::blocking::get(uri)
            .ok()?
            .bytes()
            .ok()
            .map(|b| b.to_vec());
    }
    if let Some(b64) = uri.strip_prefix("base64://") {
        return base64::engine::general_purpose::STANDARD.decode(b64).ok();
    }
    std::fs::read(uri).ok()
}

fn image_format(data: &[u8]) -> (u32, &'static str) {
    if data.starts_with(&[0xff, 0xd8]) {
        (1000, "jpg")
    } else if data.starts_with(b"\x89PNG") {
        (1001, "png")
    } else if data.starts_with(b"GIF8") {
        (1002, "gif")
    } else {
        (1000, "jpg")
    }
}

fn image_size(data: &[u8]) -> (u32, u32) {
    if data.len() > 24 && data.starts_with(b"\x89PNG") {
        let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
        let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
        return (w, h);
    }
    let mut i = 2usize;
    while i + 9 < data.len() {
        if data[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker >= 0xc0 && marker <= 0xcf && marker != 0xc4 && marker != 0xc8 && marker != 0xcc {
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
            return (w, h);
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        i += 2 + len;
    }
    (0, 0)
}

fn fetch_highway(pid: u32) -> Option<(Vec<u8>, Vec<(String, u16)>)> {
    let raw = raw_send(
        pid,
        "HttpConn.0x6ff_501",
        &penguinfx_proto::encode_fetch_highway(),
    )?;
    penguinfx_proto::decode_fetch_highway(&raw)
}

fn slice_upload_file(app_id: u32, uuid_b64: &str, u_key: &str, data: &[u8]) -> bool {
    let uuid = Vec::new();
    let _ = uuid_b64;
    if u_key.is_empty() || data.is_empty() {
        eprintln!("slice: skip app={} key={}B", app_id, u_key.len());
        return false;
    }
    let chunk = 1024 * 1024usize;
    let count = (data.len() + chunk - 1) / chunk;
    let mut state: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut states: Vec<Vec<u8>> = Vec::with_capacity(count);
    for i in 0..count {
        let start = i * chunk;
        let end = (start + chunk).min(data.len());
        if i + 1 == count {
            let d = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, data);
            states.push(d.as_ref().to_vec());
        } else {
            let blocks: Vec<[u8; 64]> = data[start..end]
                .chunks_exact(64)
                .map(|c| {
                    let mut b = [0u8; 64];
                    b.copy_from_slice(c);
                    b
                })
                .collect();
            sha1::block_api::compress(&mut state, &blocks);
            states.push(state.iter().flat_map(|v| v.to_le_bytes()).collect());
        }
    }
    let mut key = u_key.to_string();
    for i in 0..count {
        let start = i * chunk;
        let end = (start + chunk).min(data.len());
        let piece = &data[start..end];
        let sha = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, piece);
        let payload = penguinfx_proto::encode_slice_upload(
            app_id,
            &uuid,
            &key,
            start as u64,
            (end - 1) as u64,
            sha.as_ref(),
            if i == 0 { Some(&states) } else { None },
            piece,
        );
        let client = reqwest::blocking::Client::new();
        let resp = match client
            .post("https://multimedia.qfile.qq.com/sliceupload")
            .header("Accept", "*/*")
            .header(
                "User-Agent",
                "Mozilla/5.0 (compatible; MSIE 10.0; Windows NT 6.2)",
            )
            .header("Connection", "Keep-Alive")
            .header("Content-Type", "application/octet-stream")
            .header("X-Retried-Times", "0")
            .body(payload)
            .send()
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("slice: post err {}", e);
                return false;
            }
        };
        let bytes = match resp.bytes() {
            Ok(b) => b,
            Err(e) => {
                eprintln!("slice: body err {}", e);
                return false;
            }
        };
        let dec = penguinfx_proto::decode_slice_upload(&bytes);
        match dec {
            Some((0, _, new_key, _)) => {
                if !new_key.is_empty() && new_key != key {
                    key = new_key;
                }
            }
            _ => return false,
        }
    }
    true
}

fn push_highway(
    pid: u32,
    login_sig: &[u8],
    command: &str,
    servers_hint: &[(String, u16)],
    u_key: &[u8],
    file_uuid: &str,
    msg_info_bodies: &[Vec<u8>],
    sha1: &[u8],
    cmd_id: u32,
    data: &[u8],
    whole_md5: &[u8],
    block: usize,
) -> bool {
    let uin = match mojo::Mojo::connect(pid, "control")
        .ok()
        .and_then(|mut m| m.wait_login())
    {
        Some(v) if v > 0 => v,
        _ => {
            eprintln!("highway: login uin unavailable");
            return false;
        }
    };
    let (sig, servers) = match fetch_highway(pid) {
        Some(v) => v,
        None => {
            eprintln!("highway: session unavailable");
            return false;
        }
    };
    let _ = servers_hint;
    let ext = penguinfx_proto::encode_highway_ext(
        file_uuid,
        u_key,
        servers_hint,
        msg_info_bodies,
        block as u32,
        sha1,
    );
    if servers.is_empty() {
        eprintln!("highway: no servers");
        return false;
    }
    let mut url = String::new();
    let total = data.len();
    let mut offset = 0usize;
    let mut seq = 1u32;
    while offset < total {
        let len = (total - offset).min(block);
        let chunk = &data[offset..offset + len];
        let chunk_md5 = md5::compute(chunk).0;
        let frame = penguinfx_proto::encode_highway_frame(
            command,
            cmd_id,
            uin,
            0,
            seq,
            total as u64,
            offset as u64,
            len as u32,
            &sig,
            login_sig,
            &chunk_md5,
            whole_md5,
            &ext,
            chunk,
        );
        let mut chosen: Option<(u16, Vec<u8>)> = None;
        for (host, port) in servers.iter() {
            let candidate = format!(
                "http://{}:{}/cgi-bin/httpconn?htcmd=0x6FF0087&uin={}",
                host, port, uin
            );
            let client = reqwest::blocking::Client::new();
            let resp = match client
                .post(&candidate)
                .header("Connection", "Keep-Alive")
                .header("Accept-Encoding", "identity")
                .header(
                    "User-Agent",
                    "Mozilla/5.0 (compatible; MSIE 10.0; Windows NT 6.2)",
                )
                .body(frame.clone())
                .send()
            {
                Ok(r) => r,
                Err(_) => continue,
            };
            let status = resp.status().as_u16();
            let bytes = match resp.bytes() {
                Ok(b) => b,
                Err(_) => continue,
            };
            if let Some(dec) = penguinfx_proto::decode_highway_resp(&bytes) {
                if dec.0 == 0 && dec.2 == 0 {
                    chosen = Some((status, bytes.to_vec()));
                    url = candidate;
                    break;
                }
                continue;
            }
            if false {
                chosen = Some((status, bytes.to_vec()));
                url = candidate;
                break;
            }
            eprintln!(
                "highway: try {}:{} status={} decoded={:?}",
                host,
                port,
                status,
                penguinfx_proto::decode_highway_resp(&bytes)
            );
        }
        let (status, bytes) = match chosen {
            Some(v) => v,
            None => return false,
        };
        eprintln!(
            "highway: slice offset={} len={} seq={} status={} via={}",
            offset, len, seq, status, url
        );
        let _ = &bytes;
        offset += len;
        seq += 1;
        continue;
        #[allow(unreachable_code)]
        let resp = match reqwest::blocking::Client::new()
            .post(&url)
            .header("Connection", "Keep-Alive")
            .header("Accept-Encoding", "identity")
            .header(
                "User-Agent",
                "Mozilla/5.0 (compatible; MSIE 10.0; Windows NT 6.2)",
            )
            .body(frame)
            .send()
        {
            Ok(r) => r,
            Err(e) => {
                eprintln!("highway: post error={} offset={}", e, offset);
                return false;
            }
        };
        let bytes = match resp.bytes() {
            Ok(b) => b,
            Err(e) => {
                eprintln!("highway: body error={}", e);
                return false;
            }
        };
        let decoded = penguinfx_proto::decode_highway_resp(&bytes);
        eprintln!(
            "highway: cmd={} offset={} len={} seq={} decoded={:?}",
            cmd_id, offset, len, seq, decoded
        );
        match decoded {
            Some((0, _, 0, _)) => {}
            _ => return false,
        }
        offset += len;
        seq += 1;
    }
    true
}

fn upload_and_push(
    pid: u32,
    peer: u32,
    group: bool,
    data: &[u8],
    md5: [u8; 16],
    sha1: &[u8],
    service: &str,
    request: &[u8],
    cmd_id: u32,
) -> Option<penguinfx_proto::UploadResponse> {
    let _ = peer;
    let _ = group;
    let env = oidb_env(pid, service, request)?;
    if env.error_code != 0 {
        eprintln!("upload: oidb error={} service={}", env.error_code, service);
        return None;
    }
    let up = penguinfx_proto::decode_upload_response(&env.body)?;
    eprintln!(
        "upload: service={} ukey={}B msgInfo={}B servers={} subs={}",
        service,
        up.u_key.len(),
        up.msg_info.len(),
        up.servers.len(),
        up.subs.len()
    );
    if !up.u_key.is_empty() {
        let (uuid, bodies, _app) = penguinfx_proto::msg_info_index(&up.msg_info)?;
        let ok = push_highway(
            pid,
            &[][..],
            "PicUp.DataUp",
            &[],
            up.u_key.as_bytes(),
            &uuid,
            &bodies,
            sha1,
            cmd_id,
            data,
            &md5,
            1024 * 1024,
        );
        if !ok {
            eprintln!("highway: push failed service={}", service);
        }
    }
    Some(up)
}

fn upload_image_elem(
    pid: u32,
    peer: u32,
    group: bool,
    data: &[u8],
    summary: &str,
    sub: &str,
) -> Option<Vec<u8>> {
    let peer_uid = if group {
        String::new()
    } else {
        resolve_uid_any(pid, peer).unwrap_or_default()
    };
    let md5 = md5::compute(data).0;
    let sha1 = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, data);
    let (fmt, ext) = image_format(data);
    let (width, height) = image_size(data);
    let name = format!("{}.{}", hex::encode_upper(md5), ext);
    let sub_type = if sub == "sticker" { 1 } else { 0 };
    let (service, request) = penguinfx_proto::encode_image_upload(
        if group { Some(peer) } else { None },
        &peer_uid,
        data.len() as u64,
        &hex::encode_upper(md5),
        &hex::encode_upper(sha1.as_ref()),
        &name,
        width,
        height,
        fmt,
        sub_type,
        summary,
    );
    let cmd_id = if group { 1004 } else { 1003 };
    let up = upload_and_push(
        pid,
        peer,
        group,
        data,
        md5,
        sha1.as_ref(),
        &service,
        &request,
        cmd_id,
    )?;
    if group {
        Some(penguinfx_proto::elem_common_msg_info(&up.msg_info, 20))
    } else {
        Some(penguinfx_proto::elem_not_online_image(&up.compat_q_msg))
    }
}

fn upload_record_elem(pid: u32, peer: u32, group: bool, data: &[u8]) -> Option<Vec<u8>> {
    let peer_uid = if group {
        String::new()
    } else {
        resolve_uid_any(pid, peer).unwrap_or_default()
    };
    let md5 = md5::compute(data).0;
    let sha1 = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, data);
    let (service, request) = penguinfx_proto::encode_record_upload(
        if group { Some(peer) } else { None },
        &peer_uid,
        data.len() as u64,
        &hex::encode_upper(md5),
        &hex::encode_upper(sha1.as_ref()),
        1,
    );
    let cmd_id = if group { 1008 } else { 1007 };
    let up = upload_and_push(
        pid,
        peer,
        group,
        data,
        md5,
        sha1.as_ref(),
        &service,
        &request,
        cmd_id,
    )?;
    Some(penguinfx_proto::elem_common_msg_info(
        &up.msg_info,
        if group { 22 } else { 12 },
    ))
}

fn mp4_size(data: &[u8]) -> (u32, u32) {
    if let Some(pos) = data.windows(4).position(|w| w == b"tkhd") {
        if pos >= 4 {
            let start = pos - 4;
            let size = u32::from_be_bytes([
                data[start],
                data[start + 1],
                data[start + 2],
                data[start + 3],
            ]) as usize;
            let end = (start + size).min(data.len());
            if end >= start + 16 {
                let w = u32::from_be_bytes([
                    data[end - 8],
                    data[end - 7],
                    data[end - 6],
                    data[end - 5],
                ]) >> 16;
                let h = u32::from_be_bytes([
                    data[end - 4],
                    data[end - 3],
                    data[end - 2],
                    data[end - 1],
                ]) >> 16;
                if w > 0 && h > 0 {
                    return (w, h);
                }
            }
        }
    }
    (1280, 720)
}

fn upload_video_elem(
    pid: u32,
    peer: u32,
    group: bool,
    data: &[u8],
    thumb: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let thumb = thumb?;
    let peer_uid = if group {
        String::new()
    } else {
        resolve_uid_any(pid, peer).unwrap_or_default()
    };
    let md5 = md5::compute(data).0;
    let sha1 = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, data);
    let tmd5 = md5::compute(thumb).0;
    let tsha1 = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, thumb);
    let (width, height) = mp4_size(data);
    let (tw, th) = image_size(thumb);
    let (tfmt, text) = image_format(thumb);
    let (service, request) = penguinfx_proto::encode_video_upload(
        if group { Some(peer) } else { None },
        &peer_uid,
        data.len() as u64,
        &hex::encode_upper(md5),
        &hex::encode_upper(sha1.as_ref()),
        width,
        height,
        1,
        Some((
            thumb.len() as u64,
            &hex::encode_upper(tmd5),
            &hex::encode_upper(tsha1.as_ref()),
            text,
            tfmt,
            tw,
            th,
        )),
    );
    let env = oidb_env(pid, &service, &request)?;
    if env.error_code != 0 {
        eprintln!("video: oidb error={}", env.error_code);
        return None;
    }
    let up = penguinfx_proto::decode_upload_response(&env.body)?;
    eprintln!(
        "video: ukey={}B msgInfo={}B subs={}",
        up.u_key.len(),
        up.msg_info.len(),
        up.subs.len()
    );
    if !up.u_key.is_empty() {
        let (uuid, bodies, _app) = penguinfx_proto::msg_info_index(&up.msg_info)?;
        let sub_uuid = bodies
            .get(1)
            .and_then(|b| penguinfx_proto::body_uuid(b))
            .unwrap_or_else(|| uuid.clone());
        let app_main = if group { 1415 } else { 1413 };
        let app_thumb = if group { 1416 } else { 1414 };
        let _main_ok = slice_upload_file(app_main, &uuid, &up.u_key, data);
        if let Some((sub_key, _sub_servers)) = up.subs.first() {
            if !sub_key.is_empty() {
                let thumb_key = String::from_utf8_lossy(&sub_key).to_string();
                let _thumb_ok = slice_upload_file(app_thumb, &sub_uuid, &thumb_key, thumb);
            } else {
                eprintln!("video: thumb uKey empty, skip");
            }
        }
    }
    Some(penguinfx_proto::elem_common_msg_info(
        &up.msg_info,
        if group { 21 } else { 11 },
    ))
}

fn build_send_elems(
    pid: u32,
    peer: u32,
    group: bool,
    items: &[serde_json::Value],
) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    for item in items {
        let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "image" {
            let data = item.get("data").cloned().unwrap_or(serde_json::Value::Null);
            let uri = data.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            let bytes = read_uri(uri).ok_or_else(|| "image".to_string())?;
            let summary = data.get("summary").and_then(|v| v.as_str()).unwrap_or("");
            let sub = data
                .get("sub_type")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let elem = upload_image_elem(pid, peer, group, &bytes, summary, sub)
                .ok_or_else(|| "image".to_string())?;
            out.push(elem);
        } else if kind == "record" {
            let data = item.get("data").cloned().unwrap_or(serde_json::Value::Null);
            let uri = data.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            let bytes = read_uri(uri).ok_or_else(|| "record".to_string())?;
            let elem =
                upload_record_elem(pid, peer, group, &bytes).ok_or_else(|| "record".to_string())?;
            out.push(elem);
        } else if kind == "video" {
            let data = item.get("data").cloned().unwrap_or(serde_json::Value::Null);
            let uri = data.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            let bytes = read_uri(uri).ok_or_else(|| "video".to_string())?;
            let thumb = data
                .get("thumb_uri")
                .and_then(|v| v.as_str())
                .and_then(read_uri);
            let elem = upload_video_elem(pid, peer, group, &bytes, thumb.as_deref())
                .ok_or_else(|| "video".to_string())?;
            out.push(elem);
        } else {
            out.extend(elems_of(std::slice::from_ref(item))?);
        }
    }
    Ok(out)
}

pub(crate) fn send_elems(peer: u32, elems: Vec<Vec<u8>>, group: bool) -> Option<i64> {
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as u32;
    let random = (now ^ (peer.rotate_left(7))) & 0x7fffffff;
    let p = penguinfx_proto::SendParams {
        uin: peer,
        text: String::new(),
        client_seq: now & 0x7fffffff,
        random,
        msg_flag: now as i32,
    };
    let body = penguinfx_proto::encode_elems_message(&p, group, &elems);
    let (st, _msg, resp) = m.send("MessageSvc.PbSendMsg", &body).ok()?;
    if st != 0 {
        return None;
    }
    let r = penguinfx_proto::decode_send_response(&resp);
    eprintln!(
        "send: result={} seq={} random={}",
        r.result,
        if group { r.group_seq } else { r.private_seq },
        random
    );
    if r.result != 0 {
        return None;
    }
    let seq = if group { r.group_seq } else { r.private_seq };
    remember_sent(
        if group { "group" } else { "friend" },
        peer,
        seq,
        random,
        p.client_seq,
        now,
    );
    let id = if group {
        r.group_seq as i64
    } else if random != 0 {
        random as i64
    } else {
        r.private_seq as i64
    };
    Some(id)
}

pub(crate) fn latest_c2c_history(
    pid: u32,
    peer: u32,
    count: u32,
) -> Vec<penguinfx_proto::HistoryMessage> {
    let uid = match resolve_uid_any(pid, peer) {
        Some(v) => v,
        None => return Vec::new(),
    };
    let raw = match raw_send(
        pid,
        "trpc.msg.register_proxy.RegisterProxy.SsoGetRoamMsg",
        &penguinfx_proto::encode_c2c_roam_request(&uid, now_secs(), 0, count),
    ) {
        Some(v) => v,
        None => return Vec::new(),
    };
    penguinfx_proto::decode_c2c_history(&raw)
}

pub(crate) fn act_send_private(body: &str) -> Option<Value> {
    let (scene, uin) = scene_peer(body)?;
    if scene == "group" {
        return None;
    }
    if let Some(fid) =
        extract(body, "face_id").and_then(|v| v.trim_matches('"').parse::<i32>().ok())
    {
        if let Some(t) = msg_text(body) {
            let id = send_mixed(uin, &t, fid, false)?;
            return Some(json!({ "message_id": id }));
        }
        let id = send_face(uin, fid, false)?;
        return Some(json!({ "message_id": id }));
    }
    if let Some(seg) = single_forward(body) {
        let id = send_forward_segment(uin, &seg, false)?;
        return Some(json!({ "message_id": id }));
    }
    if let Some(items) = message_items(body) {
        if items.iter().any(|i| {
            matches!(
                i.get("type").and_then(|v| v.as_str()),
                Some("image") | Some("record") | Some("video")
            )
        }) {
            let pid: u32 = qq_pid().parse().ok()?;
            let elems = build_send_elems(pid, uin, false, &items).ok()?;
            let id = send_elems(uin, elems, false)?;
            return Some(json!({ "message_id": id }));
        }
    }
    let id = match segments_elems(body) {
        Ok(Some(elems)) => send_elems(uin, elems, false)?,
        Ok(None) => {
            let text = msg_text(body)?;
            send_text(uin, &text, false)?
        }
        Err(_) => return None,
    };
    let pid: u32 = qq_pid().parse().ok()?;
    let actual = latest_c2c_history(pid, uin, 5)
        .into_iter()
        .find(|m| m.msg_id == id as u32)
        .map(|m| (m.sequence, m.timestamp));
    if let Some((seq, ts)) = actual {
        let prev = last_sent("friend", uin);
        if let Some(r) = prev {
            remember_sent_inner("friend", uin, seq, r.random, r.client_seq, ts, r.seq);
        }
        return Some(json!({ "message_id": id, "message_seq": seq, "time": ts }));
    }
    let rec = last_sent("friend", uin);
    Some(match rec {
        Some(r) => json!({ "message_id": id, "message_seq": r.seq, "time": r.time }),
        None => json!({ "message_id": id }),
    })
}

pub(crate) fn act_send_group(body: &str) -> Option<Value> {
    let (scene, gid) = scene_peer(body)?;
    if scene != "group" {
        return None;
    }
    if let Some(fid) =
        extract(body, "face_id").and_then(|v| v.trim_matches('"').parse::<i32>().ok())
    {
        if let Some(t) = msg_text(body) {
            let id = send_mixed(gid, &t, fid, true)?;
            return Some(json!({ "message_id": id }));
        }
        let id = send_face(gid, fid, true)?;
        return Some(json!({ "message_id": id }));
    }
    if let Some(seg) = single_forward(body) {
        let id = send_forward_segment(gid, &seg, true)?;
        return Some(json!({ "message_id": id }));
    }
    if let Some(items) = message_items(body) {
        if items.iter().any(|i| {
            matches!(
                i.get("type").and_then(|v| v.as_str()),
                Some("image") | Some("record") | Some("video")
            )
        }) {
            let pid: u32 = qq_pid().parse().ok()?;
            let elems = build_send_elems(pid, gid, true, &items).ok()?;
            let id = send_elems(gid, elems, true)?;
            return Some(json!({ "message_id": id }));
        }
    }
    let id = match segments_elems(body) {
        Ok(Some(elems)) => send_elems(gid, elems, true)?,
        Ok(None) => {
            let text = msg_text(body)?;
            send_text(gid, &text, true)?
        }
        Err(_) => return None,
    };
    let rec = last_sent("group", gid);
    Some(match rec {
        Some(r) => json!({ "message_id": id, "message_seq": r.seq, "time": r.time }),
        None => json!({ "message_id": id }),
    })
}

pub(crate) fn act_recall_group(body: &str) -> bool {
    let (scene, peer) = match scene_peer(body) {
        Some(v) => v,
        None => return false,
    };
    if scene != "group" {
        return false;
    }
    let seq: u32 = match extract(body, "message_seq")
        .or_else(|| extract(body, "message_id"))
        .or_else(|| extract(body, "sequence"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
    {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    raw_send(
        pid,
        "trpc.msg.msg_svc.MsgService.SsoGroupRecallMsg",
        &penguinfx_proto::encode_group_recall(peer, seq),
    )
    .is_some()
}

pub(crate) fn act_recall_private(body: &str) -> bool {
    let (scene, peer) = match scene_peer(body) {
        Some(v) => v,
        None => return false,
    };
    if scene == "group" {
        return false;
    }
    let seq: u32 = match extract(body, "message_seq")
        .or_else(|| extract(body, "message_id"))
        .or_else(|| extract(body, "sequence"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
    {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let target = match resolve_uid_any(pid, peer) {
        Some(v) => v,
        None => return false,
    };
    let cached = lookup_sent("friend", peer, seq).or_else(|| last_sent("friend", peer));
    let msg_seq: u32 = cached
        .as_ref()
        .map(|r| if r.inner_seq > 0 { r.inner_seq } else { r.seq })
        .unwrap_or(seq);
    let client_seq: u32 = extract(body, "client_sequence")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .or_else(|| cached.as_ref().map(|r| r.client_seq))
        .unwrap_or(0);
    let random: u32 = extract(body, "random")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .or_else(|| cached.as_ref().map(|r| r.random))
        .unwrap_or(0);
    let ts: u32 = extract(body, "timestamp")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .or_else(|| cached.as_ref().map(|r| r.time))
        .unwrap_or_else(now_secs);
    raw_send(
        pid,
        "trpc.msg.msg_svc.MsgService.SsoC2CRecallMsg",
        &penguinfx_proto::encode_c2c_recall(&target, client_seq, msg_seq, random, ts),
    )
    .is_some()
}

pub(crate) fn act_history(body: &str, single: bool) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let (scene, peer) = scene_peer(body)?;
    let count: u32 = extract(body, "limit")
        .or_else(|| extract(body, "count"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(20)
        .clamp(1, 30);
    let start: u32 = extract(body, "start_message_seq")
        .or_else(|| extract(body, "start_sequence"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(0);
    let seq: u32 = extract(body, "message_seq")
        .or_else(|| extract(body, "message_id"))
        .or_else(|| extract(body, "sequence"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(0);
    if single {
        if seq == 0 {
            return None;
        }
        let msgs = if scene == "group" {
            let raw = raw_send(
                pid,
                "trpc.msg.register_proxy.RegisterProxy.SsoGetGroupMsg",
                &penguinfx_proto::encode_group_history_request(peer, seq, seq),
            )?;
            penguinfx_proto::decode_group_history(&raw)
        } else {
            let uid = resolve_uid_any(pid, peer)?;
            let lo = seq.saturating_sub(5);
            let hi = seq.saturating_add(5);
            let raw = raw_send(
                pid,
                "trpc.msg.register_proxy.RegisterProxy.SsoGetC2cMsg",
                &penguinfx_proto::encode_c2c_history_request(&uid, lo, hi),
            )?;
            penguinfx_proto::decode_c2c_history(&raw)
                .into_iter()
                .filter(|m| m.sequence == seq)
                .collect()
        };
        let m = msgs.first()?;
        let mut value = history_message_json(m);
        let group = if scene == "group" { Some(peer) } else { None };
        let peer_uid = if scene == "group" {
            String::new()
        } else {
            resolve_uid_any(pid, peer).unwrap_or_default()
        };
        if let Some(segments) = value.get_mut("segments") {
            fill_temp_urls(segments, pid, group, &peer_uid);
        }
        return Some(json!({ "message": value }));
    }
    let msgs = if scene == "friend" && start == 0 {
        let uid = resolve_uid_any(pid, peer)?;
        let raw = raw_send(
            pid,
            "trpc.msg.register_proxy.RegisterProxy.SsoGetRoamMsg",
            &penguinfx_proto::encode_c2c_roam_request(&uid, now_secs(), 0, count),
        )?;
        penguinfx_proto::decode_c2c_history(&raw)
    } else {
        let mut lo = if start == 0 { 1 } else { start };
        if scene == "group" && start == 0 {
            if let Some(env) = oidb_env(
                pid,
                "OidbSvcTrpcTcp.0x88d_0",
                &penguinfx_proto::encode_group_detail_request(peer as u64),
            ) {
                if let Some(g) = penguinfx_proto::decode_group_detail(&env.body) {
                    if g.last_sequence > 0 {
                        lo = g.last_sequence.saturating_sub(count).saturating_add(1);
                    }
                }
            }
        }
        let hi = lo.saturating_add(count).saturating_sub(1);
        if scene == "group" {
            let raw = raw_send(
                pid,
                "trpc.msg.register_proxy.RegisterProxy.SsoGetGroupMsg",
                &penguinfx_proto::encode_group_history_request(peer, lo, hi),
            )?;
            penguinfx_proto::decode_group_history(&raw)
        } else {
            let uid = resolve_uid_any(pid, peer)?;
            let raw = raw_send(
                pid,
                "trpc.msg.register_proxy.RegisterProxy.SsoGetC2cMsg",
                &penguinfx_proto::encode_c2c_history_request(&uid, lo, hi),
            )?;
            penguinfx_proto::decode_c2c_history(&raw)
        }
    };
    let mut msgs = msgs;
    msgs.sort_by_key(|m| m.sequence);
    let next = msgs
        .first()
        .map(|m| m.sequence.saturating_sub(1))
        .filter(|v| *v > 0);
    let mut list = history_list_json(&msgs, next);
    let group = if scene == "group" { Some(peer) } else { None };
    let peer_uid = if scene == "group" {
        String::new()
    } else {
        resolve_uid_any(pid, peer).unwrap_or_default()
    };
    if let Some(items) = list.get_mut("messages").and_then(|v| v.as_array_mut()) {
        for item in items.iter_mut() {
            if let Some(segments) = item.get_mut("segments") {
                fill_temp_urls(segments, pid, group, &peer_uid);
            }
        }
    }
    Some(list)
}

pub(crate) fn act_mark_read(body: &str) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let (scene, peer) = match scene_peer(body) {
        Some(v) => v,
        None => return false,
    };
    let seq: u32 = extract(body, "message_seq")
        .or_else(|| extract(body, "sequence"))
        .or_else(|| extract(body, "message_id"))
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(0);
    let req = if scene == "group" {
        penguinfx_proto::encode_read_report_group(peer, seq)
    } else {
        let uid = match resolve_uid_any(pid, peer) {
            Some(v) => v,
            None => return false,
        };
        let ts: u32 = extract(body, "timestamp")
            .and_then(|v| v.trim().trim_matches('"').parse().ok())
            .unwrap_or_else(now_secs);
        penguinfx_proto::encode_read_report_c2c(&uid, seq, ts)
    };
    match raw_send(pid, "trpc.msg.msg_svc.MsgService.SsoReadedReport", &req) {
        Some(resp) => penguinfx_proto::decode_read_report_result(&resp) == 0,
        None => false,
    }
}

pub(crate) fn history_message_json(m: &penguinfx_proto::HistoryMessage) -> Value {
    json!({
        "message_seq": m.sequence,
        "message_id": m.msg_id,
        "time": m.timestamp,
        "sender_id": m.sender_uin,
        "sender_name": &m.sender_name,
        "segments": if m.rich.is_empty() {
            json!([{ "type": "text", "data": { "text": &m.text } }])
        } else {
            serde_json::from_str::<Value>(&penguinfx_proto::segments_json(&m.rich))
                .unwrap_or_else(|_| json!([{ "type": "text", "data": { "text": &m.text } }]))
        },
        "text": &m.text,
    })
}

pub(crate) fn history_list_json(
    msgs: &[penguinfx_proto::HistoryMessage],
    next: Option<u32>,
) -> Value {
    let items: Vec<Value> = msgs.iter().map(history_message_json).collect();
    json!({ "messages": items, "next_message_seq": next })
}

pub(crate) fn act_get_resource_temp_url(body: &str) -> Option<Value> {
    let resource = extract(body, "resource_id")
        .or_else(|| extract(body, "file_id"))?
        .trim_matches('"')
        .to_string();
    if resource.is_empty() {
        return None;
    }
    let gid = extract(body, "group_id")
        .or_else(|| {
            if extract(body, "message_scene")
                .map(|v| v.contains("group"))
                .unwrap_or(false)
            {
                extract(body, "peer_id")
            } else {
                None
            }
        })
        .and_then(|v| v.trim().trim_matches('"').parse::<u32>().ok());
    if let Some(gid) = gid {
        let bus_id = extract(body, "bus_id")
            .and_then(|v| v.trim().trim_matches('"').parse::<u32>().ok())
            .unwrap_or(102);
        let pid: u32 = qq_pid().parse().ok()?;
        let env = oidb_env(
            pid,
            "OidbSvcTrpcTcp.0x6d6_2",
            &penguinfx_proto::encode_group_file_download(gid, bus_id, &resource),
        )?;
        if env.error_code != 0 {
            return None;
        }
        let d = penguinfx_proto::decode_group_file_download(&env.body)?;
        if d.ret_code != 0 {
            return None;
        }
        let dns = if !d.download_dns.is_empty() {
            d.download_dns
        } else {
            d.download_ip
        };
        if dns.is_empty() || d.download_url.is_empty() {
            return None;
        }
        return Some(json!({
            "url": format!(
                "https://{}/ftn_handler/{}/?fname={}",
                dns,
                hex_upper(&d.download_url),
                resource
            ),
        }));
    }
    let file_hash = extract(body, "file_hash")
        .map(|v| v.trim().trim_matches('"').to_string())
        .unwrap_or_default();
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let self_uin = m.wait_login()?;
    if self_uin == 0 {
        return None;
    }
    let self_uid = resolve_uid_any(pid, self_uin as u32)?;
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xe37_1200",
        &penguinfx_proto::encode_private_file_download(&self_uid, &resource, &file_hash),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let (server, port, url) = penguinfx_proto::decode_private_file_download(&env.body)?;
    Some(json!({ "url": format!("http://{}:{}{}&isthumb=0", server, port, url) }))
}

pub(crate) fn act_get_forwarded_messages(body: &str) -> Option<Value> {
    let forward_id = extract(body, "forward_id")
        .or_else(|| extract(body, "res_id"))
        .or_else(|| extract(body, "message_id"))?
        .trim_matches('"')
        .to_string();
    if forward_id.is_empty() {
        return None;
    }
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let self_uin = m.wait_login()?;
    if self_uin == 0 {
        return None;
    }
    let self_uid = resolve_uid_any(pid, self_uin as u32)?;
    let raw = raw_send(
        pid,
        "trpc.group.long_msg_interface.MsgService.SsoRecvLongMsg",
        &penguinfx_proto::encode_recv_long_msg(&self_uid, &forward_id),
    )?;
    let payload = penguinfx_proto::decode_recv_long_msg(&raw)?;
    let long_msg = gunzip_bytes(&payload)?;
    let nodes = penguinfx_proto::decode_forward_nodes(&long_msg);
    let items: Vec<Value> = nodes
        .iter()
        .map(|n| {
            json!({
                "message_seq": n.sequence,
                "sender_name": &n.sender_name,
                "avatar_url": "",
                "time": n.time,
                "segments": [{ "type": "text", "data": { "text": &n.text } }],
            })
        })
        .collect();
    Some(json!({ "messages": items }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message() -> penguinfx_proto::HistoryMessage {
        penguinfx_proto::HistoryMessage {
            sequence: 1,
            msg_id: 2,
            timestamp: 3,
            sender_uin: 4,
            sender_name: "n".to_string(),
            text: "hi \"x\"".to_string(),
            rich: Vec::new(),
        }
    }

    #[test]
    fn history_message_and_list_shapes() {
        let value = history_message_json(&message());
        assert_eq!(value["message_seq"], 1);
        assert_eq!(value["segments"][0]["type"], "text");
        assert_eq!(value["segments"][0]["data"]["text"], "hi \"x\"");
        assert_eq!(value["text"], "hi \"x\"");

        let list = history_list_json(&[message()], None);
        assert_eq!(list["next_message_seq"], Value::Null);
        let list = history_list_json(&[message()], Some(7));
        assert_eq!(list["next_message_seq"], 7);
    }
}
