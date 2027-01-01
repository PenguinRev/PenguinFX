//! Injection bootstrap and the resident receive loop.
//!
//! Responsibilities kept deliberately small:
//!   - make sure the target QQ process has the official payload loaded,
//!     using the Node injector host;
//!   - keep one reader on the recv pipe and fan frames out to SSE;
//!   - expose a status snapshot for `get_impl_info`.
//!
//! Everything else (actions, protocol encoding) stays in `actions/*` and
//! `penguinfx-proto`.

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use crate::inject::{self, Handle, Injector};
use crate::mojo::{self, Frame, Mojo};

#[derive(Clone)]
struct Status {
    pid: u32,
    injected: bool,
    method: String,
    error: String,
}

static STATUS: Mutex<Option<Status>> = Mutex::new(None);
static HANDLE: Mutex<Option<Handle>> = Mutex::new(None);
static LOGIN: Mutex<Option<(u64, bool)>> = Mutex::new(None);

fn set_status(pid: u32, injected: bool, method: &str, error: &str) {
    if let Ok(mut s) = STATUS.lock() {
        *s = Some(Status {
            pid,
            injected,
            method: method.to_string(),
            error: error.to_string(),
        });
    }
}

fn broadcast(value: Value) {
    crate::events::publish_json(&value);
}

fn hex(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

pub fn status_json() -> String {
    let status = STATUS.lock().ok().and_then(|s| s.clone());
    let pair = inject::payload_pair();
    let payload = match &pair {
        Some((addon, lib)) => json!({
            "addon": addon.to_string_lossy(),
            "library": lib.to_string_lossy(),
        }),
        None => Value::Null,
    };

    json!({
        "ok": status.is_some(),
        "pid": status.as_ref().map(|s| s.pid).unwrap_or(0),
        "injected": status.as_ref().map(|s| s.injected).unwrap_or(false),
        "method": status.as_ref().map(|s| s.method.clone()).unwrap_or_default(),
        "error": status.as_ref().map(|s| s.error.clone()).unwrap_or_default(),
        "login": LOGIN.lock().ok().and_then(|l| *l).map(|(uin, logged)| json!({
            "uin": uin,
            "logged_in": logged,
        })),
        "payload": payload,
    })
    .to_string()
}

/// Fire-and-forget startup path so the HTTP listener is never blocked by a
/// slow injection.
pub fn bootstrap_async() {
    thread::spawn(|| {
        if std::env::var("PFX_INJECT_ON_START").as_deref() == Ok("0") {
            return;
        }
        if let Err(e) = bootstrap() {
            eprintln!("[bridge] inject bootstrap failed: {e}");
            let pid = crate::util::qq_pid().parse().unwrap_or(0);
            set_status(pid, false, "", &e.to_string());
        }
    });
}

fn bootstrap() -> std::io::Result<()> {
    let pid: u32 = crate::util::qq_pid().parse().unwrap_or(0);
    if pid == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "QQ_PID is not set",
        ));
    }

    // Adopt an already-loaded payload instead of injecting twice.
    if Mojo::connect(pid, "control").is_ok() {
        set_status(pid, true, "adopt", "");
        spawn_recv(pid);
        spawn_login_reconcile(pid);
        return Ok(());
    }

    // Version gate: refuse injection for builds listed in knownBadVersions,
    // before the payload touches the client.
    let verdict = crate::compat::gate();
    if !verdict.allow {
        set_status(pid, false, "", &verdict.reason);
        return Err(std::io::Error::other(verdict.reason));
    }
    if verdict.warn {
        eprintln!("[bridge] {}", verdict.reason);
    }

    let (addon, lib) = inject::payload_pair().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no payload pair for this platform (expected payload/<platform>/snowluma-*.{node,so|dll})",
        )
    })?;

    let mut host = Injector::spawn()?;
    let handle = host.inject(pid, &addon, &lib)?;
    eprintln!(
        "[bridge] injected pid={pid} base={} entry={} size={}",
        handle.base, handle.entry, handle.size
    );
    if let Ok(mut h) = HANDLE.lock() {
        *h = Some(handle);
    }
    set_status(pid, true, "loadModuleManual", "");

    // The payload creates its sockets asynchronously; give it a moment before
    // the recv reader starts (it retries on its own anyway).
    thread::sleep(Duration::from_millis(200));
    spawn_recv(pid);
    spawn_login_reconcile(pid);
    Ok(())
}

#[allow(dead_code)]
pub fn unload() -> std::io::Result<()> {
    let pid: u32 = crate::util::qq_pid().parse().unwrap_or(0);
    let handle = HANDLE.lock().ok().and_then(|mut h| h.take());
    let handle = handle.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "no injection handle recorded")
    })?;
    let mut host = Injector::spawn()?;
    host.unload(pid, &handle)?;
    set_status(pid, false, "", "");
    Ok(())
}

pub fn login_state() -> Option<(u64, bool)> {
    LOGIN.lock().ok().and_then(|l| *l)
}

/// Read the UIN that QQ itself has open. Prefers an explicit override, then
/// the client's own auth file (`$HOME/.config/QQ/auth/login.enc`).
fn detect_uin(pid: u32) -> Option<u64> {
    if let Ok(v) = std::env::var("PFX_LOGIN_UIN") {
        if let Ok(u) = v.trim().parse::<u64>() {
            return Some(u);
        }
    }

    #[cfg(unix)]
    {
        let home = read_environ(pid, "HOME")?;
        let path = format!("{home}/.config/QQ/auth/login.enc");
        let text = std::fs::read_to_string(path).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        if let Some(u) = v
            .get("account")
            .and_then(Value::as_str)
            .and_then(|s| s.trim().parse::<u64>().ok())
        {
            return Some(u);
        }
        return v
            .get("loginList")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|e| e.get("uin"))
            .and_then(Value::as_str)
            .and_then(|s| s.trim().parse::<u64>().ok());
    }

    #[cfg(windows)]
    {
        let _ = pid;
        None
    }
}

