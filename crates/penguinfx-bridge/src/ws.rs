//! Minimal WebSocket server for the Milky event channel.
//!
//! Only what the protocol needs: handshake, text frames out, ping/pong and
//! close handling. No extensions, no fragmentation, no client-to-server data.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// RFC 6455 accept value: base64(SHA-1(key + GUID)).
///
/// SHA-1 is what the handshake mandates; it carries no security weight of its
/// own, which is why it is only ever used here.
fn accept_key(key: &str) -> String {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;

    let mut input = String::with_capacity(key.len() + GUID.len());
    input.push_str(key);
    input.push_str(GUID);
    let digest = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, input.as_bytes());
    STANDARD.encode(digest.as_ref())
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
    let accept = accept_key(&key);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_key_matches_rfc6455_example() {
        // RFC 6455 section 1.3.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }
}
