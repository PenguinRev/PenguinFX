//! Process-wide mutable state: SSE subscribers, peer pins and last-sent records.

use crate::*;

pub(crate) static SUBS: Mutex<Vec<mpsc::Sender<String>>> = Mutex::new(Vec::new());
pub(crate) static PINS: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub(crate) fn pins_path() -> String {
    env::var("PINS_FILE").unwrap_or_else(|_| std::env::temp_dir().join("penguinfx-pins.txt").to_string_lossy().to_string())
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
        });
        if v.len() > 512 {
            let drain = v.len() - 512;
            v.drain(0..drain);
        }
    }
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