#[cfg(unix)]
fn read_environ(pid: u32, key: &str) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    for part in raw.split(|c| *c == 0) {
        let s = String::from_utf8_lossy(part);
        if let Some(v) = s.strip_prefix(&format!("{key}=")) {
            return Some(v.to_string());
        }
    }
    None
}

/// The payload only pushes login-state on the login edge. When we inject or
/// adopt after QQ is already logged in, that edge is gone, so hint the
/// identity we can read locally and let the payload confirm it.
fn spawn_login_reconcile(pid: u32) {
    thread::spawn(move || {
        // A quick login can finish long after we inject (the container starts
        // QQ and the bridge at the same time), so keep probing instead of
        // giving up after a few seconds. The login edge still wins if it fires.
        for attempt in 0..200 {
            thread::sleep(Duration::from_millis(if attempt == 0 { 800 } else { 3000 }));

            if let Some((_, true)) = login_state() {
                return;
            }
            let Some(uin) = detect_uin(pid) else {
                continue;
            };

            match Mojo::connect(pid, "control") {
                Ok(mut m) => match m.send_login_hint(uin) {
                    Ok(state) => {
                        if let Some((got, logged)) = state {
                            if let Ok(mut l) = LOGIN.lock() {
                                *l = Some((got, logged));
                            }
                            broadcast(json!({
                                "type": "login_state",
                                "uin": got,
                                "logged_in": logged,
                            }));
                            if logged {
                                eprintln!("[bridge] login reconciled uin={got}");
                                crate::milky::start_refresh();
                                return;
                            }
                        }
                    }
                    Err(e) => eprintln!("[bridge] login hint failed: {e}"),
                },
                Err(e) => eprintln!("[bridge] login reconcile connect failed: {e}"),
            }
        }
    });
}

fn spawn_recv(pid: u32) {
    thread::spawn(move || loop {
        match Mojo::connect(pid, "recv") {
            Ok(mut m) => {
                eprintln!("[bridge] recv pipe connected pid={pid}");
                loop {
                    match m.read_frame() {
                        Ok(frame) => dispatch(frame),
                        Err(e) => {
                            eprintln!("[bridge] recv pipe closed pid={pid}: {e}");
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("[bridge] recv pipe unavailable pid={pid}: {e}");
            }
        }
        thread::sleep(Duration::from_secs(2));
    });
}

fn dispatch(frame: Frame) {
    match frame.op {
        mojo::OP_LOGIN_STATE => {
            let logged_in = (frame.flags & mojo::FLAG_LOGGED_IN) != 0 || frame.status != 0;
            let uin = if frame.value0 != 0 {
                frame.value0
            } else {
                frame.msg.trim().parse::<u64>().unwrap_or(0)
            };
            let was_logged_in = LOGIN
                .lock()
                .ok()
                .and_then(|l| *l)
                .map(|(_, on)| on)
                .unwrap_or(false);
            if let Ok(mut l) = LOGIN.lock() {
                *l = Some((uin, logged_in));
            }
            broadcast(json!({
                "type": "login_state",
                "uin": uin,
                "logged_in": logged_in,
            }));
            if logged_in {
                crate::milky::start_refresh();
            } else if was_logged_in && uin > 0 {
                let event = crate::milky::offline_event(uin, "login_state");
                crate::events::publish_packet(&event.to_string(), false);
            }
        }
        mojo::OP_RECV_PACKET => {
            // One account, many downstreams. The packet is broadcast once and
            // unchanged; each instance decides for itself whether it wants to
            // see its own account's messages.
            let self_sent = crate::cmd::is_self_sent(&frame);
            let text = json!({
                "type": "packet",
                "cmd": frame.cmd,
                "uin": frame.msg,
                "seq": frame.value0,
                "status": frame.status,
                "body": hex(&frame.body),
            })
            .to_string();
            crate::events::publish_packet(&text, self_sent);
            // Milky-shaped view of the same push, for downstream bots that
            // cannot decode raw packets. Raw stays published above.
            if let Some(event) = crate::milky::event_for(&frame) {
                crate::events::publish_packet(&event.to_string(), self_sent);
            }
            if !crate::cmd::should_ignore(&frame) {
                crate::cmd::handle(&frame);
            }
        }
        mojo::OP_CLIENT_MESSAGE_RECEIPT => {
            broadcast(json!({
                "type": "client_message_receipt",
                "uin": frame.msg,
                "seq": frame.value0,
                "status": frame.status,
                "body": hex(&frame.body),
            }));
        }
        mojo::OP_CLIENT_MESSAGE_STATE => {
            broadcast(json!({
                "type": "client_message_state",
                "status": frame.status,
                "reason": frame.value0,
            }));
        }
        mojo::OP_LOGIN_IDENTITY_HINT => {
            broadcast(json!({
                "type": "login_identity_hint",
                "uin": frame.msg,
            }));
        }
        mojo::OP_ERROR if frame.cmd == "runtime" => {
            eprintln!("[bridge] payload runtime error: {}", frame.msg);
            broadcast(json!({
                "type": "runtime_error",
                "message": frame.msg,
                "status": frame.status,
            }));
        }
        _ => {}
    }
}
