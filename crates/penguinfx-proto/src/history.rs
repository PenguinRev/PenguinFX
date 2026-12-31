//! Message history and read-report payloads plus push decoding.

use crate::*;

pub struct HistoryMessage {
    pub sequence: u32,
    pub msg_id: u32,
    pub timestamp: u32,
    pub sender_uin: u32,
    pub sender_name: String,
    pub text: String,
    pub rich: Vec<u8>,
}

pub fn encode_group_history_request(group_uin: u32, start: u32, end: u32) -> Vec<u8> {
    let mut info = Vec::new();
    uint32(1, group_uin, &mut info);
    uint32(2, start, &mut info);
    uint32(3, end, &mut info);
    let mut out = Vec::new();
    bytes(1, &info, &mut out);
    tag(2, 0, &mut out);
    varint(1, &mut out);
    out
}

pub fn encode_c2c_history_request(friend_uid: &str, start: u32, end: u32) -> Vec<u8> {
    let mut out = Vec::new();
    string(2, friend_uid, &mut out);
    uint32(3, start, &mut out);
    uint32(4, end, &mut out);
    out
}

pub(crate) fn decode_text_elems(b: &[u8]) -> String {
    let mut out = String::new();
    for_each_field(b, |f, w, _v, d| {
        if f == 2 && w == 2 {
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    for_each_field(d2, |f3, w3, _v3, d3| {
                        if f3 == 1 && w3 == 2 {
                            out.push_str(&String::from_utf8_lossy(d3));
                        }
                    });
                }
            });
        }
    });
    out
}

pub(crate) fn decode_push_msg(b: &[u8]) -> HistoryMessage {
    let mut m = HistoryMessage {
        sequence: 0,
        msg_id: 0,
        timestamp: 0,
        sender_uin: 0,
        sender_name: String::new(),
        text: String::new(),
        rich: Vec::new(),
    };
    for_each_field(b, |f, w, _v, d| {
        if w != 2 {
            return;
        }
        if f == 1 {
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 0) => m.sender_uin = v2 as u32,
                (8, 2) => {
                    for_each_field(d2, |f3, w3, _v3, d3| {
                        if w3 == 2 {
                            if f3 == 2 {
                                m.sender_name = String::from_utf8_lossy(d3).to_string();
                            } else if f3 == 4 && m.sender_name.is_empty() {
                                m.sender_name = String::from_utf8_lossy(d3).to_string();
                            }
                        }
                    });
                }
                _ => {}
            });
        } else if f == 2 {
            for_each_field(d, |f2, w2, v2, _d2| {
                if w2 == 0 {
                    if f2 == 4 {
                        m.msg_id = v2 as u32;
                    } else if f2 == 5 {
                        m.sequence = v2 as u32;
                    } else if f2 == 6 {
                        m.timestamp = v2 as u32;
                    } else if f2 == 11 && m.sequence == 0 {
                        m.sequence = v2 as u32;
                    }
                }
            });
        } else if f == 3 {
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    m.text = decode_text_elems(d2);
                    m.rich = d2.to_vec();
                }
            });
        }
    });
    if m.text.is_empty() {
        m.text = "[非文本]".to_string();
    }
    m
}

pub fn decode_group_history(b: &[u8]) -> Vec<HistoryMessage> {
    let mut body: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 3 && w == 2 {
            body = Some(d);
        }
    });
    let mut out = Vec::new();
    if let Some(body) = body {
        for_each_field(body, |f, w, _v, d| {
            if f == 6 && w == 2 {
                out.push(decode_push_msg(d));
            }
        });
    }
    out
}

pub fn decode_c2c_history(b: &[u8]) -> Vec<HistoryMessage> {
    let mut out = Vec::new();
    for_each_field(b, |f, w, _v, d| {
        if f == 7 && w == 2 {
            out.push(decode_push_msg(d));
        }
    });
    out
}

pub fn encode_c2c_roam_request(friend_uid: &str, time: u32, random: u32, count: u32) -> Vec<u8> {
    let mut out = Vec::new();
    string(1, friend_uid, &mut out);
    uint32(2, time, &mut out);
    uint32(3, random, &mut out);
    uint32(4, count, &mut out);
    tag(5, 0, &mut out);
    varint(1, &mut out);
    out
}

