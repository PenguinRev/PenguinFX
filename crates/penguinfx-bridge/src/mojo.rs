use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const MAGIC: u32 = 0x31504851;
const VERSION: u16 = 1;
const HEADER: usize = 40;

pub struct Frame {
    pub op: u16,
    pub rid: u32,
    pub status: i32,
    pub value0: u64,
    pub msg: String,
    pub body: Vec<u8>,
}

pub struct Mojo {
    s: UnixStream,
}

fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn rd_u16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn rd_u64(b: &[u8], o: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(a)
}

fn read_all(s: &mut UnixStream, n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    let mut got = 0;
    while got < n {
        let r = s.read(&mut buf[got..])?;
        if r == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "eof",
            ));
        }
        got += r;
    }
    Ok(buf)
}

fn read_frame(s: &mut UnixStream) -> std::io::Result<Frame> {
    let h = read_all(s, HEADER)?;
    if rd_u32(&h, 0) != MAGIC || rd_u16(&h, 4) != VERSION {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "bad frame",
        ));
    }
    let cl = rd_u32(&h, 20) as usize;
    let ml = rd_u32(&h, 24) as usize;
    let bl = rd_u32(&h, 28) as usize;
    let payload = read_all(s, cl + ml + bl)?;
    Ok(Frame {
        op: rd_u16(&h, 6),
        rid: rd_u32(&h, 8),
        status: rd_u32(&h, 12) as i32,
        value0: rd_u64(&h, 32),
        msg: String::from_utf8_lossy(&payload[cl..cl + ml]).to_string(),
        body: payload[cl + ml..].to_vec(),
    })
}

fn write_frame(
    s: &mut UnixStream,
    op: u16,
    rid: u32,
    flags: u32,
    cmd: &[u8],
    body: &[u8],
) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(HEADER + cmd.len() + body.len());
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&rid.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&(cmd.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(cmd);
    out.extend_from_slice(body);
    s.write_all(&out)
}

fn runtime_dir(pid: u32) -> String {
    if let Ok(v) = std::env::var("SNOWLUMA_HOOK_RUNTIME_DIR") {
        if !v.is_empty() {
            return v;
        }
    }
    if let Ok(b) = std::fs::read(format!("/proc/{}/environ", pid)) {
        for part in b.split(|c| *c == 0) {
            let s = String::from_utf8_lossy(part);
            if let Some(v) = s.strip_prefix("SNOWLUMA_HOOK_RUNTIME_DIR=") {
                if !v.is_empty() {
                    return v.to_string();
                }
            }
            if let Some(v) = s.strip_prefix("XDG_RUNTIME_DIR=") {
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    "/tmp/snowluma-0".to_string()
}

impl Mojo {
    pub fn connect(pid: u32, kind: &str) -> std::io::Result<Mojo> {
        let path = format!("{}/mojo.{}.{}.sock", runtime_dir(pid), pid, kind);
        let mut s = UnixStream::connect(path)?;
        s.set_read_timeout(Some(Duration::from_secs(15)))?;
        s.set_write_timeout(Some(Duration::from_secs(15)))?;
        let _hello = read_frame(&mut s)?;
        Ok(Mojo { s })
    }

    pub fn wait_login(&mut self) -> Option<u64> {
        loop {
            let f = read_frame(&mut self.s).ok()?;
            if f.op == 7 {
                return Some(f.value0);
            }
        }
    }

    pub fn send(&mut self, cmd: &str, body: &[u8]) -> std::io::Result<(i32, String, Vec<u8>)> {
        write_frame(&mut self.s, 2, 1, 1, cmd.as_bytes(), body)?;
        loop {
            let f = read_frame(&mut self.s)?;
            if f.rid == 1 && (f.op == 4 || f.op == 5) {
                return Ok((f.status, f.msg, f.body));
            }
        }
    }
}
