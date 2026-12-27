//! Small shared helpers: JSON, hashing, Mojo/OIDB plumbing, payload socket.

use crate::*;

pub(crate) fn qq_pid() -> String {
    env::var("QQ_PID").unwrap_or_default()
}

pub(crate) fn msg_text(body: &str) -> Option<String> {
    if let Some(t) = extract(body, "text") {
        return Some(t);
    }
    extract(body, "message")
}

pub(crate) fn oidb_ok(pid: u32, cmd: &str, req: &[u8]) -> bool {
    let mut m = match mojo::Mojo::connect(pid, "control") {
        Ok(v) => v,
        Err(_) => return false,
    };
    match m.send(cmd, req) {
        Ok((st, _msg, resp)) => {
            if st != 0 {
                return false;
            }
            match penguinfx_proto::decode_envelope(&resp) {
                Some(e) => e.error_code == 0,
                None => false,
            }
        }
        Err(_) => false,
    }
}

pub(crate) fn oidb_env(pid: u32, cmd: &str, req: &[u8]) -> Option<penguinfx_proto::OidbEnvelope> {
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let (st, _msg, resp) = m.send(cmd, req).ok()?;
    if st != 0 {
        return None;
    }
    penguinfx_proto::decode_envelope(&resp)
}

pub(crate) fn raw_send(pid: u32, cmd: &str, req: &[u8]) -> Option<Vec<u8>> {
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let (st, _msg, resp) = m.send(cmd, req).ok()?;
    if st != 0 {
        return None;
    }
    Some(resp)
}

pub(crate) fn hex_upper(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len() * 2);
    for x in b {
        out.push_str(&format!("{:02X}", x));
    }
    out
}

pub(crate) fn hash_file(cmd: &str, path: &str) -> Option<Vec<u8>> {
    let out = Command::new(cmd).arg(path).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let hex = text.split_whitespace().next()?;
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    let b = hex.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        let hi = (b[i] as char).to_digit(16)? as u8;
        let lo = (b[i + 1] as char).to_digit(16)? as u8;
        bytes.push((hi << 4) | lo);
        i += 2;
    }
    Some(bytes)
}

pub(crate) fn hash_bytes(cmd: &str, data: &[u8]) -> Option<Vec<u8>> {
    let mut child = Command::new(cmd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(data).ok()?;
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let hex = text.split_whitespace().next()?;
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    let b = hex.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        let hi = (b[i] as char).to_digit(16)? as u8;
        let lo = (b[i + 1] as char).to_digit(16)? as u8;
        bytes.push((hi << 4) | lo);
        i += 2;
    }
    Some(bytes)
}

pub(crate) fn payload_sock() -> String {
    env::var("PAYLOAD_SOCK").unwrap_or_else(|_| "/tmp/slhook-bridge.sock".to_string())
}

pub(crate) fn token() -> String {
    env::var("BRIDGE_TOKEN").unwrap_or_default()
}

pub(crate) fn ask_payload(req: &str) -> String {
    let mut s = match UnixStream::connect(payload_sock()) {
        Ok(v) => v,
        Err(e) => {
            return serde_json::json!({
                "ok": false,
                "retcode": 1500,
                "message": format!("payload unreachable: {e}"),
            })
            .to_string();
        }
    };
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    if s.write_all(req.as_bytes()).is_err() || s.write_all(b"\n").is_err() {
        return serde_json::json!({
            "ok": false,
            "retcode": 1500,
            "message": "payload write failed",
        })
        .to_string();
    }
    let mut r = BufReader::new(s);
    let mut line = String::new();
    if r.read_line(&mut line).is_err() {
        return serde_json::json!({
            "ok": false,
            "retcode": 1500,
            "message": "payload read failed",
        })
        .to_string();
    }
    line.trim().to_string()
}

pub(crate) fn extract(raw: &str, key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    match value.get(key)? {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Null => Some("null".to_string()),
        other => Some(other.to_string()),
    }
}

pub(crate) fn jstr(raw: &str, key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    match value.get(key)? {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    }
}

pub(crate) fn scene_peer(body: &str) -> Option<(String, u32)> {
    let scene = extract(body, "message_scene")
        .map(|v| v.trim().trim_matches('"').to_string())
        .or_else(|| {
            if extract(body, "group_id").is_some() {
                Some("group".to_string())
            } else if extract(body, "user_id").is_some() {
                Some("friend".to_string())
            } else {
                None
            }
        })?;
    let peer = extract(body, "peer_id")
        .or_else(|| extract(body, "group_id"))
        .or_else(|| extract(body, "user_id"))
        .and_then(|v| v.trim().trim_matches('"').parse::<u32>().ok())?;
    Some((scene, peer))
}

pub(crate) fn gunzip_bytes(data: &[u8]) -> Option<Vec<u8>> {
    let mut child = Command::new("gzip")
        .arg("-dc")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(data).ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(out.stdout)
}

pub(crate) fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

pub(crate) fn load_uri(uri: &str) -> Option<Vec<u8>> {
    if let Some(b64) = uri.strip_prefix("base64://") {
        return decode_base64(b64);
    }
    if let Some(rest) = uri.strip_prefix("file://") {
        return std::fs::read(rest).ok();
    }
    if uri.starts_with("http://") || uri.starts_with("https://") {
        let out = Command::new("wget").arg("-qO-").arg(uri).output().ok()?;
        if !out.status.success() || out.stdout.is_empty() {
            return None;
        }
        return Some(out.stdout);
    }
    std::fs::read(uri).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_reads_typed_values() {
        let raw = r#"{"name":"a \"b\"","count":3,"nested":{"k":"v"},"flag":true,"none":null,"arr":[1,2]}"#;
        assert_eq!(extract(raw, "name").as_deref(), Some("a \"b\""));
        assert_eq!(extract(raw, "count").as_deref(), Some("3"));
        assert_eq!(extract(raw, "nested").as_deref(), Some(r#"{"k":"v"}"#));
        assert_eq!(extract(raw, "flag").as_deref(), Some("true"));
        assert_eq!(extract(raw, "none").as_deref(), Some("null"));
        assert_eq!(extract(raw, "arr").as_deref(), Some("[1,2]"));
        assert_eq!(extract(raw, "missing"), None);
    }

    #[test]
    fn jstr_reads_strings_and_numbers() {
        assert_eq!(
            jstr(r#"{"peer_id":123}"#, "peer_id").as_deref(),
            Some("123")
        );
        assert_eq!(
            jstr(r#"{"peer_id":"abc"}"#, "peer_id").as_deref(),
            Some("abc")
        );
        assert_eq!(jstr(r#"{"peer_id":null}"#, "peer_id"), None);
    }
}
