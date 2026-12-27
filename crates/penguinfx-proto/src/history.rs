//! Message history and read-report payloads plus push decoding.

use crate::*;

pub struct HistoryMessage {
    pub sequence: u32,
    pub msg_id: u32,
    pub timestamp: u32,
    pub sender_uin: u32,
    pub sender_name: String,
    pub text: String,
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
