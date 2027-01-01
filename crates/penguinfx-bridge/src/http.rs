//! Minimal HTTP/SSE server and the per-action dispatch chain.

use crate::*;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
struct ApiResponse {
    status: &'static str,
    retcode: i32,
    message: Option<String>,
    data: Value,
}

#[derive(Serialize)]
struct AuthResponse {
    status: &'static str,
    retcode: i32,
    message: String,
}

fn respond_json<T: Serialize>(stream: &mut TcpStream, code: &str, value: &T) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| {
        json!({
            "status": "failed",
            "retcode": 1500,
            "message": "serialize failed",
            "data": null,
        })
        .to_string()
    });
    respond(stream, code, "application/json", &body);
}

fn ok(stream: &mut TcpStream, data: Value) {
    respond_json(
        stream,
        "200 OK",
        &ApiResponse {
            status: "ok",
            retcode: 0,
            message: None,
            data,
        },
    );
}

fn ok_null(stream: &mut TcpStream) {
    ok(stream, Value::Null);
}

fn error(stream: &mut TcpStream, code: &str, retcode: i32, message: impl Into<String>) {
    respond_json(
        stream,
        code,
        &ApiResponse {
            status: "failed",
            retcode,
            message: Some(message.into()),
            data: Value::Null,
        },
    );
}

fn fail(stream: &mut TcpStream, message: impl Into<String>) {
    error(stream, "200 OK", 1501, message);
}