pub fn encode_read_report_group(group_uin: u32, sequence: u32) -> Vec<u8> {
    let mut item = Vec::new();
    uint64(1, group_uin as u64, &mut item);
    uint64(2, sequence as u64, &mut item);
    let mut out = Vec::new();
    bytes(1, &item, &mut out);
    out
}

pub fn encode_read_report_c2c(uid: &str, sequence: u32, time: u32) -> Vec<u8> {
    let mut item = Vec::new();
    string(2, uid, &mut item);
    uint64(3, time as u64, &mut item);
    uint64(4, sequence as u64, &mut item);
    let mut out = Vec::new();
    bytes(2, &item, &mut out);
    out
}

pub fn decode_read_report_result(b: &[u8]) -> u32 {
    let mut code = 0u32;
    for_each_field(b, |f, w, v, _d| {
        if f == 1 && w == 0 {
            code = v as u32;
        }
    });
    code
}

// ---------------------------------------------------------------------------
// Milky 1.3 support: friends, profiles, group requests, long messages
// ---------------------------------------------------------------------------

/// Message bodies carry a JSON segment array; keep only the text segments.
fn text_from_payload(raw: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(items) = value.as_array() {
            let mut out = String::new();
            for item in items {
                if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                    if let Some(text) = item
                        .get("data")
                        .and_then(|d| d.get("text"))
                        .and_then(|v| v.as_str())
                    {
                        out.push_str(text);
                    }
                }
            }
            return out;
        }
    }
    raw.to_string()
}

/// A live incoming message reduced to what the built-in command layer needs.
pub struct IncomingMessage {
    pub group_id: u32,
    pub sender_uin: u32,
    pub text: String,
}

/// Read only the sender UIN from an OlPush `MsgPush` body.
///
/// Unlike [`decode_incoming`] this does not require a text segment, so it can
/// also classify pictures, stickers and other non-text pushes.
pub fn decode_sender_uin(b: &[u8]) -> Option<u32> {
    let mut message: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            message = Some(d);
        }
    });
    let message = message?;

    let mut sender = None;
    for_each_field(message, |f, w, _v, d| {
        if f != 1 || w != 2 {
            return;
        }
        for_each_field(d, |f2, w2, v2, _d2| {
            if f2 == 1 && w2 == 0 {
                sender = Some(v2 as u32);
            }
        });
    });
    sender
}

/// Decode an OlPush `MsgPush` body into (scene, sender, text).
/// `group_id == 0` means a private/C2C message.
pub fn decode_incoming(b: &[u8]) -> Option<IncomingMessage> {
    let mut message: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            message = Some(d);
        }
    });
    let message = message?;

    let mut out = IncomingMessage {
        group_id: 0,
        sender_uin: 0,
        text: String::new(),
    };

    for_each_field(message, |f, w, _v, d| {
        if w != 2 {
            return;
        }
        match f {
            1 => {
                for_each_field(d, |f2, w2, v2, d2| {
                    if f2 == 1 && w2 == 0 {
                        out.sender_uin = v2 as u32;
                    } else if f2 == 8 && w2 == 2 {
                        for_each_field(d2, |f3, w3, v3, _| {
                            if f3 == 1 && w3 == 0 {
                                out.group_id = v3 as u32;
                            }
                        });
                    }
                });
            }
            3 => {
                for_each_field(d, |f2, w2, _v2, d2| {
                    if f2 == 1 && w2 == 2 {
                        out.text = text_from_payload(&decode_text_elems(d2));
                    }
                });
            }
            _ => {}
        }
    });

    if out.text.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
mod incoming_tests {
    use super::*;

    fn build_push(group_id: u32, sender: u32, text: &str) -> Vec<u8> {
        let json = format!("[{{\"type\":\"text\",\"data\":{{\"text\":\"{text}\"}}}}]");
        let mut elem = Vec::new();
        bytes(1, json.as_bytes(), &mut elem);
        let mut rich = Vec::new();
        bytes(1, &elem, &mut rich);
        let mut content = Vec::new();
        bytes(2, &rich, &mut content);
        let mut body = Vec::new();
        bytes(1, &content, &mut body);

        let mut grp = Vec::new();
        uint32(1, group_id, &mut grp);
        let mut response = Vec::new();
        uint32(1, sender, &mut response);
        bytes(8, &grp, &mut response);

        let mut message = Vec::new();
        bytes(1, &response, &mut message);
        bytes(3, &body, &mut message);

        let mut top = Vec::new();
        bytes(1, &message, &mut top);
        top
    }

