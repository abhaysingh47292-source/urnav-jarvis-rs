//! Loopback WebSocket transport (pure-Rust RFC 6455 via `crate::ws`) plus an
//! in-memory pair for deterministic unit/integration tests.
//! Matches Freefall's `Transport` trait and never sets `SO_RCVTIMEO`.

use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use urnav_protocol::SESSION_PATH;

use crate::ws::{WsFrame, client_handshake, read_frame, write_frame};

const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const CHANNEL_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Text(String),
    Binary(Vec<u8>),
    Closed,
}

pub trait Transport: Send {
    fn send_text(&mut self, text: String) -> Result<(), String>;
    fn send_binary(&mut self, bytes: Vec<u8>) -> Result<(), String>;
    fn recv(&mut self, timeout: Duration) -> Result<Option<Incoming>, String>;
    fn close_reason(&self) -> Option<String> {
        None
    }
}

/// Validates that `url` is a plain `ws://` loopback Freefall/Urnav session URL.
pub fn loopback_addr(url: &str) -> Result<(SocketAddr, String), String> {
    let rest = url
        .strip_prefix("ws://")
        .ok_or_else(|| format!("only ws:// loopback URLs are supported (got {url})"))?;
    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let path = path_part.split('?').next().unwrap_or(path_part);
    if path != SESSION_PATH {
        return Err(format!("URL path must be {SESSION_PATH} (got {path})"));
    }
    if authority.contains('@') {
        return Err("URL must not contain credentials (@)".into());
    }
    let addrs: Vec<SocketAddr> = authority
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve {authority}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("no addresses resolved for {authority}"));
    }
    for a in &addrs {
        if !a.ip().is_loopback() {
            return Err(format!("refusing non-loopback brain address {a}"));
        }
    }
    Ok((addrs[0], authority.to_string()))
}

pub struct WsTransport {
    writer: TcpStream,
    rx: Receiver<Result<Incoming, String>>,
    close_reason: std::sync::Arc<parking_lot::Mutex<Option<String>>>,
}

impl WsTransport {
    pub fn connect(url: &str) -> Result<Self, String> {
        let (addr, host) = loopback_addr(url)?;
        let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
            .map_err(|e| format!("cannot reach the brain: {e}"))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
        client_handshake(&mut stream, &host, SESSION_PATH)?;

        let mut reader = stream
            .try_clone()
            .map_err(|e| format!("failed to clone ws stream: {e}"))?;
        let mut pong_writer = stream
            .try_clone()
            .map_err(|e| format!("failed to clone ws writer: {e}"))?;
        let (tx, rx) = mpsc::sync_channel(CHANNEL_DEPTH);
        let close_slot = std::sync::Arc::new(parking_lot::Mutex::new(None::<String>));
        let close_writer = close_slot.clone();

        thread::Builder::new()
            .name("brain-socket-reader".into())
            .spawn(move || loop {
                match read_frame(&mut reader) {
                    Ok(WsFrame::Text(t)) => {
                        if tx.send(Ok(Incoming::Text(t))).is_err() {
                            break;
                        }
                    }
                    Ok(WsFrame::Binary(b)) => {
                        if tx.send(Ok(Incoming::Binary(b))).is_err() {
                            break;
                        }
                    }
                    Ok(WsFrame::Ping(p)) => {
                        let _ = write_frame(&mut pong_writer, &WsFrame::Pong(p), true);
                    }
                    Ok(WsFrame::Pong(_)) => {}
                    Ok(WsFrame::Close { reason, .. }) => {
                        if !reason.is_empty() {
                            *close_writer.lock() = Some(reason);
                        }
                        let _ = tx.send(Ok(Incoming::Closed));
                        break;
                    }
                    Err(e) if e.kind() == ErrorKind::UnexpectedEof => {
                        let _ = tx.send(Ok(Incoming::Closed));
                        break;
                    }
                    Err(e) => {
                        let _ = tx.send(Err(format!("brain connection read error: {e}")));
                        break;
                    }
                }
            })
            .map_err(|e| format!("failed to spawn socket reader thread: {e}"))?;

        Ok(Self {
            writer: stream,
            rx,
            close_reason: close_slot,
        })
    }
}

impl Transport for WsTransport {
    fn send_text(&mut self, text: String) -> Result<(), String> {
        write_frame(&mut self.writer, &WsFrame::Text(text), true).map_err(|e| {
            if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) {
                "the brain stopped reading (write timed out)".into()
            } else {
                format!("send text failed: {e}")
            }
        })
    }

    fn send_binary(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        write_frame(&mut self.writer, &WsFrame::Binary(bytes), true)
            .map_err(|e| format!("send binary failed: {e}"))
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Incoming>, String> {
        let wait = timeout.max(Duration::from_millis(1));
        match self.rx.recv_timeout(wait) {
            Ok(Ok(item)) => Ok(Some(item)),
            Ok(Err(e)) => Err(e),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err("brain reader exited unexpectedly".into()),
        }
    }

    fn close_reason(&self) -> Option<String> {
        self.close_reason.lock().clone()
    }
}

pub struct MemTransport {
    tx: Sender<Incoming>,
    rx: Receiver<Incoming>,
}

pub fn mem_pair() -> (MemTransport, MemTransport) {
    let (a_tx, a_rx) = mpsc::channel();
    let (b_tx, b_rx) = mpsc::channel();
    (
        MemTransport { tx: a_tx, rx: b_rx },
        MemTransport { tx: b_tx, rx: a_rx },
    )
}

impl Transport for MemTransport {
    fn send_text(&mut self, text: String) -> Result<(), String> {
        self.tx
            .send(Incoming::Text(text))
            .map_err(|_| "peer disconnected".into())
    }

    fn send_binary(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.tx
            .send(Incoming::Binary(bytes))
            .map_err(|_| "peer disconnected".into())
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Incoming>, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(item) => Ok(Some(item)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Ok(Some(Incoming::Closed)),
        }
    }
}
