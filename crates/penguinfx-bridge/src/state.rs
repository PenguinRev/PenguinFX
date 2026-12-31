//! Process-wide mutable state: peer pins and last-sent records.
//!
//! Event subscribers are not here: they are per downstream instance and live
//! in `events`.

use crate::*;

pub(crate) static PINS: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub(crate) fn pins_path() -> String {
    let configured = crate::config::pins_file();
    if !configured.trim().is_empty() {
        return configured;
    }
    std::env::temp_dir()
        .join("penguinfx-pins.txt")
        .to_string_lossy()
        .to_string()
}
pub(crate) fn pins_load() {
    if let Ok(text) = std::fs::read_to_string(pins_path()) {
        if let Ok(mut v) = PINS.lock() {
            v.clear();
            for line in text.lines() {
                let t = line.trim();
                if !t.is_empty() {
                    v.push(t.to_string());
                }
            }
        }
    }
}
pub(crate) fn pins_save() {
    if let Ok(v) = PINS.lock() {
        let mut out = String::new();
        for p in v.iter() {
            out.push_str(p);
            out.push('\n');
        }
        let _ = std::fs::write(pins_path(), out);
    }
}

#[derive(Clone)]
pub(crate) struct SentRecord {
    pub(crate) scene: String,
    pub(crate) peer: u32,
    pub(crate) seq: u32,
    pub(crate) random: u32,
    pub(crate) client_seq: u32,
    pub(crate) time: u32,
    pub(crate) inner_seq: u32,
}

pub(crate) static SENT: Mutex<Vec<SentRecord>> = Mutex::new(Vec::new());

pub(crate) fn now_secs() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

pub(crate) fn remember_sent(
    scene: &str,
    peer: u32,
    seq: u32,
    random: u32,
    client_seq: u32,
    time: u32,
) {
    remember_sent_inner(scene, peer, seq, random, client_seq, time, 0)
}

pub(crate) fn remember_sent_inner(
    scene: &str,
    peer: u32,
    seq: u32,
    random: u32,
    client_seq: u32,
    time: u32,
    inner_seq: u32,
) {
    if seq == 0 {
        return;
    }
    if let Ok(mut v) = SENT.lock() {
        v.push(SentRecord {
            scene: scene.to_string(),
            peer,
            seq,
            random,
            client_seq,
            time,
            inner_seq,
        });
        if v.len() > 512 {
            let drain = v.len() - 512;
            v.drain(0..drain);
        }
    }
}

static MSG_SEQ: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

/// Private messages carry a message id on the wire, but a recall notice only
/// repeats that id, not the conversation sequence. Remember the mapping while
/// the message itself is still in hand.
pub(crate) fn remember_msg_seq(peer: u32, msg_id: u32, seq: u32) {
    if peer == 0 || msg_id == 0 || seq == 0 {
        return;
    }
    if let Ok(mut v) = MSG_SEQ.lock() {
        v.push((peer, msg_id, seq));
        if v.len() > 2048 {
            let drain = v.len() - 2048;
            v.drain(0..drain);
        }
    }
}

pub(crate) fn lookup_msg_seq(peer: u32, msg_id: u32) -> Option<u32> {
    if msg_id == 0 {
        return None;
    }
    let v = MSG_SEQ.lock().ok()?;
    v.iter()
        .rev()
        .find(|(p, m, _)| *p == peer && *m == msg_id)
        .map(|(_, _, s)| *s)
}

pub(crate) fn lookup_sent(scene: &str, peer: u32, seq: u32) -> Option<SentRecord> {
    let v = SENT.lock().ok()?;
    v.iter()
        .rev()
        .find(|r| r.scene == scene && r.peer == peer && r.seq == seq)
        .cloned()
}

pub(crate) fn last_sent(scene: &str, peer: u32) -> Option<SentRecord> {
    let v = SENT.lock().ok()?;
    v.iter()
        .rev()
        .find(|r| r.scene == scene && r.peer == peer)
        .cloned()
}
