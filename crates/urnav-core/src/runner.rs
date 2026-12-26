//! CLI / headless session runner adapted from Freefall's `clients/core/src/runner.rs`.
//! Supports `--fake`, `--mode dry-run|background|guide`, `--brain URL`, `--text`, `--private`,
//! `--seconds`, `--yes`, and `--show-password-managers`.

use std::time::{Duration, Instant};

use urnav_protocol::{DEFAULT_BRAIN_URL, Mode};

use crate::backend::Backends;
use crate::consent::Gate;
use crate::disclosure;
use crate::privacy::{CaptureScope, TargetBinding};
use crate::session::{Client, ClientConfig, UserMonitor};
use crate::transport::WsTransport;

pub const FAKE_TARGET: TargetBinding = TargetBinding {
    pid: 4242,
    start_time: 100,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    pub brain: String,
    pub fake: bool,
    pub mode: Mode,
    pub text: Option<String>,
    pub private: Option<String>,
    pub seconds: u64,
    pub yes: bool,
    pub show_password_managers: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            brain: DEFAULT_BRAIN_URL.to_string(),
            fake: false,
            mode: Mode::DryRun,
            text: None,
            private: None,
            seconds: 30,
            yes: false,
            show_password_managers: false,
        }
    }
}

pub const USAGE: &str = "Usage: urnav [--fake] [--brain URL] [--mode dry-run|background|guide] [--private APP] [--text TEXT] [--seconds N] [--yes]";

pub fn cli_args() -> Result<Args, i32> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|s| s == "--help" || s == "-h") {
        eprintln!("{USAGE}");
        return Err(0);
    }
    parse_args(&raw).map_err(|e| {
        eprintln!("urnav: {e}\n{USAGE}");
        2
    })
}

pub fn exit_code(result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("urnav: {e}");
            1
        }
    }
}

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--fake" => out.fake = true,
            "--yes" => out.yes = true,
            "--show-password-managers" => out.show_password_managers = true,
            "--brain" => {
                i += 1;
                out.brain = args.get(i).cloned().ok_or("--brain requires a URL")?;
            }
            "--text" => {
                i += 1;
                out.text = Some(args.get(i).cloned().ok_or("--text requires text")?);
            }
            "--private" => {
                i += 1;
                out.private = Some(args.get(i).cloned().ok_or("--private requires an app name")?);
            }
            "--seconds" => {
                i += 1;
                let s = args.get(i).ok_or("--seconds requires a number")?;
                out.seconds = s.parse().map_err(|_| format!("bad --seconds value: {s}"))?;
            }
            "--mode" => {
                i += 1;
                let m = args.get(i).ok_or("--mode requires a mode")?;
                let mode = Mode::parse(m).ok_or_else(|| format!("unknown mode: {m}"))?;
                if mode == Mode::Drive {
                    return Err(
                        "drive mode requires interactive UI consent; use dry-run, background, or guide"
                            .into(),
                    );
                }
                out.mode = mode;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    if out.mode == Mode::Background && out.private.is_none() {
        return Err("--mode background requires --private <app>".into());
    }
    Ok(out)
}

pub struct RunHooks {
    pub target: TargetBinding,
    pub user_events: UserMonitor,
    pub consent: Option<Gate>,
    pub owner_token: Option<String>,
}

impl RunHooks {
    pub fn fake() -> Self {
        Self {
            target: FAKE_TARGET,
            user_events: Box::new(Vec::new),
            consent: None,
            owner_token: None,
        }
    }
}

pub fn run_with_output(
    client_name: &str,
    args: &Args,
    backends: Backends,
    mut hooks: RunHooks,
    mut output: impl FnMut(String),
) -> Result<(), String> {
    let transport = WsTransport::connect(&args.brain)?;
    let scope = match &args.private {
        Some(name) => CaptureScope::Private {
            display: 1,
            binding: hooks.target,
            name: name.clone(),
        },
        None => CaptureScope::FullScreen { display: 1 },
    };
    let mut config = ClientConfig::new(client_name);
    config.mode = args.mode;
    config.scope = scope;
    config.hide_password_managers = !args.show_password_managers;
    config.owner_token = hooks.owner_token.take();
    let mut client = Client::new(config, transport, backends);
    client.set_user_monitor(hooks.user_events);
    let created = client.start(Duration::from_secs(5))?;
    output(format!(
        "connected: session={} brain={} mode={}",
        created.session,
        created.brain,
        args.mode.as_str()
    ));

    if let Some(gate) = hooks.consent.as_mut() {
        let mut names = disclosure::recipients(&created, &disclosure::env_base_url);
        if let Some(extra) = disclosure::brain_recipient(&args.brain) {
            names.push(extra);
        }
        gate.check(&names, &mut output)?;
    }

    let Some(text) = &args.text else {
        output("no --text supplied; connection check succeeded with no screen sent".into());
        return Ok(());
    };

    client.capture_once()?;
    client.send_text(text)?;

    let deadline = Instant::now() + Duration::from_secs(args.seconds.max(1));
    while Instant::now() < deadline && !client.stopped() {
        if let Some(ev) = client.pump(Duration::from_millis(100))? {
            output(format!("{ev:?}"));
        }
    }
    Ok(())
}
