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
    if out.is_empty() {
        Ok(None)
    } else {
        Ok(Some(out))
    }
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
