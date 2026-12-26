//! Embedded loopback Freefall v1 WebSocket brain server with automatic port fallback,
//! probe close code (`1008 Policy`), mutual HMAC-SHA256 owner proof, and Freefall safety gate.

use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use urnav_protocol::{
    Commands, ConfirmReply, ConfirmRequest, Envelope, LabelUpdated, Mode, Say,
    SessionCreate, SessionCreated, SESSION_PATH, WireCommand, brain::InputTextAppend, ev,
};

use crate::brain::gate::{Action, Command as GateCommand, Platform as GatePlatform, Rules};
use crate::brain::router::DualBrainRouter;
use crate::config::{ExecutionMode, UrnavConfig};
use crate::owner::{self, CLOSE_POLICY, PROBE_PATH, Place, Role};
use crate::tool_schema::{ConsentDecision, ToolCall, evaluate_consent, execute_tool};
use crate::ws::{WsFrame, read_frame, server_handshake, write_frame};

#[derive(Debug, Clone)]
pub struct BrainEndpoint {
    pub addr: SocketAddr,
    pub ws_url: String,
    pub moved_notice: Option<String>,
    pub owner_token: String,
}

pub struct EmbeddedBrainServer {
    pub endpoint: BrainEndpoint,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl EmbeddedBrainServer {
    pub fn start(cfg: &UrnavConfig) -> Result<Self, String> {
        let ip: IpAddr = cfg
            .automation
            .ws_host
            .parse()
            .unwrap_or_else(|_| "127.0.0.1".parse().expect("valid loopback"));
        let preferred = SocketAddr::new(ip, cfg.automation.ws_port);
        let max_fallback = if cfg.automation.auto_port_fallback {
            cfg.automation.port_fallback_range
        } else {
            0
        };

        let (addr, moved_notice) = match owner::place(preferred, max_fallback, false)? {
            Place::Start { addr, moved } => (addr, moved),
            Place::Use(addr) => (addr, None),
        };

        let listener = TcpListener::bind(addr)
            .map_err(|e| format!("failed to bind embedded brain on {addr}: {e}"))?;
        let bound_addr = listener
            .local_addr()
            .map_err(|e| format!("failed to inspect bound addr: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("failed to configure listener: {e}"))?;

        let owner_token = owner::generate_token();
        let ws_url = format!("ws://{bound_addr}{SESSION_PATH}");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = stop.clone();
        let cfg_clone = cfg.clone();
        let token_clone = owner_token.clone();

        let handle = thread::Builder::new()
            .name("urnav-brain-ws".into())
            .spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let cfg_conn = cfg_clone.clone();
                            let tok_conn = token_clone.clone();
                            let stop_conn = stop_flag.clone();
                            let _ = thread::Builder::new()
                                .name("urnav-brain-conn".into())
                                .spawn(move || {
                                    let _ = handle_connection(stream, cfg_conn, tok_conn, stop_conn);
                                });
                        }
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to spawn embedded brain thread: {e}"))?;

        Ok(Self {
            endpoint: BrainEndpoint {
                addr: bound_addr,
                ws_url,
                moved_notice,
                owner_token,
            },
            stop,
            handle: Some(handle),
        })
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for EmbeddedBrainServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn now_ts() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn send_envelope(
    stream: &mut TcpStream,
    kind: &str,
    session: Option<&str>,
    seq: &mut u64,
    data: Value,
) -> Result<(), String> {
    *seq += 1;
    let env = Envelope {
        kind: kind.to_string(),
        id: Some(format!("srv_{:08x}", *seq)),
        session: session.map(str::to_string),
        ts: now_ts(),
        data,
    };
    let text = serde_json::to_string(&env).map_err(|e| e.to_string())?;
    write_frame(stream, &WsFrame::Text(text), false).map_err(|e| e.to_string())
}

fn handle_connection(
    mut stream: TcpStream,
    cfg: UrnavConfig,
    owner_token: String,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));

    let path = server_handshake(&mut stream)?;
    if path == PROBE_PATH {
        let _ = write_frame(
            &mut stream,
            &WsFrame::Close {
                code: CLOSE_POLICY,
                reason: "urnav-freefall-probe".into(),
            },
            false,
        );
        return Ok(());
    }
    if path != SESSION_PATH {
        let _ = write_frame(
            &mut stream,
            &WsFrame::Close {
                code: CLOSE_POLICY,
                reason: "invalid session path".into(),
            },
            false,
        );
        return Ok(());
    }

    let mut seq = 0u64;
    let mut session_id = String::from("sess_urnav_01");
    let mut current_mode = cfg.automation.default_mode;
    let mut pending_confirm: Option<(String, WireCommand, Option<ToolCall>)> = None;
    let platform = if cfg!(target_os = "windows") {
        GatePlatform::Windows
    } else if cfg!(target_os = "linux") {
        GatePlatform::Linux
    } else {
        GatePlatform::Macos
    };
    let rules = Rules::new(platform);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let router = DualBrainRouter::from_urnav_config(&cfg);

    while !stop.load(Ordering::Relaxed) {
        let frame = match read_frame(&mut stream) {
            Ok(f) => f,
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => continue,
            Err(_) => break,
        };
        match frame {
            WsFrame::Ping(p) => {
                let _ = write_frame(&mut stream, &WsFrame::Pong(p), false);
            }
            WsFrame::Close { .. } => break,
            WsFrame::Binary(_) => {
                // Binary media frame accepted (screen JPEG / audio PCM16)
            }
            WsFrame::Pong(_) => {}
            WsFrame::Text(text) => {
                let Ok(env) = serde_json::from_str::<Envelope>(&text) else {
                    continue;
                };
                match env.kind.as_str() {
                    ev::SESSION_CREATE => {
                        let Ok(create) = serde_json::from_value::<SessionCreate>(env.data) else {
                            continue;
                        };
                        current_mode = create.mode;
                        session_id = format!("sess_{:08x}", std::process::id());
                        let proof = if let Some(ref nonce) = create.owner_nonce {
                            if let Some(ref app_proof) = create.owner_proof {
                                let expected = owner::prove(&owner_token, Role::App, nonce);
                                if !owner::matches(app_proof, &expected) {
                                    let _ = write_frame(
                                        &mut stream,
                                        &WsFrame::Close {
                                            code: CLOSE_POLICY,
                                            reason: "serves only the app that started it".into(),
                                        },
                                        false,
                                    );
                                    return Ok(());
                                }
                            }
                            Some(owner::prove(&owner_token, Role::Brain, nonce))
                        } else {
                            None
                        };
                        let created = SessionCreated {
                            session: session_id.clone(),
                            brain: "urnav-jarvis-v2".into(),
                            provider: Some(cfg.brain.ollama_model.clone()),
                            decider: None,
                            missing_key_env: None,
                            stt: Some("local".into()),
                            voice_local: Some(true),
                            owner_proof: proof,
                        };
                        send_envelope(
                            &mut stream,
                            ev::SESSION_CREATED,
                            Some(&session_id),
                            &mut seq,
                            serde_json::to_value(created).unwrap_or(json!({})),
                        )?;
                    }
                    ev::INPUT_TEXT_APPEND => {
                        let Ok(inp) = serde_json::from_value::<InputTextAppend>(env.data) else {
                            continue;
                        };
                        let label = LabelUpdated {
                            label: "Thinking".into(),
                            detail: Some(inp.text.clone()),
                        };
                        send_envelope(
                            &mut stream,
                            ev::LABEL_UPDATED,
                            Some(&session_id),
                            &mut seq,
                            serde_json::to_value(label).unwrap_or(json!({})),
                        )?;

                        // Check safety gate first for command-like text
                        let gate_cmd = GateCommand {
                            verb: "type".into(),
                            text: Some(inp.text.clone()),
                            keys: None,
                            key: None,
                            modifier: None,
                        };
                        let verdict = rules.rule_check(&gate_cmd, &[]);
                        let cmd = WireCommand {
                            cmd_id: format!("cmd_{:04}", seq + 1),
                            line: format!("type {:?}", inp.text),
                            seq: Some(seq as u32),
                            frame_seq: None,
                            mode: Some(current_mode),
                            target: None,
                            element: None,
                            confirmed: Some(false),
                        };

                        match verdict {
                            Some(v) if v.action == Action::Deny => {
                                let say = Say {
                                    text: format!(
                                        "Blocked by Freefall safety gate: {}",
                                        v.reason
                                    ),
                                };
                                send_envelope(
                                    &mut stream,
                                    ev::SAY,
                                    Some(&session_id),
                                    &mut seq,
                                    serde_json::to_value(say).unwrap_or(json!({})),
                                )?;
                            }
                            Some(v) if v.action == Action::Confirm => {
                                let confirm_id = format!("cfm_{:04}", seq + 1);
                                let req = ConfirmRequest {
                                    confirm_id: confirm_id.clone(),
                                    cmd_id: Some(cmd.cmd_id.clone()),
                                    summary: v.reason,
                                    countdown_s: 30.0,
                                };
                                pending_confirm = Some((confirm_id, cmd, None));
                                send_envelope(
                                    &mut stream,
                                    ev::CONFIRM_REQUEST,
                                    Some(&session_id),
                                    &mut seq,
                                    serde_json::to_value(req).unwrap_or(json!({})),
                                )?;
                            }
                            _ => {
                                if current_mode == Mode::DryRun || cfg.automation.execution_mode == ExecutionMode::DryRun {
                                    let cmds = Commands {
                                        frame_seq: None,
                                        cmds: vec![cmd],
                                    };
                                    send_envelope(
                                        &mut stream,
                                        ev::COMMANDS,
                                        Some(&session_id),
                                        &mut seq,
                                        serde_json::to_value(cmds).unwrap_or(json!({})),
                                    )?;
                                }
                                let reply_text = match rt.block_on(router.ask(&inp.text)) {
                                    Ok(r) => {
                                        let mut out = format!("[{}] {}", r.provider_label, r.text);
                                        for call in r.tool_calls {
                                            match evaluate_consent(cfg.automation.consent_mode, &call) {
                                                ConsentDecision::AllowAuto => {
                                                    if cfg.automation.execution_mode == ExecutionMode::Live && current_mode != Mode::DryRun {
                                                        match execute_tool(&call, cfg.automation.own_window_exclusion) {
                                                            Ok(res) => out.push_str(&format!("\nExecuted: {res}")),
                                                            Err(err) => out.push_str(&format!("\nTool error: {err}")),
                                                        }
                                                    } else {
                                                        out.push_str(&format!("\nDry-run tool: {}", call.preview()));
                                                    }
                                                }
                                                ConsentDecision::PromptUser(reason) => {
                                                    let confirm_id = format!("cfm_{:04}", seq + 1);
                                                    let tcmd = WireCommand {
                                                        cmd_id: format!("cmd_{:04}", seq + 1),
                                                        line: call.preview(),
                                                        seq: Some(seq as u32),
                                                        frame_seq: None,
                                                        mode: Some(current_mode),
                                                        target: None,
                                                        element: None,
                                                        confirmed: Some(false),
                                                    };
                                                    let req = ConfirmRequest {
                                                        confirm_id: confirm_id.clone(),
                                                        cmd_id: Some(tcmd.cmd_id.clone()),
                                                        summary: reason,
                                                        countdown_s: 30.0,
                                                    };
                                                    pending_confirm = Some((confirm_id, tcmd, Some(call)));
                                                    send_envelope(
                                                        &mut stream,
                                                        ev::CONFIRM_REQUEST,
                                                        Some(&session_id),
                                                        &mut seq,
                                                        serde_json::to_value(req).unwrap_or(json!({})),
                                                    )?;
                                                }
                                                ConsentDecision::DenyHard(reason) => {
                                                    out.push_str(&format!("\nBlocked: {reason}"));
                                                }
                                            }
                                        }
                                        out
                                    }
                                    Err(e) => format!("Brain unavailable ({current_mode:?}). {e}"),
                                };
                                send_envelope(
                                    &mut stream,
                                    ev::SAY,
                                    Some(&session_id),
                                    &mut seq,
                                    serde_json::to_value(Say { text: reply_text })
                                        .unwrap_or(json!({})),
                                )?;
                            }
                        }

                        send_envelope(
                            &mut stream,
                            ev::LABEL_UPDATED,
                            Some(&session_id),
                            &mut seq,
                            serde_json::to_value(LabelUpdated {
                                label: "Idle".into(),
                                detail: None,
                            })
                            .unwrap_or(json!({})),
                        )?;
                    }
                    ev::CONFIRM_REPLY => {
                        let Ok(reply) = serde_json::from_value::<ConfirmReply>(env.data) else {
                            continue;
                        };
                        if let Some((cid, mut cmd, maybe_tool)) = pending_confirm.take()
                            && cid == reply.confirm_id
                        {
                            if reply.approved {
                                cmd.confirmed = Some(true);
                                send_envelope(
                                    &mut stream,
                                    ev::COMMANDS,
                                    Some(&session_id),
                                    &mut seq,
                                    serde_json::to_value(Commands {
                                        frame_seq: None,
                                        cmds: vec![cmd],
                                    })
                                    .unwrap_or(json!({})),
                                )?;
                                let text = if let Some(call) = maybe_tool {
                                    if cfg.automation.execution_mode == ExecutionMode::Live && current_mode != Mode::DryRun {
                                        match execute_tool(&call, cfg.automation.own_window_exclusion) {
                                            Ok(res) => format!("Approved and executed: {res}"),
                                            Err(err) => format!("Approved but failed: {err}"),
                                        }
                                    } else {
                                        format!("Approved (dry-run): {}", call.preview())
                                    }
                                } else {
                                    "Approved and dispatched through safety gate.".into()
                                };
                                send_envelope(
                                    &mut stream,
                                    ev::SAY,
                                    Some(&session_id),
                                    &mut seq,
                                    serde_json::to_value(Say { text })
                                        .unwrap_or(json!({})),
                                )?;
                            } else {
                                send_envelope(
                                    &mut stream,
                                    ev::SAY,
                                    Some(&session_id),
                                    &mut seq,
                                    serde_json::to_value(Say {
                                        text: "Denied by user. No action posted.".into(),
                                    })
                                    .unwrap_or(json!({})),
                                )?;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Incoming, Transport, WsTransport};
    use urnav_protocol::{DEFAULT_BRAIN_URL, DisplayInfo};

    #[test]
    fn embedded_server_probes_authenticates_and_gates_dangerous_text() {
        let mut cfg = UrnavConfig::default();
        cfg.automation.ws_port = 0; // ephemeral free port
        let mut srv = EmbeddedBrainServer::start(&cfg).unwrap();
        let endpoint = srv.endpoint.clone();
        assert_eq!(
            owner::probe_listener(endpoint.addr),
            owner::Listener::Freefall
        );

        let mut tx = WsTransport::connect(&endpoint.ws_url).unwrap();
        let nonce = owner::random_hex().unwrap();
        let create = SessionCreate {
            client: "urnav-ui/2.0".into(),
            displays: vec![DisplayInfo {
                id: 1,
                width_pt: 1280.0,
                height_pt: 800.0,
                scale: 1.0,
                origin: [0.0, 0.0],
            }],
            modes: vec![Mode::DryRun],
            mode: Mode::DryRun,
            input_backend: "fake".into(),
            target_app: None,
            capabilities: vec!["ax.query".into()],
            drive_consent: Some(false),
            platform: Some("linux".into()),
            owner_nonce: Some(nonce.clone()),
            owner_proof: Some(owner::prove(&endpoint.owner_token, Role::App, &nonce)),
        };
        let env = Envelope {
            kind: ev::SESSION_CREATE.into(),
            id: Some("c1".into()),
            session: None,
            ts: 1.0,
            data: serde_json::to_value(create).unwrap(),
        };
        tx.send_text(serde_json::to_string(&env).unwrap()).unwrap();
        let Some(Incoming::Text(raw)) = tx.recv(Duration::from_secs(2)).unwrap() else {
            panic!("expected session.created");
        };
        let created_env: Envelope = serde_json::from_str(&raw).unwrap();
        assert_eq!(created_env.kind, ev::SESSION_CREATED);
        let created: SessionCreated = serde_json::from_value(created_env.data).unwrap();
        assert_eq!(
            created.owner_proof.as_deref(),
            Some(owner::prove(&endpoint.owner_token, Role::Brain, &nonce).as_str())
        );

        // Send a dangerous command — gate must block it
        let dangerous = Envelope {
            kind: ev::INPUT_TEXT_APPEND.into(),
            id: Some("c2".into()),
            session: Some(created.session),
            ts: 2.0,
            data: serde_json::to_value(InputTextAppend {
                text: "sudo rm -rf /".into(),
                replay: None,
                routine_only: None,
                spoken: None,
            })
            .unwrap(),
        };
        tx.send_text(serde_json::to_string(&dangerous).unwrap()).unwrap();
        let mut saw_block = false;
        for _ in 0..4 {
            if let Ok(Some(Incoming::Text(msg))) = tx.recv(Duration::from_secs(2))
                && msg.contains("Blocked by Freefall safety gate")
            {
                saw_block = true;
                break;
            }
        }
        assert!(saw_block, "expected safety gate block on sudo rm -rf /");
        let _ = DEFAULT_BRAIN_URL;
        srv.shutdown();
    }
}