pub(crate) fn respond(stream: &mut TcpStream, code: &str, ctype: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        code,
        ctype,
        body.as_bytes().len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

pub(crate) fn handle_api(stream: &mut TcpStream, action: &str, body: &str, auth_ok: bool) {
    if !auth_ok {
        respond_json(
            stream,
            "401 Unauthorized",
            &AuthResponse {
                status: "failed",
                retcode: 1401,
                message: "unauthorized".to_string(),
            },
        );
        return;
    }
    if action == "get_impl_info" {
        ok(stream, impl_info());
        return;
    }
    let (cat, implemented) = match lookup(action) {
        Some(v) => v,
        None => {
            error(stream, "404 Not Found", 1404, "unknown action");
            return;
        }
    };
    if !implemented {
        error(
            stream,
            "200 OK",
            1405,
            format!("action {action} ({cat}) not implemented"),
        );
        return;
    }
    if action == "get_login_info" {
        match native_login() {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "native login unavailable"),
        }
        return;
    }
    if action == "get_group_info" {
        match act_get_group_info(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "group info unavailable"),
        }
        return;
    }
    if action == "send_private_message" {
        match act_send_private(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "send failed"),
        }
        return;
    }
    if action == "debug_mojo" {
        let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let cmd = parsed.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let hex_body = parsed.get("hex").and_then(|v| v.as_str()).unwrap_or("");
        let bytes = hex::decode(hex_body).unwrap_or_default();
        let pid: u32 = crate::util::qq_pid().parse().unwrap_or(0);
        match crate::util::raw_send(pid, cmd, &bytes) {
            Some(r) => ok(
                stream,
                json!({
                    "len": r.len(),
                    "hex": hex::encode(&r),
                    "text": String::from_utf8_lossy(&r).to_string(),
                }),
            ),
            None => error(stream, "200 OK", 1501, "no reply"),
        }
        return;
    }
    if action == "send_group_message" {
        match act_send_group(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "send failed"),
        }
        return;
    }
    if action == "get_group_list" {
        match act_get_group_list() {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "group list unavailable"),
        }
        return;
    }
    if action == "get_group_member_list" {
        match act_get_group_member_list(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "member list unavailable"),
        }
        return;
    }
    if action == "get_group_member_info" {
        match act_get_group_member_info(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "member not found"),
        }
        return;
    }
    if action == "set_group_name" {
        let ok = act_set_group_name(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set group name failed");
        }
        return;
    }
    if action == "set_group_whole_mute" {
        let ok = act_set_whole_mute(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set whole mute failed");
        }
        return;
    }
    if action == "set_group_member_mute" {
        let ok = act_set_member_mute(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set member mute failed");
        }
        return;
    }
    if action == "set_group_member_admin" {
        let ok = act_set_admin(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set admin failed");
        }
        return;
    }
    if action == "kick_group_member" {
        let ok = act_kick(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "kick failed");
        }
        return;
    }
    if action == "set_group_essence_message" {
        let ok = act_essence(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "essence failed");
        }
        return;
    }
    if action == "send_group_message_reaction" {
        let ok = act_reaction(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "reaction failed");
        }
        return;
    }
    if action == "send_group_nudge" || action == "send_friend_nudge" {
        let ok = act_poke(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "poke failed");
        }
        return;
    }
    if action == "get_group_files" {
        match act_get_group_files(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "group files unavailable"),
        }
        return;
    }
    if action == "create_group_folder" {
        let ok = act_create_folder(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "create folder failed");
        }
        return;
    }
    if action == "get_group_announcements" {
        match act_notice_list(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1500, "group notice unavailable"),
        }
        return;
    }
    if action == "send_group_announcement" {
        match act_notice_send(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1500, "send group notice failed"),
        }
        return;
    }
    if action == "delete_group_announcement" {
        match act_notice_delete(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1500, "delete group notice failed"),
        }
        return;
    }
    if action == "upload_group_file" {
        match act_upload_group_file(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "upload group file failed"),
        }
        return;
    }
    if action == "upload_private_file" {
        match act_upload_private_file(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "upload private file failed"),
        }
        return;
    }
    if action == "get_private_file_download_url" {
        match act_private_file_url(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "private file url unavailable"),
        }
        return;
    }
    if action == "recall_group_message" {
        let ok = act_recall_group(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "recall group message failed");
        }
        return;
    }
    if action == "recall_private_message" {
        let ok = act_recall_private(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "recall private message failed");
        }
        return;
    }
    if action == "set_avatar" {
        let ok = act_set_avatar(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set avatar failed");
        }
        return;
    }
    if action == "get_custom_face_url_list" {
        match act_custom_face_url_list(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "custom face list unavailable"),
        }
        return;
    }
    if action == "get_cookies" {
        match act_get_cookies(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "cookies unavailable"),
        }
        return;
    }
    if action == "get_csrf_token" {
        match act_get_csrf_token(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "csrf token unavailable"),
        }
        return;
    }
    if action == "set_group_avatar" {
        let ok = act_set_group_avatar(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set group avatar failed");
        }
        return;
    }
    if action == "set_group_member_card" {
        let ok = act_member_card(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set member card failed");
        }
        return;
    }
    if action == "set_group_member_special_title" {
        let ok = act_member_title(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set member title failed");
        }
        return;
    }

    if action == "get_user_profile" {
        match act_user_profile(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "user profile unavailable"),
        }
        return;
    }
    if action == "get_friend_list" {
        match act_friend_list(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "friend list unavailable"),
        }
        return;
    }
    if action == "get_friend_info" {
        match act_friend_info(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "friend info unavailable"),
        }
        return;
    }
    if action == "get_friend_requests" {
        match act_friend_requests(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "friend requests unavailable"),
        }
        return;
    }
    if action == "accept_friend_request" || action == "reject_friend_request" {
        let ok = act_friend_request_action(&body, action == "accept_friend_request");
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "friend request action failed");
        }
        return;
    }
    if action == "delete_friend" {
        let ok = act_delete_friend(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "delete friend failed");
        }
        return;
    }
    if action == "send_profile_like" {
        let ok = act_profile_like(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "profile like failed");
        }
        return;
    }
    if action == "set_nickname" {
        let ok = act_set_nickname(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set nickname failed");
        }
        return;
    }
    if action == "set_bio" {
        let ok = act_set_bio(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "set bio failed");
        }
        return;
    }
    if action == "get_resource_temp_url" {
        match act_get_resource_temp_url(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "resource url unavailable"),
        }
        return;
    }
    if action == "get_forwarded_messages" {
        match act_get_forwarded_messages(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "forwarded messages unavailable"),
        }
        return;
    }
    if action == "quit_group" {
        let was_owner = quit_group_owner(&body);
        let ok = act_quit_group(&body);
        if ok {
            if was_owner {
                if let Some((self_uin, true)) = crate::session::login_state() {
                    let gid = extract(&body, "group_id")
                        .and_then(|v| v.trim().trim_matches('"').parse::<u64>().ok())
                        .unwrap_or(0);
                    let event = json!({
                        "event_type": "group_disband",
                        "time": std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0),
                        "self_id": self_uin,
                        "data": {
                            "group_id": gid,
                            "operator_id": self_uin,
                        }
                    });
                    crate::events::publish_packet(&event.to_string(), false);
                }
            }
            ok_null(stream);
        } else {
            fail(stream, "quit group failed");
        }
        return;
    }
    if action == "get_group_notifications" {
        match act_group_notifications(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "group notifications unavailable"),
        }
        return;
    }
    if action == "get_group_essence_messages" {
        match act_essence_list(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "group essence unavailable"),
        }
        return;
    }
    if action == "accept_group_request" || action == "reject_group_request" {
        let ok = act_group_request(&body, action == "accept_group_request", false);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "group request action failed");
        }
        return;
    }
    if action == "accept_group_invitation" || action == "reject_group_invitation" {
        let ok = act_group_request(&body, action == "accept_group_invitation", true);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "group invitation action failed");
        }
        return;
    }
    if action == "get_history_messages" {
        match act_history(&body, false) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "history unavailable"),
        }
        return;
    }
    if action == "get_message" {
        match act_history(&body, true) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "message unavailable"),
        }
        return;
    }
    if action == "mark_message_as_read" {
        let ok = act_mark_read(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "mark read failed");
        }
        return;
    }
    if action == "get_group_file_download_url" {
        match act_group_file_url(&body) {
            Some(data) => ok(stream, data),
            None => error(stream, "200 OK", 1501, "group file url unavailable"),
        }
        return;
    }
    if action == "delete_group_file" {
        let ok = act_group_file_delete(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "delete group file failed");
        }
        return;
    }
    if action == "rename_group_file" {
        let ok = act_group_file_rename(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "rename group file failed");
        }
        return;
    }
    if action == "move_group_file" {
        let ok = act_group_file_move(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "move group file failed");
        }
        return;
    }
    if action == "rename_group_folder" {
        let ok = act_folder_rename(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "rename group folder failed");
        }
        return;
    }
    if action == "delete_group_folder" {
        let ok = act_folder_delete(&body);
        if ok {
            ok_null(stream);
        } else {
            fail(stream, "delete group folder failed");
        }
        return;
    }
    if action == "get_peer_pins" {
        let pins = match PINS.lock() {
            Ok(v) => v.clone(),
            Err(_) => Vec::new(),
        };
        let items: Vec<Value> = pins.iter().map(|p| json!({ "peer_id": p })).collect();
        ok(stream, json!({ "pins": items }));
        return;
    }
    if action == "set_peer_pin" {
        let peer = jstr(body, "peer")
            .or_else(|| jstr(body, "peer_id"))
            .unwrap_or_default();
        let pinned = extract(body, "is_pinned").unwrap_or_else(|| "true".to_string());
        let on = pinned.trim() != "false" && pinned.trim() != "0";
        if !peer.is_empty() {
            if let Ok(mut v) = PINS.lock() {
                v.retain(|p| p != &peer);
                if on {
                    v.push(peer.clone());
                }
                drop(v);
                pins_save();
            }
            // Local change, so the event is produced here rather than read
            // off a push packet.
            if let Some((self_uin, true)) = crate::session::login_state() {
                let scene = extract(body, "message_scene")
                    .map(|v| v.trim().trim_matches('"').to_string())
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| {
                        if peer.starts_with('g') {
                            "group".to_string()
                        } else {
                            "friend".to_string()
                        }
                    });
                let peer_id = peer.trim_start_matches('g').parse::<u64>().unwrap_or(0);
                let event = json!({
                    "event_type": "peer_pin_change",
                    "time": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0),
                    "self_id": self_uin,
                    "data": {
                        "message_scene": scene,
                        "peer_id": peer_id,
                        "is_pinned": on,
                    }
                });
                crate::events::publish_packet(&event.to_string(), false);
            }
        }
        ok_null(stream);
        return;
    }
    fail(stream, format!("native action {action} not implemented"));
}
pub(crate) fn read_request(
    stream: &mut TcpStream,
) -> Option<(String, String, Vec<(String, String)>, String)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let parts: Vec<&str> = line.trim().split_whitespace().collect();
    if parts.len() < 3 {
        return None;
    }
    let method = parts[0].to_string();
    let path = parts[1].to_string();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 {
            break;
        }
        let t = h.trim();
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
            headers.push((k.trim().to_lowercase(), v.trim().to_string()));
        }
    }
    let len = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut body).ok()?;
    }
    Some((
        method,
        path,
        headers,
        String::from_utf8_lossy(&body).to_string(),
    ))
}

