//! Minimal WebSocket server for the Milky event channel.
//!
//! Only what the protocol needs: handshake, text frames out, ping/pong and
//! close handling. No extensions, no fragmentation, no client-to-server data.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn write_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut out = Vec::with_capacity(10 + payload.len());
    out.push(0x80 | opcode);
    let len = payload.len();
    if len < 126 {
        out.push(len as u8);
    } else if len <= 65_535 {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    stream.write_all(&out)?;
    stream.flush()
}

fn read_frame(stream: &mut TcpStream, first: u8) -> io::Result<(u8, Vec<u8>)> {
    let opcode = first & 0x0f;
    let mut b = [0u8; 1];
    stream.read_exact(&mut b)?;
    let masked = b[0] & 0x80 != 0;
    let mut len = (b[0] & 0x7f) as u64;
    if len == 126 {
        let mut v = [0u8; 2];
        stream.read_exact(&mut v)?;
        len = u16::from_be_bytes(v) as u64;
    } else if len == 127 {
        let mut v = [0u8; 8];
        stream.read_exact(&mut v)?;
        len = u64::from_be_bytes(v);
    }
    if len > 1_048_576 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ws frame too large"));
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask)?;
    }
    let mut payload = vec![0u8; len as usize];
    stream.read_exact(&mut payload)?;
    if masked {
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i % 4];
        }
    }
    Ok((opcode, payload))
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Upgrade an HTTP request to WebSocket and stream events from `rx`.
pub fn serve(mut stream: TcpStream, headers: &[(String, String)]) -> io::Result<()> {
    let key = header(headers, "sec-websocket-key")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing ws key"))?;
    let accept = base64(&sha1(format!("{key}{GUID}").as_bytes()));
    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(handshake.as_bytes())?;
    stream.flush()?;

    let (tx, rx) = mpsc::channel::<String>();
    let ws_id = crate::events::register_ws(tx);

    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    let mut closed = false;

    while !closed {
        while let Ok(text) = rx.try_recv() {
            if write_frame(&mut stream, 0x1, text.as_bytes()).is_err() {
                closed = true;
                break;
            }
        }
        if closed {
            break;
        }

        let mut first = [0u8; 1];
        match stream.read(&mut first) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
            {
                continue
            }
            Err(_) => break,
        }

        match read_frame(&mut stream, first[0]) {
            Ok((0x8, _)) => {
                let _ = write_frame(&mut stream, 0x8, &[]);
                break;
            }
            Ok((0x9, payload)) => {
                let _ = write_frame(&mut stream, 0xA, &payload);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }

    crate::events::unregister_ws(ws_id);
    Ok(())
}

#[allow(dead_code)]
pub fn _sender_type(_: Sender<String>) {}
