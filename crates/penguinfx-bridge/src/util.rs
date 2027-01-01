//! Small shared helpers: JSON, hashing, Mojo/OIDB plumbing, payload socket.

use std::env;

use crate::*;

pub(crate) fn qq_pid() -> String {
    env::var("QQ_PID").unwrap_or_default()
}

pub(crate) fn msg_text(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    if let Some(t) = value.get("text").and_then(|v| v.as_str()) {
        return Some(t.to_string());
    }
    match value.get("message")? {
        serde_json::Value::String(s) => Some(s.clone()),
        // Milky callers pass segments: [{"type":"text","data":{"text":"..."}}].
        // Concatenate the text segments instead of shipping the raw JSON.
        serde_json::Value::Array(items) => {
            let mut out = String::new();
            for item in items {
                let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "text" {
                    if let Some(t) = item
                        .get("data")
                        .and_then(|d| d.get("text"))
                        .and_then(|v| v.as_str())
                    {
                        out.push_str(t);
                    }
                }
            }
            if out.is_empty() {
                None
            } else {
                Some(out)
            }
        }
        _ => None,
    }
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
    let (st, msg, resp) = m.send(cmd, req).ok()?;
    if st != 0 {
        eprintln!("oidb: {} st={} msg={}", cmd, st, msg);
        return None;
    }
    let env = penguinfx_proto::decode_envelope(&resp);
    if env.is_none() {
        eprintln!("oidb: {} envelope decode failed ({}B)", cmd, resp.len());
    }
    env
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
    hex::encode_upper(b)
}

/// MD5 of a byte slice.
pub(crate) fn md5_bytes(data: &[u8]) -> Vec<u8> {
    let digest: [u8; 16] = md5::compute(data).into();
    digest.to_vec()
}

/// Hash a file without loading it whole: uploads can be large, and the
/// previous implementation streamed through `md5sum`.
pub(crate) fn md5_file(path: &str) -> Option<Vec<u8>> {
    let mut context = md5::Context::new();
    stream_file(path, |chunk| context.consume(chunk))?;
    let digest: [u8; 16] = context.finalize().into();
    Some(digest.to_vec())
}

pub(crate) fn sha1_file(path: &str) -> Option<Vec<u8>> {
    let mut context = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    stream_file(path, |chunk| context.update(chunk))?;
    Some(context.finish().as_ref().to_vec())
}

/// Feed a file to `sink` in fixed-size chunks.
fn stream_file(path: &str, mut sink: impl FnMut(&[u8])) -> Option<()> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        sink(&buffer[..read]);
    }
    Some(())
}

pub(crate) fn ask_payload(_req: &str) -> String {
    crate::session::status_json()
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
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(data)
        .read_to_end(&mut out)
        .ok()?;
    if out.is_empty() {
        return None;
    }
    Some(out)
}

pub(crate) fn decode_base64(s: &str) -> Option<Vec<u8>> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;

    // Callers hand us data URIs and user-supplied payloads: whitespace is
    // ignored and the first `=` ends the payload, which is what the previous
    // hand-rolled decoder did. Everything else is left to the crate.
    let mut cleaned: String = s.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if let Some(pos) = cleaned.find('=') {
        cleaned.truncate(pos);
    }
    if cleaned.is_empty() {
        return Some(Vec::new());
    }
    while cleaned.len() % 4 != 0 {
        cleaned.push('=');
    }
    STANDARD.decode(cleaned.as_bytes()).ok()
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

    /// SHA-1 of a byte slice, used only to state expectations here. Production
    /// code always hashes files through `sha1_file`.
    fn sha1_bytes(data: &[u8]) -> Vec<u8> {
        ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, data)
            .as_ref()
            .to_vec()
    }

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

    #[test]
    fn hashes_match_known_vectors() {
        assert_eq!(
            hex::encode(md5_bytes(b"abc")),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            hex::encode(sha1_bytes(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn base64_decoder_keeps_the_old_tolerance() {
        assert_eq!(decode_base64("aGVsbG8=").as_deref(), Some(&b"hello"[..]));
        assert_eq!(decode_base64("aGVs bG8").as_deref(), Some(&b"hello"[..]));
        assert_eq!(
            decode_base64("aGVsbG8=trailing").as_deref(),
            Some(&b"hello"[..])
        );
        assert!(decode_base64("a!!!").is_none());
    }

    #[test]
    fn gunzip_round_trips_and_rejects_garbage() {
        use flate2::write::GzEncoder;
        use flate2::Compression;

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"penguin").unwrap();
        let compressed = encoder.finish().unwrap();

        assert_eq!(gunzip_bytes(&compressed).as_deref(), Some(&b"penguin"[..]));
        assert!(gunzip_bytes(b"not gzip at all").is_none());
    }

    #[test]
    fn file_hashes_stream_like_the_byte_hashes() {
        let path = std::env::temp_dir().join("pfx-hash-stream-test.bin");
        let data: Vec<u8> = (0..300 * 1024).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let name = path.to_string_lossy().to_string();

        assert_eq!(md5_file(&name).unwrap(), md5_bytes(&data));
        assert_eq!(sha1_file(&name).unwrap(), sha1_bytes(&data));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_hashes_to_none() {
        assert!(md5_file("/nonexistent/pfx-test-file").is_none());
        assert!(sha1_file("/nonexistent/pfx-test-file").is_none());
    }
}

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let mut t: String = s.replace('-', "+").replace('_', "/");
    while t.len() % 4 != 0 {
        t.push('=');
    }
    base64::engine::general_purpose::STANDARD.decode(t).ok()
}

/// Resolve a resource id to a temporary download URL through the NTV2 rich
/// media download service; the service is chosen from the id's app id.
pub(crate) fn rich_media_url(
    pid: u32,
    group: Option<u32>,
    peer_uid: &str,
    resource: &str,
) -> Option<String> {
    let bytes = b64url_decode(resource)?;
    let (store, app, ttl, upload_time) = penguinfx_proto::decode_file_id(&bytes);
    let store = if store == 0 { 1 } else { store };
    let (service, request) = penguinfx_proto::encode_rich_media_download(
        app,
        store,
        ttl,
        upload_time,
        resource,
        group,
        peer_uid,
    )?;
    let env = oidb_env(pid, &service, &request)?;
    if env.error_code != 0 {
        return None;
    }
    penguinfx_proto::decode_rich_media_download(&env.body)
}

/// Fill `temp_url` on image/record/video segments that arrived without one.
pub(crate) fn fill_temp_urls_vec(
    segments: &mut [serde_json::Value],
    pid: u32,
    group: Option<u32>,
    peer_uid: &str,
) {
    for seg in segments.iter_mut() {
        let kind = seg
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !matches!(kind.as_str(), "image" | "record" | "video") {
            continue;
        }
        let filled = seg
            .pointer("/data/temp_url")
            .and_then(|v| v.as_str())
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        if filled {
            continue;
        }
        let resource = seg
            .pointer("/data/resource_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if resource.is_empty() {
            continue;
        }
        if let Some(url) = rich_media_url(pid, group, peer_uid, &resource) {
            if let Some(data) = seg.get_mut("data").and_then(|d| d.as_object_mut()) {
                data.insert("temp_url".to_string(), serde_json::Value::String(url));
            }
        }
    }
}

pub(crate) fn fill_temp_urls(
    segments: &mut serde_json::Value,
    pid: u32,
    group: Option<u32>,
    peer_uid: &str,
) {
    if let Some(items) = segments.as_array_mut() {
        fill_temp_urls_vec(items, pid, group, peer_uid);
    }
}