    #[test]
    fn decodes_group_and_private_pushes() {
        let group = decode_incoming(&build_push(67890, 12345, "#pfx")).unwrap();
        assert_eq!(group.group_id, 67890);
        assert_eq!(group.sender_uin, 12345);
        assert_eq!(group.text, "#pfx");

        let private = decode_incoming(&build_push(0, 12345, "#pfx")).unwrap();
        assert_eq!(private.group_id, 0);
        assert_eq!(private.sender_uin, 12345);
        assert_eq!(private.text, "#pfx");
    }

    #[test]
    fn sender_decoder_works_without_text() {
        let raw = build_push(67890, 12345, "#pfx");
        assert_eq!(decode_sender_uin(&raw), Some(12345));

        let private = build_push(0, 3794617396, "hi");
        assert_eq!(decode_sender_uin(&private), Some(3794617396));
    }

    #[test]
    fn decodes_real_olpush_sample() {
        let hex = "0ab1020a4308b488b5910e1218755f59326e714e6642563435665a664133674e575470455118e90728b488b5910e3218755f59326e714e6642563435665a664133674e5754704551123708a601180b2094d9cbec0728e5ed0330e5edc3d9063801480b58a7026094d9cbec8780808001e001e5ed038002edaffea7b3dfcfe4d7011ab0010aad010a21080010e5edc3d9061894d9cbec072000280a300038860140024a06e5ae8be4bd93122c0a2a0a285b7b2274797065223a2274657874222c2264617461223a7b2274657874223a2223706678227d7d5d12084a0608a8b97f60001250aa024d08008801be8c0a9a01437800c80100f00100f80100900200ca04023065d2050508a7021000b2060a0a080800100018002000ea060c0801220824de96979780d84ba007edaffea7b3dfcfe4d701";
        let raw: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let msg = decode_incoming(&raw).unwrap();
        assert_eq!(msg.sender_uin, 3794617396);
        assert_eq!(msg.group_id, 0);
        assert_eq!(msg.text, "#pfx");
    }
}

/// A live OlPush message reduced to what a Milky event needs.
pub struct PushMessage {
    pub group_id: u32,
    pub sender_uin: u32,
    pub msg_id: u32,
    pub sequence: u32,
    pub timestamp: u32,
    /// Raw JSON segment array carried by the rich-text element.
    pub segments: String,
}

/// Decode one OlPush `MsgPush` body into [`PushMessage`].
///
/// Field layout mirrors [`decode_incoming`]; the difference is that this keeps
/// the segment array and the content head instead of collapsing to plain text.
pub fn decode_push(b: &[u8]) -> Option<PushMessage> {
    let mut message: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            message = Some(d);
        }
    });
    let message = message?;

    let mut out = PushMessage {
        group_id: 0,
        sender_uin: 0,
        msg_id: 0,
        sequence: 0,
        timestamp: 0,
        segments: String::new(),
    };

    for_each_field(message, |f, w, _v, d| {
        if w != 2 {
            return;
        }
        match f {
            1 => for_each_field(d, |f2, w2, v2, d2| {
                if f2 == 1 && w2 == 0 {
                    out.sender_uin = v2 as u32;
                } else if f2 == 8 && w2 == 2 {
                    for_each_field(d2, |f3, w3, v3, _d3| {
                        if f3 == 1 && w3 == 0 {
                            out.group_id = v3 as u32;
                        }
                    });
                }
            }),
            2 => for_each_field(d, |f2, w2, v2, _d2| {
                if w2 != 0 {
                    return;
                }
                match f2 {
                    4 => out.msg_id = v2 as u32,
                    5 => out.sequence = v2 as u32,
                    6 => out.timestamp = v2 as u32,
                    11 if out.sequence == 0 => out.sequence = v2 as u32,
                    _ => {}
                }
            }),
            3 => for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    out.segments = decode_text_elems(d2);
                }
            }),
            _ => {}
        }
    });

    if out.sender_uin == 0 {
        return None;
    }
    Some(out)
}
