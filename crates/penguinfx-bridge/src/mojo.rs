//! SnowLuma pipe client.
//!
//! Wire contract: 40-byte header, MAGIC "QHP1" (0x31504851), version 1.
//! The client only depends on the payload's exported pipe behaviour, never on
//! its internals, so a newer payload build can be dropped in without code
//! changes here.
//!
//! Transport is platform-split: unix domain socket on Linux, named pipe
//! `\\.\pipe\mojo.<pid>.<kind>` on Windows.

use std::io::{self, Read, Write};
use std::time::Duration;

pub const MAGIC: u32 = 0x3150_4851;
pub const VERSION: u16 = 1;
const HEADER: usize = 40;
const MAX_FIELD: usize = 64 * 1024 * 1024;

pub const OP_HELLO: u16 = 1;
pub const OP_SEND_REQUEST: u16 = 2;
pub const OP_SEND_ACK: u16 = 3;
pub const OP_SEND_REPLY: u16 = 4;
pub const OP_ERROR: u16 = 5;
pub const OP_RECV_PACKET: u16 = 6;
pub const OP_LOGIN_STATE: u16 = 7;
pub const OP_LOGIN_IDENTITY_HINT: u16 = 17;
pub const OP_CLIENT_MESSAGE_RECEIPT: u16 = 21;
pub const OP_CLIENT_MESSAGE_STATE: u16 = 22;

pub const FLAG_WANT_REPLY: u32 = 1;
pub const FLAG_LOGGED_IN: u32 = 1;

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub op: u16,
    pub rid: u32,
    pub status: i32,
    pub flags: u32,
    pub value0: u64,
    pub cmd: String,
    pub msg: String,
    pub body: Vec<u8>,
}

enum Conn {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    #[cfg(windows)]
    Pipe(std::fs::File),
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            #[cfg(unix)]
            Conn::Unix(s) => s.read(buf),
            #[cfg(windows)]
            Conn::Pipe(f) => f.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            #[cfg(unix)]
            Conn::Unix(s) => s.write(buf),
            #[cfg(windows)]
            Conn::Pipe(f) => f.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Conn::Unix(s) => s.flush(),
            #[cfg(windows)]
            Conn::Pipe(f) => f.flush(),
        }
    }
}

pub struct Mojo {
    conn: Conn,
    next_rid: u32,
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

fn read_all(c: &mut Conn, n: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    let mut got = 0;
    while got < n {
        let r = c.read(&mut buf[got..])?;
        if r == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "pipe eof"));
        }
        got += r;
    }
    Ok(buf)
}

fn read_frame(c: &mut Conn) -> io::Result<Frame> {
    let h = read_all(c, HEADER)?;
    if rd_u32(&h, 0) != MAGIC || rd_u16(&h, 4) != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad frame header",
        ));
    }
    let cmd_len = rd_u32(&h, 20) as usize;
    let msg_len = rd_u32(&h, 24) as usize;
    let body_len = rd_u32(&h, 28) as usize;
    if cmd_len > MAX_FIELD || msg_len > MAX_FIELD || body_len > MAX_FIELD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame field too large",
        ));
    }
    let payload = read_all(c, cmd_len + msg_len + body_len)?;
    Ok(Frame {
        op: rd_u16(&h, 6),
        rid: rd_u32(&h, 8),
        status: rd_u32(&h, 12) as i32,
        flags: rd_u32(&h, 16),
        value0: rd_u64(&h, 32),
        cmd: String::from_utf8_lossy(&payload[..cmd_len]).to_string(),
        msg: String::from_utf8_lossy(&payload[cmd_len..cmd_len + msg_len]).to_string(),
        body: payload[cmd_len + msg_len..].to_vec(),
    })
}

fn write_frame(
    c: &mut Conn,
    op: u16,
    rid: u32,
    flags: u32,
    cmd: &[u8],
    body: &[u8],
) -> io::Result<()> {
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
    c.write_all(&out)?;
    c.flush()
}

fn write_frame_v0(
    c: &mut Conn,
    op: u16,
    rid: u32,
    flags: u32,
    value0: u64,
    cmd: &[u8],
    body: &[u8],
) -> io::Result<()> {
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
    out.extend_from_slice(&value0.to_le_bytes());
    out.extend_from_slice(cmd);
    out.extend_from_slice(body);
    c.write_all(&out)?;
    c.flush()
}