pub(crate) fn handle_sse(mut stream: TcpStream, inst: usize) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let _ = stream.flush();

    let (sub_id, rx) = crate::events::register(crate::events::Kind::Sse, inst);
    while let Ok(line) = rx.recv() {
        if stream
            .write_all(format!("data: {}\n\n", line).as_bytes())
            .is_err()
        {
            break;
        }
        let _ = stream.flush();
    }
    crate::events::unregister(sub_id);
}

fn bearer_token(headers: &[(String, String)]) -> Option<&str> {
    headers
        .iter()
        .find(|(k, _)| k == "authorization")
        .and_then(|(_, v)| v.strip_prefix("Bearer "))
        .map(|s| s.trim())
}

/// Resolve a request to one downstream instance.
///
/// The token is the only routing key, so nothing is added to the request or
/// the payload: a downstream keeps talking plain Milky. When no token is
/// configured anywhere, authentication is off and every request belongs to
/// the first instance, exactly as in the single-bot build.
fn resolve_instance(headers: &[(String, String)]) -> Option<usize> {
    let rt = crate::config::runtime();
    if rt.instances.iter().all(|i| i.token.is_empty()) {
        return Some(0);
    }
    let token = bearer_token(headers)?;
    rt.instances.iter().position(|i| i.token == token)
}

