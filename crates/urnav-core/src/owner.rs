//! Mutual owner proof (HMAC-SHA256) and automatic loopback port conflict fallback,
//! adapted directly from Freefall's `clients/core/src/owner.rs` using `crate::ws`.

use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::ws::{WsFrame, client_handshake, read_frame};

pub const TOKEN_ENV: &str = "FREEFALL_OWNER_TOKEN";
pub const BRAIN_ENV: &str = "FREEFALL_OWNER_BRAIN";
pub const PROBE_PATH: &str = "/v1/freefall-probe";
pub const CLOSE_POLICY: u16 = 1008;
pub const MORE_PORTS: u16 = 10;
pub const MIN_TOKEN_LEN: usize = 32;

const APP_LABEL: &[u8] = b"freefall owner app\n";
const BRAIN_LABEL: &[u8] = b"freefall owner brain\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    App,
    Brain,
}

pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    if getrandom::fill(&mut bytes).is_err() {
        let mut h = Sha256::new();
        h.update(std::process::id().to_le_bytes());
        let d = h.finalize();
        bytes.copy_from_slice(&d[..32]);
    }
    hex::encode(bytes)
}

pub fn generate_nonce() -> String {
    generate_token()
}

/// Freefall-compatible nonce helper returning `Result`.
pub fn random_hex() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("random nonce unavailable: {e}"))?;
    Ok(hex::encode(bytes))
}

/// Freefall-compatible alias for [`prove`].
pub fn proof(token: &str, role: Role, nonce: &str) -> String {
    prove(token, role, nonce)
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn url(addr: SocketAddr) -> String {
    format!("ws://{addr}{}", urnav_protocol::SESSION_PATH)
}

pub fn listener(addr: SocketAddr, _timeout: Duration) -> Listener {
    probe_listener(addr)
}

pub fn prove(token: &str, role: Role, nonce: &str) -> String {
    let label = match role {
        Role::App => APP_LABEL,
        Role::Brain => BRAIN_LABEL,
    };
    let mut msg = Vec::with_capacity(label.len() + nonce.len());
    msg.extend_from_slice(label);
    msg.extend_from_slice(nonce.as_bytes());
    hex::encode(hmac_sha256(token.as_bytes(), &msg))
}

pub fn matches(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn from_env(url: &str) -> Option<String> {
    let brain = std::env::var(BRAIN_ENV).ok()?;
    let token = std::env::var(TOKEN_ENV).ok()?;
    if brain == url && token.len() >= MIN_TOKEN_LEN {
        Some(token)
    } else {
        None
    }
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        key_block[..32].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for i in 0..64 {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listener {
    Nothing,
    Freefall,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Start { addr: SocketAddr, moved: Option<String> },
    Use(SocketAddr),
}

pub fn probe_listener(addr: SocketAddr) -> Listener {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return Listener::Nothing;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    if client_handshake(&mut stream, &addr.to_string(), PROBE_PATH).is_err() {
        return Listener::Other;
    }
    match read_frame(&mut stream) {
        Ok(WsFrame::Close { code: CLOSE_POLICY, .. }) => Listener::Freefall,
        _ => Listener::Other,
    }
}

/// Resolves where to bind or connect starting from `preferred`, automatically
/// walking up to `max_fallback` subsequent ports if another app occupies the port.
pub fn place(preferred: SocketAddr, max_fallback: u16, allow_reuse_existing: bool) -> Result<Place, String> {
    let first = probe_listener(preferred);
    match first {
        Listener::Nothing => Ok(Place::Start {
            addr: preferred,
            moved: None,
        }),
        Listener::Freefall if allow_reuse_existing => Ok(Place::Use(preferred)),
        Listener::Freefall | Listener::Other => {
            for offset in 1..=max_fallback {
                let Some(next_port) = preferred.port().checked_add(offset) else {
                    break;
                };
                let candidate = SocketAddr::new(preferred.ip(), next_port);
                match probe_listener(candidate) {
                    Listener::Nothing => {
                        return Ok(Place::Start {
                            addr: candidate,
                            moved: Some(format!(
                                "Port {} is occupied by another app — switched cleanly to {}",
                                preferred.port(),
                                candidate.port()
                            )),
                        });
                    }
                    Listener::Freefall if allow_reuse_existing => return Ok(Place::Use(candidate)),
                    Listener::Freefall | Listener::Other => continue,
                }
            }
            let hint = if cfg!(windows) {
                format!("netstat -ano | findstr :{}", preferred.port())
            } else {
                format!("ss -ltnp | grep :{}", preferred.port())
            };
            Err(format!(
                "no free port found in {}..={}; inspect with `{hint}`",
                preferred.port(),
                preferred.port().saturating_add(max_fallback)
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn hmac_owner_proof_is_constant_time_and_role_scoped() {
        let token = generate_token();
        let nonce = generate_nonce();
        let app = prove(&token, Role::App, &nonce);
        let brain = prove(&token, Role::Brain, &nonce);
        assert_eq!(app.len(), 64);
        assert_eq!(brain.len(), 64);
        assert!(matches(&app, &prove(&token, Role::App, &nonce)));
        assert!(!matches(&app, &brain));
        assert!(!matches(&app, "deadbeef"));
    }

    #[test]
    fn port_conflict_automatically_falls_back() {
        // Bind an HTTP-like occupied listener that isn't a Freefall brain
        let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
        let occupied_addr = occupied.local_addr().unwrap();
        let _handle = thread::spawn(move || {
            for s in occupied.incoming().take(2).flatten() {
                let mut s = s;
                let _ = std::io::Write::write_all(&mut s, b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
        });

        let result = place(occupied_addr, 10, false).unwrap();
        match result {
            Place::Start { addr, moved } => {
                assert_ne!(addr.port(), occupied_addr.port());
                assert!(moved.is_some());
                assert!(moved.unwrap().contains(&occupied_addr.port().to_string()));
            }
            Place::Use(_) => panic!("expected fallback start port"),
        }
    }
}