/// Runtime directory of the target process, mirroring the payload's own
/// resolution order. Windows named pipes ignore this entirely.
#[cfg_attr(windows, allow(dead_code))]
fn runtime_dir(pid: u32) -> String {
    if let Ok(v) = std::env::var("SNOWLUMA_HOOK_RUNTIME_DIR") {
        if v.starts_with('/') {
            return v;
        }
    }

    #[cfg(unix)]
    {
        if let Ok(b) = std::fs::read(format!("/proc/{pid}/environ")) {
            for part in b.split(|c| *c == 0) {
                let s = String::from_utf8_lossy(part);
                if let Some(v) = s.strip_prefix("SNOWLUMA_HOOK_RUNTIME_DIR=") {
                    if v.starts_with('/') {
                        return v.to_string();
                    }
                }
                if let Some(v) = s.strip_prefix("XDG_RUNTIME_DIR=") {
                    if v.starts_with('/') {
                        return v.to_string();
                    }
                }
            }
        }
        if let Some(uid) = proc_uid(pid).or_else(|| proc_uid(std::process::id())) {
            return format!("/tmp/snowluma-{uid}");
        }
        "/tmp/snowluma-0".to_string()
    }

    #[cfg(windows)]
    {
        let _ = pid;
        String::new()
    }
}

