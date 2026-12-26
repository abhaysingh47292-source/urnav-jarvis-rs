//! Minimal, zero-dependency RFC 6455 WebSocket codec for loopback Freefall v1 sessions.
//! Supports text/binary/ping/pong/close frames, client masking, HTTP upgrade handshake,
//! and probe close codes (1008 Policy) so Urnav Jarvis never depends on an external WS crate.

use std::io::{self, Read, Write};
use std::net::TcpStream;

use base64::Engine;
use sha2::{Digest, Sha256};

const WS_GUID: &[u8] = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Note: RFC 6455 uses SHA-1 for Sec-WebSocket-Accept. This tiny self-contained SHA-1
/// is strictly for the loopback WebSocket handshake (not password or signature crypto).
fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xEFCDAB89;
    let mut h2: u32 = 0x98BADCFE;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xC3D2E1F0;

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDCu32),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, h) in [h0, h1, h2, h3, h4].iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&h.to_be_bytes());
    }
    out
}

pub fn accept_key(client_key: &str) -> String {
    let mut input = Vec::with_capacity(client_key.len() + WS_GUID.len());
    input.extend_from_slice(client_key.trim().as_bytes());
    input.extend_from_slice(WS_GUID);
    base64::engine::general_purpose::STANDARD.encode(sha1_digest(&input))
}

/// Generates a deterministic non-secret entropy hash for WebSocket masking keys via CSPRNG.
fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    if getrandom::fill(&mut buf).is_err() {
        let mut h = Sha256::new();
        h.update(std::process::id().to_le_bytes());
        let d = h.finalize();
        let copy = N.min(d.len());
        buf[..copy].copy_from_slice(&d[..copy]);
    }
    buf
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WsFrame {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close { code: u16, reason: String },
}

pub fn write_frame<W: Write>(writer: &mut W, frame: &WsFrame, mask: bool) -> io::Result<()> {
    let (opcode, owned_payload): (u8, Vec<u8>) = match frame {
        WsFrame::Text(s) => (0x1, s.as_bytes().to_vec()),
        WsFrame::Binary(b) => (0x2, b.clone()),
        WsFrame::Close { code, reason } => {
            let mut p = Vec::with_capacity(2 + reason.len());
            p.extend_from_slice(&code.to_be_bytes());
            p.extend_from_slice(reason.as_bytes());
            (0x8, p)
        }
        WsFrame::Ping(b) => (0x9, b.clone()),
        WsFrame::Pong(b) => (0xA, b.clone()),
    };

    writer.write_all(&[0x80 | opcode])?;
    let len = owned_payload.len();
    let mask_bit = if mask { 0x80 } else { 0x00 };
    if len < 126 {
        writer.write_all(&[mask_bit | (len as u8)])?;
    } else if len <= u16::MAX as usize {
        writer.write_all(&[mask_bit | 126])?;
        writer.write_all(&(len as u16).to_be_bytes())?;
    } else {
        writer.write_all(&[mask_bit | 127])?;
        writer.write_all(&(len as u64).to_be_bytes())?;
    }

    if mask {
        let key: [u8; 4] = random_bytes();
        writer.write_all(&key)?;
        let masked: Vec<u8> = owned_payload
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ key[i % 4])
            .collect();
        writer.write_all(&masked)?;
    } else {
        writer.write_all(&owned_payload)?;
    }
    writer.flush()
}

pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<WsFrame> {
    let mut header = [0u8; 2];
    reader.read_exact(&mut header)?;
    let _fin = (header[0] & 0x80) != 0;
    let opcode = header[0] & 0x0F;
    let masked = (header[1] & 0x80) != 0;
    let mut len = (header[1] & 0x7F) as u64;

    if len == 126 {
        let mut ext = [0u8; 2];
        reader.read_exact(&mut ext)?;
        len = u16::from_be_bytes(ext) as u64;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        reader.read_exact(&mut ext)?;
        len = u64::from_be_bytes(ext);
    }

    // Cap single frame at 16 MiB to protect memory against malformed loopback peers.
    if len > 16 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "websocket frame exceeds 16 MiB limit",
        ));
    }

    let mask_key = if masked {
        let mut k = [0u8; 4];
        reader.read_exact(&mut k)?;
        Some(k)
    } else {
        None
    };

    let mut payload = vec![0u8; len as usize];
    reader.read_exact(&mut payload)?;
    if let Some(k) = mask_key {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= k[i % 4];
        }
    }

    match opcode {
        0x1 => {
            let text = String::from_utf8(payload)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            Ok(WsFrame::Text(text))
        }
        0x2 => Ok(WsFrame::Binary(payload)),
        0x8 => {
            let (code, reason) = if payload.len() >= 2 {
                let code = u16::from_be_bytes([payload[0], payload[1]]);
                let reason = String::from_utf8_lossy(&payload[2..]).into_owned();
                (code, reason)
            } else {
                (1005, String::new())
            };
            Ok(WsFrame::Close { code, reason })
        }
        0x9 => Ok(WsFrame::Ping(payload)),
        0xA => Ok(WsFrame::Pong(payload)),
        other => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported websocket opcode {other}"),
        )),
    }
}

fn read_http_line(stream: &mut TcpStream) -> io::Result<String> {
    let mut bytes = Vec::with_capacity(128);
    let mut one = [0u8; 1];
    loop {
        let n = stream.read(&mut one)?;
        if n == 0 {
            break;
        }
        bytes.push(one[0]);
        if one[0] == b'\n' || bytes.len() >= 8192 {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Performs an HTTP/1.1 client WebSocket upgrade on an already-connected loopback stream.
pub fn client_handshake(stream: &mut TcpStream, host_header: &str, path: &str) -> Result<(), String> {
    let key_raw: [u8; 16] = random_bytes();
    let key = base64::engine::general_purpose::STANDARD.encode(key_raw);
    let expected = accept_key(&key);

    let req = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("handshake write failed: {e}"))?;
    stream.flush().map_err(|e| format!("handshake flush failed: {e}"))?;

    let status_line = read_http_line(stream)
        .map_err(|e| format!("handshake read failed: {e}"))?;
    if !status_line.contains(" 101 ") {
        return Err(format!(
            "something other than a Freefall/Urnav brain answered on {host_header} ({})",
            status_line.trim()
        ));
    }

    let mut accept_ok = false;
    loop {
        let line = read_http_line(stream)
            .map_err(|e| format!("handshake header read failed: {e}"))?;
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("sec-websocket-accept")
            && val.trim() == expected
        {
            accept_ok = true;
        }
    }
    if !accept_ok {
        return Err("handshake failed: invalid Sec-WebSocket-Accept".into());
    }
    Ok(())
}

/// Performs an HTTP/1.1 server WebSocket upgrade; returns the requested HTTP path.
pub fn server_handshake(stream: &mut TcpStream) -> Result<String, String> {
    let req_line = read_http_line(stream)
        .map_err(|e| format!("server handshake read failed: {e}"))?;
    let path = req_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .to_string();

    let mut ws_key = None;
    loop {
        let line = read_http_line(stream)
            .map_err(|e| format!("server header read failed: {e}"))?;
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("sec-websocket-key")
        {
            ws_key = Some(val.trim().to_string());
        }
    }

    let Some(key) = ws_key else {
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
        return Err("missing Sec-WebSocket-Key".into());
    };
    let accept = accept_key(&key);
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream
        .write_all(resp.as_bytes())
        .map_err(|e| format!("server handshake write failed: {e}"))?;
    stream.flush().map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn rfc6455_accept_key_matches_spec_vector() {
        // RFC 6455 §1.3 official test vector
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn frame_round_trip_masked_and_unmasked() {
        for mask in [false, true] {
            let mut buf = Vec::new();
            let orig = WsFrame::Text("hello urnav jarvis v2".into());
            write_frame(&mut buf, &orig, mask).unwrap();
            let decoded = read_frame(&mut Cursor::new(buf)).unwrap();
            assert_eq!(decoded, orig);

            let mut bin_buf = Vec::new();
            let bin = WsFrame::Binary(vec![1, 0, 2, 3, 255]);
            write_frame(&mut bin_buf, &bin, mask).unwrap();
            assert_eq!(read_frame(&mut Cursor::new(bin_buf)).unwrap(), bin);
        }
    }
}
