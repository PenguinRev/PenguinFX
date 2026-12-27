use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::process;
use std::time::Duration;

const MAGIC: u32 = 0x3150_4851;
const VERSION: u16 = 1;
const HEADER_SIZE: usize = 40;
const MAX_CMD: usize = 4096;
const MAX_MSG: usize = 65536;
const MAX_BODY: usize = 16 * 1024 * 1024;

const OP_HELLO: u16 = 1;
const OP_SEND_REQUEST: u16 = 2;
const OP_SEND_ACK: u16 = 3;
const OP_SEND_REPLY: u16 = 4;
const OP_ERROR: u16 = 5;
const OP_RECV_PACKET: u16 = 6;
const OP_LOGIN_STATE: u16 = 7;
const OP_LOGIN_IDENTITY_HINT: u16 = 17;
const OP_CLIENT_MESSAGE_RECEIPT: u16 = 21;
const OP_CLIENT_MESSAGE_STATE: u16 = 22;

const FLAG_WANT_REPLY: u32 = 1;
const FLAG_LOGGED_IN: u32 = 4;

#[derive(Debug)]
struct Frame {
    op: u16,
    request_id: u32,
    status: i32,
    flags: u32,
    value0: u64,
    cmd: String,
    msg: String,
    body: Vec<u8>,
}

impl Frame {
    fn op_name(&self) -> &'static str {
        match self.op {
            OP_HELLO => "hello",
            OP_SEND_REQUEST => "sendRequest",
            OP_SEND_ACK => "sendAck",
            OP_SEND_REPLY => "sendReply",
            OP_ERROR => "error",
            OP_RECV_PACKET => "recvPacket",
            OP_LOGIN_STATE => "loginState",
            OP_LOGIN_IDENTITY_HINT => "loginIdentityHint",
            OP_CLIENT_MESSAGE_RECEIPT => "clientMessageReceipt",
            OP_CLIENT_MESSAGE_STATE => "clientMessageState",
            _ => "unknown",
        }
    }
}

fn rd_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}
fn rd_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}
fn rd_i32(b: &[u8], off: usize) -> i32 {
    rd_u32(b, off) as i32
}
fn rd_u64(b: &[u8], off: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[off..off + 8]);
    u64::from_le_bytes(a)
}

fn encode_frame(
    op: u16,
    request_id: u32,
    status: i32,
    flags: u32,
    value0: u64,
    cmd: &str,
    msg: &str,
    body: &[u8],
) -> io::Result<Vec<u8>> {
    let c = cmd.as_bytes();
    let m = msg.as_bytes();
    if c.len() > MAX_CMD || m.len() > MAX_MSG || body.len() > MAX_BODY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "frame segment exceeds limit",
        ));
    }
    let mut out = Vec::with_capacity(HEADER_SIZE + c.len() + m.len() + body.len());
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&request_id.to_le_bytes());
    out.extend_from_slice(&(status as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&(c.len() as u32).to_le_bytes());
    out.extend_from_slice(&(m.len() as u32).to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&value0.to_le_bytes());
    out.extend_from_slice(c);
    out.extend_from_slice(m);
    out.extend_from_slice(body);
    Ok(out)
}

fn read_frame(s: &mut UnixStream) -> io::Result<Frame> {
    let mut h = [0u8; HEADER_SIZE];
    s.read_exact(&mut h)?;
    if rd_u32(&h, 0) != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("bad magic {:#x}", rd_u32(&h, 0)),
        ));
    }
    let ver = rd_u16(&h, 4);
    if ver != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("bad version {ver}"),
        ));
    }
    let cmd_len = rd_u32(&h, 20) as usize;
    let msg_len = rd_u32(&h, 24) as usize;
    let body_len = rd_u32(&h, 28) as usize;
    if cmd_len > MAX_CMD || msg_len > MAX_MSG || body_len > MAX_BODY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "segment length over limit",
        ));
    }
    let mut payload = vec![0u8; cmd_len + msg_len + body_len];
    s.read_exact(&mut payload)?;
    let cmd = String::from_utf8_lossy(&payload[..cmd_len]).to_string();
    let msg = String::from_utf8_lossy(&payload[cmd_len..cmd_len + msg_len]).to_string();
    let body = payload[cmd_len + msg_len..].to_vec();
    Ok(Frame {
        op: rd_u16(&h, 6),
        request_id: rd_u32(&h, 8),
        status: rd_i32(&h, 12),
        flags: rd_u32(&h, 16),
        value0: rd_u64(&h, 32),
        cmd,
        msg,
        body,
    })
}

