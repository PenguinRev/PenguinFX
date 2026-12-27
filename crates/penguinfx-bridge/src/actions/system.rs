//! System/profile actions: login, impl info, cookies, avatar, nickname, bio, faces.

use crate::*;
use serde_json::{json, Value};

pub(crate) fn native_login() -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    if let Some((uin, true)) = crate::session::login_state() {
        return Some(json!({ "user_id": uin, "nickname": "" }));
    }
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let uin = m.wait_login()?;
    if uin == 0 {
        return None;
    }
    Some(json!({ "user_id": uin, "nickname": "" }))
}

pub(crate) fn fetch_faces(pid: u32) -> Option<Vec<penguinfx_proto::SysFace>> {
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let req = penguinfx_proto::encode_sys_faces_request();
    let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0x9154_1", &req).ok()?;
    if st != 0 {
        return None;
    }
    let env = penguinfx_proto::decode_envelope(&resp)?;
    Some(penguinfx_proto::decode_sys_faces(&env.body))
}

pub(crate) fn act_get_cookies(body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let domain = extract(body, "domain")
        .map(|v| v.trim().trim_matches('"').to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "qun.qq.com".to_string());
    notice_request(pid, webnotice::NoticeAction::Cookies { domain })
}

pub(crate) fn act_get_csrf_token(_body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    notice_request(pid, webnotice::NoticeAction::Csrf)
}

pub(crate) fn upload_avatar(pid: u32, uin: u64, data: &[u8], command_id: u32, ext: &[u8]) -> bool {
    if data.is_empty() {
        return false;
    }
    let md5 = match hash_bytes("md5sum", data) {
        Some(v) => v,
        None => return false,
    };
    let sess_body = match raw_send(
        pid,
        "HttpConn.0x6ff_501",
        &penguinfx_proto::encode_highway_session_request(),
    ) {
        Some(v) => v,
        None => return false,
    };
    let session = match penguinfx_proto::decode_highway_session(&sess_body) {
        Some(v) => v,
        None => return false,
    };
    let head = penguinfx_proto::encode_highway_head(
        &uin.to_string(),
        command_id,
        data.len() as u64,
        0,
        data.len() as u32,
        &md5,
        &md5,
        &session.sig_session,
        ext,
    );
    let frame = penguinfx_proto::pack_highway_frame(&head, data);
    let path_str = format!("/cgi-bin/httpconn?htcmd=0x6FF0087&uin={}", uin);
    let resp = match highway_post(
        &session.servers[0].0,
        session.servers[0].1,
        &path_str,
        &frame,
    ) {
        Some(v) => v,
        None => return false,
    };
    let (rhead, _rbody) = match unpack_highway_frame(&resp) {
        Some(v) => v,
        None => return false,
    };
    match penguinfx_proto::decode_highway_response_head(&rhead) {
        Some((ec, seg)) => ec == 0 && seg == 0,
        None => false,
    }
}

pub(crate) fn avatar_source(body: &str) -> Option<String> {
    extract(body, "image_uri")
        .or_else(|| extract(body, "file_path"))
        .or_else(|| extract(body, "path"))
        .or_else(|| extract(body, "file"))
        .map(|v| v.trim_matches('"').to_string())
}

pub(crate) fn act_set_avatar(body: &str) -> bool {
    let path = match avatar_source(body) {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut m = match mojo::Mojo::connect(pid, "control") {
        Ok(v) => v,
        Err(_) => return false,
    };
    let uin = match m.wait_login() {
        Some(v) if v > 0 => v,
        _ => return false,
    };
    let data = match load_uri(&path) {
        Some(v) => v,
        None => return false,
    };
    upload_avatar(pid, uin, &data, 90, &[])
}

pub(crate) fn impl_info() -> Value {
    let actions: Vec<Value> = ACTIONS
        .iter()
        .map(|(name, category, implemented)| {
            json!({
                "name": name,
                "category": category,
                "implemented": implemented,
            })
        })
        .collect();
    let events: Vec<Value> = EVENTS
        .iter()
        .map(|(name, implemented)| json!({ "name": name, "implemented": implemented }))
        .collect();
    let request = json!({ "id": 0, "op": "status" }).to_string();
    let payload: Value = serde_json::from_str(&ask_payload(&request)).unwrap_or(Value::Null);
    json!({
        "impl": "slhook-bridge/0.2.0",
        "protocol": "milky",
        "payload": payload,
        "actions": actions,
        "events": events,
    })
}

pub(crate) fn act_custom_face_url_list(body: &str) -> Option<Value> {
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let uin = m.wait_login()?;
    if uin == 0 {
        return None;
    }
    let resp = raw_send(
        pid,
        "Faceroam.OpReq",
        &penguinfx_proto::encode_custom_face_list_request(uin),
    )?;
    let list = penguinfx_proto::decode_custom_face_list(&resp);
    if list.ret_code != 0 {
        eprintln!("custom face: ret={} msg={}", list.ret_code, list.message);
        return None;
    }
    let limit: usize = extract(body, "count")
        .and_then(|v| v.trim().trim_matches('"').parse().ok())
        .unwrap_or(usize::MAX);
    let faces: Vec<Value> = list
        .face_ids
        .iter()
        .take(limit)
        .map(|id| {
            let url = format!("https://p.qpic.cn/qq_expression/{}/{}/0", uin, id);
            json!({ "id": id, "url": url })
        })
        .collect();
    let urls: Vec<Value> = list
        .face_ids
        .iter()
        .take(limit)
        .map(|id| json!(format!("https://p.qpic.cn/qq_expression/{}/{}/0", uin, id)))
        .collect();
    let count = faces.len();
    Some(json!({ "count": count, "faces": faces, "urls": urls }))
}

pub(crate) fn act_set_nickname(body: &str) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut m = match mojo::Mojo::connect(pid, "control") {
        Ok(v) => v,
        Err(_) => return false,
    };
    let uin = match m.wait_login() {
        Some(v) if v > 0 => v,
        _ => return false,
    };
    let nick = match extract(body, "new_nickname").or_else(|| extract(body, "nickname")) {
        Some(v) => v.trim().trim_matches('"').to_string(),
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x112a_2",
        &penguinfx_proto::encode_set_profile(uin as u32, Some(&nick), None),
    )
}

pub(crate) fn act_set_bio(body: &str) -> bool {
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut m = match mojo::Mojo::connect(pid, "control") {
        Ok(v) => v,
        Err(_) => return false,
    };
    let uin = match m.wait_login() {
        Some(v) if v > 0 => v,
        _ => return false,
    };
    let bio = match extract(body, "new_bio").or_else(|| extract(body, "bio")) {
        Some(v) => v.trim().trim_matches('"').to_string(),
        None => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x112a_2",
        &penguinfx_proto::encode_set_profile(uin as u32, None, Some(&bio)),
    )
}
