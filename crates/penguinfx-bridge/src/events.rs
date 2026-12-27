//! Event transports: SSE, WebSocket and Webhook.
//!
//! Actions always travel over HTTP. Only events have a choice of transport,
//! selected by `MILKY_TRANSPORT` (comma separated): `sse`, `ws`, `webhook`.

use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;
use std::thread;

use serde_json::Value;

static TRANSPORTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WS_CLIENTS: Mutex<Vec<(u64, Sender<String>)>> = Mutex::new(Vec::new());
static NEXT_WS_ID: Mutex<u64> = Mutex::new(1);
static WEBHOOK_TX: Mutex<Option<Sender<String>>> = Mutex::new(None);

fn enabled_in(list: &[String], name: &str) -> bool {
    list.iter().any(|t| t == name)
}

pub fn init() {
    let raw = std::env::var("MILKY_TRANSPORT").unwrap_or_else(|_| "sse".to_string());
    let list: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "none")
        .collect();

    if let Ok(mut t) = TRANSPORTS.lock() {
        *t = list.clone();
    }

    if enabled_in(&list, "webhook") {
        spawn_webhook();
    }

    eprintln!("[bridge] event transports: {}", if list.is_empty() { "none".to_string() } else { list.join(",") });
}

pub fn enabled(name: &str) -> bool {
    TRANSPORTS
        .lock()
        .map(|t| enabled_in(&t, name))
        .unwrap_or(false)
}

pub fn ws_enabled() -> bool {
    enabled("ws")
}

pub fn register_ws(tx: Sender<String>) -> u64 {
    let id = NEXT_WS_ID
        .lock()
        .map(|mut n| {
            let v = *n;
            *n += 1;
            v
        })
        .unwrap_or(0);
    if let Ok(mut list) = WS_CLIENTS.lock() {
        list.push((id, tx));
    }
    id
}

pub fn unregister_ws(id: u64) {
    if let Ok(mut list) = WS_CLIENTS.lock() {
        list.retain(|(cid, _)| *cid != id);
    }
}

pub fn publish(value: Value) {
    let text = value.to_string();

    if enabled("sse") {
        if let Ok(mut subs) = crate::state::SUBS.lock() {
            subs.retain(|tx| tx.send(text.clone()).is_ok());
        }
    }

    if enabled("ws") {
        if let Ok(mut list) = WS_CLIENTS.lock() {
            list.retain(|(_, tx)| tx.send(text.clone()).is_ok());
        }
    }

    if enabled("webhook") {
        if let Ok(guard) = WEBHOOK_TX.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(text);
            }
        }
    }
}

fn spawn_webhook() {
    let url = std::env::var("MILKY_WEBHOOK_URL").unwrap_or_default();
    if url.is_empty() {
        eprintln!("[bridge] webhook transport selected but MILKY_WEBHOOK_URL is empty");
        return;
    }
    let token = std::env::var("MILKY_WEBHOOK_TOKEN").unwrap_or_default();
    let (tx, rx) = mpsc::channel::<String>();
    if let Ok(mut guard) = WEBHOOK_TX.lock() {
        *guard = Some(tx);
    }

    thread::spawn(move || {
        let client = match reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[bridge] webhook client init failed: {e}");
                return;
            }
        };

        while let Ok(body) = rx.recv() {
            let mut req = client
                .post(&url)
                .header("content-type", "application/json")
                .body(body);
            if !token.is_empty() {
                req = req.header("authorization", format!("Bearer {token}"));
            }
            if let Err(e) = req.send() {
                eprintln!("[bridge] webhook post failed: {e}");
            }
        }
    });
}