fn hexdump(b: &[u8], limit: usize) -> String {
    let n = b.len().min(limit);
    let mut out = String::new();
    for (i, byte) in b[..n].iter().enumerate() {
        if i > 0 && i % 32 == 0 {
            out.push('\n');
        } else if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    if b.len() > n {
        out.push_str(&format!(" ... (+{} bytes)", b.len() - n));
    }
    out
}

fn print_frame(f: &Frame) {
    println!(
        "op={}({}) id={} status={} flags={:#x} value0={} cmd={:?} msg={:?} body={}B",
        f.op,
        f.op_name(),
        f.request_id,
        f.status,
        f.flags,
        f.value0,
        f.cmd,
        f.msg,
        f.body.len()
    );
    if !f.body.is_empty() {
        println!("body: {}", hexdump(&f.body, 512));
    }
}

fn runtime_dir(pid: u32) -> String {
    if let Ok(env_raw) = fs::read(format!("/proc/{pid}/environ")) {
        for entry in env_raw.split(|b| *b == 0) {
            if let Some(rest) = entry.strip_prefix(b"SNOWLUMA_HOOK_RUNTIME_DIR=") {
                return String::from_utf8_lossy(rest).to_string();
            }
            if let Some(rest) = entry.strip_prefix(b"XDG_RUNTIME_DIR=") {
                return String::from_utf8_lossy(rest).to_string();
            }
        }
    }
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            if let Some(uid) = rest.split_whitespace().next() {
                return format!("/tmp/snowluma-{uid}");
            }
        }
    }
    "/tmp/snowluma-0".to_string()
}

fn pipe_path(pid: u32, kind: &str) -> String {
    format!("{}/mojo.{}.{}.sock", runtime_dir(pid), pid, kind)
}

fn connect_pipe(pid: u32, kind: &str, timeout: Duration) -> io::Result<(UnixStream, Frame)> {
    let path = pipe_path(pid, kind);
    let mut s = UnixStream::connect(&path)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    let hello = read_frame(&mut s)?;
    if hello.op != OP_HELLO {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected hello, got op={}", hello.op),
        ));
    }
    Ok((s, hello))
}

fn parse_hex(s: &str) -> Vec<u8> {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    let bytes = clean.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

fn usage() {
    eprintln!(
        "usage: slmojo <pid> <mode> [args]\n\
         modes:\n\
         \thello                  connect control pipe, print hello\n\
         \tsend <cmd> [hexbody]   send a request on control pipe, wait reply\n\
         \trecv                   connect recv pipe, print frames as they arrive\n\
         \tlogin                  connect control pipe, wait for loginState\n\
         options: --timeout <sec>"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        usage();
        process::exit(2);
    }
    let pid: u32 = match args[1].parse() {
        Ok(v) => v,
        Err(_) => {
            usage();
            process::exit(2);
        }
    };
    let mode = args[2].as_str();
    let mut timeout = Duration::from_secs(10);
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 3;
    while i < args.len() {
        if args[i] == "--timeout" && i + 1 < args.len() {
            if let Ok(secs) = args[i + 1].parse::<u64>() {
                timeout = Duration::from_secs(secs);
            }
            i += 2;
        } else {
            rest.push(&args[i]);
            i += 1;
        }
    }

    let result = match mode {
        "hello" => (|| -> io::Result<()> {
            let (_s, hello) = connect_pipe(pid, "control", timeout)?;
            println!(
                "hello: pipe={:?} pid={} flags={:#x}",
                hello.msg, hello.value0, hello.flags
            );
            Ok(())
        })(),
        "send" => (|| -> io::Result<()> {
            if rest.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "send needs <cmd> [hexbody]",
                ));
            }
            let cmd = rest[0];
            let body = rest.get(1).map(|h| parse_hex(h)).unwrap_or_default();
            let (mut s, hello) = connect_pipe(pid, "control", timeout)?;
            println!(
                "hello: pipe={:?} pid={} flags={:#x}",
                hello.msg, hello.value0, hello.flags
            );
            let rid = 1u32;
            let frame = encode_frame(OP_SEND_REQUEST, rid, 0, FLAG_WANT_REPLY, 0, cmd, "", &body)?;
            s.write_all(&frame)?;
            s.flush()?;
            println!(
                "sent {} bytes cmd={:?} body={}B",
                frame.len(),
                cmd,
                body.len()
            );
            loop {
                let f = read_frame(&mut s)?;
                print_frame(&f);
                if f.request_id == rid && (f.op == OP_SEND_REPLY || f.op == OP_ERROR) {
                    if f.op == OP_SEND_REPLY && f.status != 0 {
                        println!("reply error status={} msg={:?}", f.status, f.msg);
                    }
                    break;
                }
            }
            Ok(())
        })(),
        "recv" => (|| -> io::Result<()> {
            let (mut s, hello) = connect_pipe(pid, "recv", timeout)?;
            println!(
                "hello: pipe={:?} pid={} flags={:#x}",
                hello.msg, hello.value0, hello.flags
            );
            s.set_read_timeout(Some(Duration::from_secs(3600)))?;
            loop {
                match read_frame(&mut s) {
                    Ok(f) => print_frame(&f),
                    Err(e) => {
                        eprintln!("recv ended: {e}");
                        break;
                    }
                }
            }
            Ok(())
        })(),
        "login" => (|| -> io::Result<()> {
            let (mut s, hello) = connect_pipe(pid, "control", timeout)?;
            println!(
                "hello: pipe={:?} pid={} flags={:#x}",
                hello.msg, hello.value0, hello.flags
            );
            loop {
                let f = read_frame(&mut s)?;
                print_frame(&f);
                if f.op == OP_LOGIN_STATE {
                    println!(
                        "login: loggedIn={} uin={:?} uinNumber={}",
                        f.flags & FLAG_LOGGED_IN != 0 || f.status != 0,
                        f.msg,
                        f.value0
                    );
                    break;
                }
            }
            Ok(())
        })(),
        _ => {
            usage();
            process::exit(2);
        }
    };

    if let Err(e) = result {
        eprintln!("error: {e}");
        process::exit(1);
    }
}