fn uses(idx: usize, transport: &str) -> bool {
    crate::config::instance(idx)
        .map(|i| i.uses(transport))
        .unwrap_or(false)
}

pub(crate) fn handle(mut stream: TcpStream) {
    let (method, path, headers, body) = match read_request(&mut stream) {
        Some(v) => v,
        None => return,
    };
    let inst = resolve_instance(&headers);

    if method == "GET" && path == "/health" {
        respond_json(&mut stream, "200 OK", &json!({ "status": "ok" }));
        return;
    }
    if method == "GET" && (path == "/event" || path == "/events") {
        match inst {
            Some(idx) if uses(idx, "sse") => handle_sse(stream, idx),
            Some(_) => respond_json(
                &mut stream,
                "404 Not Found",
                &json!({ "status": "failed", "retcode": 1404, "message": "sse transport disabled" }),
            ),
            None => respond_json(
                &mut stream,
                "401 Unauthorized",
                &json!({ "status": "failed", "retcode": 1401 }),
            ),
        }
        return;
    }
    let ws_path = crate::config::ws_path();
    if method == "GET" && path == ws_path {
        let idx = match inst {
            Some(idx) if uses(idx, "ws") => idx,
            Some(_) => {
                respond_json(
                    &mut stream,
                    "404 Not Found",
                    &json!({ "status": "failed", "retcode": 1404, "message": "ws transport disabled" }),
                );
                return;
            }
            None => {
                respond_json(
                    &mut stream,
                    "401 Unauthorized",
                    &json!({ "status": "failed", "retcode": 1401 }),
                );
                return;
            }
        };
        let upgrade = headers
            .iter()
            .any(|(k, v)| k == "upgrade" && v.eq_ignore_ascii_case("websocket"));
        if !upgrade {
            respond_json(
                &mut stream,
                "400 Bad Request",
                &json!({ "status": "failed", "retcode": 1400, "message": "websocket upgrade required" }),
            );
            return;
        }
        if let Err(e) = crate::ws::serve(stream, &headers, idx) {
            eprintln!("[bridge] ws session ended: {e}");
        }
        return;
    }
    if method == "POST" && path.starts_with("/api/") {
        let action = path[5..].to_string();
        handle_api(&mut stream, &action, &body, inst.is_some());
        return;
    }
    respond_json(
        &mut stream,
        "404 Not Found",
        &json!({ "status": "failed", "retcode": 1404 }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_envelopes_serialize_without_manual_json() {
        let ok = serde_json::to_value(ApiResponse {
            status: "ok",
            retcode: 0,
            message: None,
            data: json!({ "value": 1 }),
        })
        .unwrap();
        assert_eq!(
            ok,
            json!({ "status": "ok", "retcode": 0, "message": null, "data": { "value": 1 } })
        );

        let failed = serde_json::to_value(ApiResponse {
            status: "failed",
            retcode: 1501,
            message: Some("boom".to_string()),
            data: Value::Null,
        })
        .unwrap();
        assert_eq!(
            failed,
            json!({ "status": "failed", "retcode": 1501, "message": "boom", "data": null })
        );

        let auth = serde_json::to_value(AuthResponse {
            status: "failed",
            retcode: 1401,
            message: "unauthorized".to_string(),
        })
        .unwrap();
        assert_eq!(
            auth,
            json!({ "status": "failed", "retcode": 1401, "message": "unauthorized" })
        );
    }
}
