//! Client for the Node injector host.
//!
//! The official `.node` addon is an N-API module: it can only be loaded by a
//! Node runtime via `process.dlopen`, so the Rust side talks to a tiny Node
//! helper (`scripts/node-injector/injector.mjs`) over JSON lines instead of
//! reimplementing ptrace/PE loading.
//!
//! The helper is the only place that knows about the addon's five N-API
//! methods. Everything here depends on the JSON contract alone.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Handle {
    pub base: String,
    pub entry: String,
    pub exception_table: String,
    pub size: u64,
}

#[allow(dead_code)]
impl Handle {
    pub fn to_json(&self) -> Value {
        json!({
            "base": self.base,
            "entry": self.entry,
            "exceptionTable": self.exception_table,
            "size": self.size,
        })
    }
}

pub struct Injector {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    next_id: u64,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn first_existing(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|p| p.exists())
}

pub fn injector_script() -> PathBuf {
    if let Ok(p) = std::env::var("PFX_INJECTOR_JS") {
        return PathBuf::from(p);
    }
    let base = exe_dir();
    first_existing(vec![
        base.join("scripts/node-injector/injector.mjs"),
        base.join("../scripts/node-injector/injector.mjs"),
        PathBuf::from("scripts/node-injector/injector.mjs"),
    ])
    .unwrap_or_else(|| PathBuf::from("scripts/node-injector/injector.mjs"))
}

pub fn payload_dir() -> PathBuf {
    if let Ok(p) = std::env::var("PFX_PAYLOAD_DIR") {
        return PathBuf::from(p);
    }
    let base = exe_dir();
    first_existing(vec![
        base.join("payload"),
        base.join("../payload"),
        PathBuf::from("payload"),
    ])
    .unwrap_or_else(|| PathBuf::from("payload"))
}

/// (addon path, payload library path) for the current platform.
pub fn payload_pair() -> Option<(PathBuf, PathBuf)> {
    let dir = payload_dir();
    let (sub, stem, ext) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => ("linux-x64", "snowluma-linux-x64", "so"),
        ("linux", "aarch64") => ("linux-arm64", "snowluma-linux-arm64", "so"),
        ("windows", "x86_64") => ("win32-x64", "snowluma-win32-x64", "dll"),
        _ => return None,
    };
    let addon = dir.join(sub).join(format!("{stem}.node"));
    let lib = dir.join(sub).join(format!("{stem}.{ext}"));
    if addon.exists() && lib.exists() {
        Some((addon, lib))
    } else {
        None
    }
}

#[allow(dead_code)]
impl Injector {
    pub fn spawn() -> std::io::Result<Injector> {
        let node = std::env::var("PFX_NODE_BIN").unwrap_or_else(|_| "node".to_string());
        let script = injector_script();

        let mut cmd = Command::new(node);
        cmd.arg(script)
            .arg("--serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "injector stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "injector stdout"))?;

        Ok(Injector {
            child,
            stdin,
            out: BufReader::new(stdout),
            next_id: 1,
        })
    }

    fn call(&mut self, op: &str, extra: Value) -> std::io::Result<Value> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);

        let mut req = json!({ "id": id, "op": op });
        if let Value::Object(map) = extra {
            for (k, v) in map {
                req[&k] = v;
            }
        }

        let line = serde_json::to_string(&req)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.stdin.write_all(line.as_bytes())?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;

        let mut resp = String::new();
        let n = self.out.read_line(&mut resp)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "injector host exited",
            ));
        }

        let value: Value = serde_json::from_str(resp.trim())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        if value.get("id").and_then(Value::as_u64) != Some(id) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "injector response id mismatch",
            ));
        }

        if value.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(value)
        } else {
            let msg = value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("injector error")
                .to_string();
            Err(std::io::Error::new(std::io::ErrorKind::Other, msg))
        }
    }

    pub fn list(&mut self) -> std::io::Result<Vec<u32>> {
        let v = self.call("list", json!({}))?;
        Ok(v.get("pids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64())
                    .map(|x| x as u32)
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn inject(
        &mut self,
        pid: u32,
        addon: &PathBuf,
        payload: &PathBuf,
    ) -> std::io::Result<Handle> {
        let v = self.call(
            "inject",
            json!({
                "pid": pid,
                "addon": addon.to_string_lossy(),
                "payload": payload.to_string_lossy(),
            }),
        )?;
        let h = v.get("handle").cloned().unwrap_or(Value::Null);
        let field = |name: &str| {
            h.get(name)
                .and_then(Value::as_str)
                .unwrap_or("0x0")
                .to_string()
        };
        Ok(Handle {
            base: field("base"),
            entry: field("entry"),
            exception_table: field("exceptionTable"),
            size: h.get("size").and_then(Value::as_u64).unwrap_or(0),
        })
    }

    pub fn unload(&mut self, pid: u32, handle: &Handle) -> std::io::Result<()> {
        self.call("unload", json!({ "pid": pid, "handle": handle.to_json() }))?;
        Ok(())
    }

    pub fn integrity(&mut self) -> std::io::Result<Value> {
        let v = self.call("integrity", json!({}))?;
        Ok(v.get("integrity").cloned().unwrap_or(Value::Null))
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