#[cfg(unix)]
fn proc_uid(pid: u32) -> Option<u32> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = text.lines().find(|l| l.starts_with("Uid:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(unix)]
fn connect_conn(pid: u32, kind: &str) -> io::Result<Conn> {
    let path = format!("{}/mojo.{}.{}.sock", runtime_dir(pid), pid, kind);
    Ok(Conn::Unix(std::os::unix::net::UnixStream::connect(path)?))
}

#[cfg(windows)]
fn connect_conn(pid: u32, kind: &str) -> io::Result<Conn> {
    use std::time::Instant;

    const ERROR_PIPE_BUSY: i32 = 231;
    let path = format!(r"\\.\pipe\mojo.{pid}.{kind}");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        {
            Ok(f) => return Ok(Conn::Pipe(f)),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(e),
        }
    }
}

impl Mojo {
    pub fn connect(pid: u32, kind: &str) -> io::Result<Mojo> {
        let conn = connect_conn(pid, kind)?;
        let mut m = Mojo { conn, next_rid: 1 };
        m.set_timeouts(Duration::from_secs(15))?;
        // The payload pushes a hello frame immediately after accept.
        let hello = m.read_frame()?;
        if hello.op != OP_HELLO {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("expected hello, got op {}", hello.op),
            ));
        }
        Ok(m)
    }

    fn set_timeouts(&mut self, d: Duration) -> io::Result<()> {
        #[cfg(unix)]
        {
            let Conn::Unix(s) = &self.conn;
            s.set_read_timeout(Some(d))?;
            s.set_write_timeout(Some(d))?;
        }
        #[cfg(windows)]
        let _ = d;
        Ok(())
    }

    pub fn read_frame(&mut self) -> io::Result<Frame> {
        read_frame(&mut self.conn)
    }

    /// Block until a login-state frame arrives; returns the UIN.
    pub fn wait_login(&mut self) -> Option<u64> {
        loop {
            let f = self.read_frame().ok()?;
            if f.op == OP_LOGIN_STATE {
                let logged_in = (f.flags & FLAG_LOGGED_IN) != 0 || f.status != 0;
                if !logged_in {
                    return None;
                }
                if f.value0 != 0 {
                    return Some(f.value0);
                }
                if let Ok(v) = f.msg.trim().parse::<u64>() {
                    return Some(v);
                }
                return None;
            }
        }
    }

    /// Send a login identity hint (op 17). The payload answers with a
    /// login-state frame before the ack when the hinted UIN matches the
    /// account QQ actually has open.
    pub fn send_login_hint(&mut self, uin: u64) -> io::Result<Option<(u64, bool)>> {
        let rid = self.next_rid;
        self.next_rid = self.next_rid.wrapping_add(1);
        if self.next_rid == 0 {
            self.next_rid = 1;
        }

        write_frame_v0(
            &mut self.conn,
            OP_LOGIN_IDENTITY_HINT,
            rid,
            0,
            uin,
            b"",
            b"",
        )?;

        let mut seen = None;
        loop {
            let f = self.read_frame()?;
            if f.op == OP_LOGIN_STATE {
                let logged_in = (f.flags & FLAG_LOGGED_IN) != 0 || f.status != 0;
                let got = if f.value0 != 0 {
                    f.value0
                } else {
                    f.msg.trim().parse::<u64>().unwrap_or(0)
                };
                seen = Some((got, logged_in));
            }
            if f.rid != rid {
                continue;
            }
            match f.op {
                OP_SEND_ACK => return Ok(seen),
                OP_ERROR => {
                    return Err(io::Error::new(
                        io::ErrorKind::Other,
                        if f.msg.is_empty() {
                            "login hint rejected".to_string()
                        } else {
                            f.msg
                        },
                    ))
                }
                _ => continue,
            }
        }
    }

    /// Send a service command and wait for ack, then reply.
    pub fn send(&mut self, cmd: &str, body: &[u8]) -> io::Result<(i32, String, Vec<u8>)> {
        let rid = self.next_rid;
        self.next_rid = self.next_rid.wrapping_add(1);
        if self.next_rid == 0 {
            self.next_rid = 1;
        }

        write_frame(
            &mut self.conn,
            OP_SEND_REQUEST,
            rid,
            FLAG_WANT_REPLY,
            cmd.as_bytes(),
            body,
        )?;

        loop {
            let f = self.read_frame()?;
            if f.rid != rid {
                // Interleaved login-state / recv pushes on the control pipe.
                continue;
            }
            match f.op {
                OP_SEND_ACK => continue,
                OP_SEND_REPLY => return Ok((f.status, f.msg, f.body)),
                OP_ERROR => {
                    let status = if f.status == 0 { -1 } else { f.status };
                    return Ok((status, f.msg, f.body));
                }
                _ => continue,
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn frame_bytes(
        op: u16,
        rid: u32,
        flags: u32,
        status: i32,
        value0: u64,
        cmd: &str,
        msg: &str,
        body: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC.to_le_bytes());
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&op.to_le_bytes());
        out.extend_from_slice(&rid.to_le_bytes());
        out.extend_from_slice(&status.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(cmd.len() as u32).to_le_bytes());
        out.extend_from_slice(&(msg.len() as u32).to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&value0.to_le_bytes());
        out.extend_from_slice(cmd.as_bytes());
        out.extend_from_slice(msg.as_bytes());
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn send_waits_for_ack_then_reply() {
        let dir = std::env::temp_dir().join(format!("pfx-mojo-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("mojo.4242.control.sock");
        let _ = std::fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).unwrap();
        std::env::set_var("SNOWLUMA_HOOK_RUNTIME_DIR", &dir);

        let sock_for_server = sock.clone();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.write_all(&frame_bytes(
                OP_HELLO,
                0,
                0,
                0,
                4242,
                "",
                sock_for_server.to_string_lossy().as_ref(),
                &[],
            ))
            .unwrap();
            let mut h = [0u8; HEADER];
            s.read_exact(&mut h).unwrap();
            let cmd_len = rd_u32(&h, 20) as usize;
            let body_len = rd_u32(&h, 28) as usize;
            let mut payload = vec![0u8; cmd_len + body_len];
            s.read_exact(&mut payload).unwrap();
            assert_eq!(rd_u16(&h, 6), OP_SEND_REQUEST);
            assert_eq!(&payload[..cmd_len], b"OidbSvcTrpcTcp.0xfe5_2");
            let rid = rd_u32(&h, 8);
            s.write_all(&frame_bytes(OP_SEND_ACK, rid, 1, 0, 0, "", "", &[]))
                .unwrap();
            s.write_all(&frame_bytes(OP_SEND_REPLY, rid, 0, 0, 0, "", "", b"ok"))
                .unwrap();
        });

        let mut m = Mojo::connect(4242, "control").unwrap();
        let (status, msg, body) = m.send("OidbSvcTrpcTcp.0xfe5_2", b"{}").unwrap();
        assert_eq!(status, 0);
        assert_eq!(msg, "");
        assert_eq!(body, b"ok");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
