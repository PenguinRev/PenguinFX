//! Built-in `#pfx` status command.
//!
//! The command is answered from the receive loop, so it works on any event
//! transport. Setting `NO_PFX_FLAG` disables the reply.

use std::sync::OnceLock;
use std::time::Instant;

use serde_json::json;

use crate::mojo::Frame;

const MSG_PUSH_CMD: &str = "trpc.msg.olpush.OlPushService.MsgPush";
const COMMAND: &str = "#pfx";

static START: OnceLock<Instant> = OnceLock::new();

/// Record the moment the bridge came up, used for the uptime line.
pub fn mark_start() {
    let _ = START.set(Instant::now());
}

fn platform() -> String {
    let os = if cfg!(target_os = "linux") {
        "Linux"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "Unknown"
    };
    format!("{}-{}", os, std::env::consts::ARCH)
}

pub fn status_text() -> String {
    let secs = START.get().map(|t| t.elapsed().as_secs()).unwrap_or(0);
    format!(
        "PenguinFX 状态\n版本: {}\n平台: {}\n运行时长: {}小时 {}分钟",
        env!("CARGO_PKG_VERSION"),
        platform(),
        secs / 3600,
        (secs % 3600) / 60
    )
}

fn build_reply(msg: &penguinfx_proto::IncomingMessage) -> String {
    let text = status_text();
    if msg.group_id > 0 {
        json!({
            "group_id": msg.group_id,
            "text": text,
        })
        .to_string()
    } else {
        json!({
            "user_id": msg.sender_uin,
            "text": text,
        })
        .to_string()
    }
}

/// Decide whether a packet deserves an answer, without touching the network.
fn reply_body(frame: &Frame) -> Option<String> {
    if std::env::var_os("NO_PFX_FLAG").is_some() {
        return None;
    }
    if frame.cmd != MSG_PUSH_CMD {
        return None;
    }
    let msg = penguinfx_proto::decode_incoming(&frame.body)?;
    if msg.text.trim() != COMMAND {
        return None;
    }
    Some(build_reply(&msg))
}

/// Read a boolean environment switch. Absent means `default`.
fn env_flag(name: &str, default: bool) -> bool {
    match std::env::var(name) {
        Ok(v) => !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        Err(_) => default,
    }
}

/// Whether this packet was sent by the bot account itself and should be
/// dropped before it reaches the command layer or any event transport.
///
/// Controlled by `IGNORE_SELF_MESSAGE`, on by default.
pub fn should_ignore(frame: &Frame) -> bool {
    if !env_flag("IGNORE_SELF_MESSAGE", true) {
        return false;
    }
    if frame.cmd != MSG_PUSH_CMD {
        return false;
    }
    let Some((uin, _)) = crate::session::login_state() else {
        return false;
    };
    if uin == 0 {
        return false;
    }
    match penguinfx_proto::decode_sender_uin(&frame.body) {
        Some(sender) => sender as u64 == uin,
        None => false,
    }
}

/// Inspect one incoming OlPush packet and answer `#pfx` when it shows up.
pub fn handle(frame: &Frame) {
    let Some(body) = reply_body(frame) else {
        return;
    };
    let group_id = penguinfx_proto::decode_incoming(&frame.body)
        .map(|m| m.group_id)
        .unwrap_or(0);

    // Never block the receive loop on a send round-trip.
    std::thread::spawn(move || {
        if group_id > 0 {
            let _ = crate::act_send_group(&body);
        } else {
            let _ = crate::act_send_private(&body);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "0ab1020a4308b488b5910e1218755f59326e714e6642563435665a664133674e575470455118e90728b488b5910e3218755f59326e714e6642563435665a664133674e5754704551123708a601180b2094d9cbec0728e5ed0330e5edc3d9063801480b58a7026094d9cbec8780808001e001e5ed038002edaffea7b3dfcfe4d7011ab0010aad010a21080010e5edc3d9061894d9cbec072000280a300038860140024a06e5ae8be4bd93122c0a2a0a285b7b2274797065223a2274657874222c2264617461223a7b2274657874223a2223706678227d7d5d12084a0608a8b97f60001250aa024d08008801be8c0a9a01437800c80100f00100f80100900200ca04023065d2050508a7021000b2060a0a080800100018002000ea060c0801220824de96979780d84ba007edaffea7b3dfcfe4d701";

    fn sample_frame() -> Frame {
        let raw: Vec<u8> = (0..SAMPLE.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&SAMPLE[i..i + 2], 16).unwrap())
            .collect();
        Frame {
            op: crate::mojo::OP_RECV_PACKET,
            rid: 0,
            flags: 0,
            cmd: MSG_PUSH_CMD.to_string(),
            msg: String::new(),
            value0: 0,
            status: 0,
            body: raw,
        }
    }

    #[test]
    fn status_text_has_version_platform_and_uptime() {
        let text = status_text();
        assert!(text.starts_with("PenguinFX 状态\n版本: "));
        assert!(text.contains("\n平台: "));
        assert!(text.contains("\n运行时长: "));
        assert!(text.contains("小时 "));
        assert!(text.ends_with("分钟"));
    }

    #[test]
    fn reply_routes_group_and_private() {
        let group = penguinfx_proto::IncomingMessage {
            group_id: 67890,
            sender_uin: 12345,
            text: "#pfx".to_string(),
        };
        let body: serde_json::Value = serde_json::from_str(&build_reply(&group)).unwrap();
        assert_eq!(body["group_id"], 67890);
        assert!(body["text"].as_str().unwrap().starts_with("PenguinFX 状态"));

        let private = penguinfx_proto::IncomingMessage {
            group_id: 0,
            sender_uin: 12345,
            text: "#pfx".to_string(),
        };
        let body: serde_json::Value = serde_json::from_str(&build_reply(&private)).unwrap();
        assert_eq!(body["user_id"], 12345);
        assert!(body["text"].as_str().unwrap().contains("运行时长"));
    }

    #[test]
    fn answers_real_olpush_sample() {
        let frame = sample_frame();
        let body = reply_body(&frame).expect("sample should trigger a reply");
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["user_id"], serde_json::json!(3794617396u64));
        assert!(value["text"]
            .as_str()
            .unwrap()
            .starts_with("PenguinFX 状态"));
    }

    #[test]
    fn ignores_other_commands() {
        let mut frame = sample_frame();
        frame.cmd = "trpc.other.Service.Cmd".to_string();
        assert!(reply_body(&frame).is_none());
    }
}
