# Urnav Jarvis v2 — Architecture

Pure Rust desktop AI agent combining the **Freefall v1 automation engine & safety core** with the **Atoll-style Liquid Glass Dynamic Island UI & spring-physics motion system**, targeting **Linux (Fedora / Wayland / X11)** and **Windows 11**.

## 1. Workspace Layout (6 Crates)

```text
urnav-jarvis/
├── Cargo.toml                      # resolver = "3", edition = "2024", release LTO/strip
├── ARCHITECTURE.md
├── DESIGN_SYSTEM.md                # Exact Atoll visual, geometry, glass & motion tokens
├── PRODUCT.md                      # Product brief & surface modes
├── DESIGN.md                       # Machine-readable YAML design tokens + rationale
├── crates/
│   ├── urnav-protocol/             # Freefall v1 wire contract (JSON envelopes, 19 C->B, 15 B->C, 13B binary media header)
│   ├── urnav-core/                 # Session engine, embedded WS brain server + auto port fallback, owner HMAC-SHA256 proof,
│   │   └── src/                    # consent gate, privacy/vault masking, element table, event planner,
│   │       ├── brain/              # pycompat, lines, gate (Freefall safety deny rules & key combos), router (Ollama/Gemini/OpenRouter)
│   │       ├── tools/              # Gated modular tools: system, files, clipboard, timer/focus, media, screen snip, gmail
│   │       └── voice/              # Push-to-talk audio capture, FFT spectrum feed, hotkey abstraction, STT/TTS hooks
│   ├── urnav-platform-linux/       # AT-SPI D-Bus (zbus), x11rb Composite/Damage/XTest/XInput2, Wayland Portal + optional PipeWire,
│   │                               # /proc PID+start-time binding, stopfile + SIGUSR1, pure-Rust jpeg-encoder
│   ├── urnav-platform-windows/     # Pure winlist/frame/hooks/keys/uia/background modules + #[cfg(windows)] win/ (UIA, WGC, D3D11,
│   │                               # SendInput, WIC JPEG, WH_KEYBOARD_LL/WH_MOUSE_LL, ProcessProbe)
│   ├── urnav-ui/                   # Dynamic Island Bar & Motion Engine (wgpu 24 + WGSL SDF glass shaders + egui 0.31)
│   │   └── src/                    # motion.rs, shapes.rs, glass.rs, renderer.rs, layer_shell.rs, views/*, snapshot.rs
│   └── urnav-config/               # Standalone lightweight Rust companion config app sharing config.toml (atomic write + hot reload)
├── packaging/
│   ├── linux/                      # build-appimage.sh, urnav-jarvis.desktop, urnav-jarvis.svg, AppRun
│   └── windows/                    # build-msi.ps1, urnav-jarvis.wxs
└── .github/workflows/ci.yml        # Linux (default + pipewire), Windows 11, clippy, unit tests
```

## 2. Source-to-Target Mapping

### Freefall (`freefall-main/clients/`) -> Urnav Jarvis v2
| Freefall Source | Urnav Target | Key Responsibilities Preserved |
| :--- | :--- | :--- |
| `clients/protocol/src/{lib,brain}.rs` | `crates/urnav-protocol/src/{lib,brain}.rs` | `SESSION_PATH = "/v1/session"`, `DEFAULT_BRAIN_URL = "ws://127.0.0.1:8765/v1/session"`, `Envelope`, `BrainEnvelope`, all 19 C->B & 15 B->C event constants & payload structs, `Mode` (`dry-run`/`background`/`drive`/`guide`), `PLATFORMS`, `platform_of`, `CAPABILITIES`. |
| `clients/core/src/media.rs` | `crates/urnav-core/src/media.rs` | 13-byte big-endian header (`>BdI`): `kind: u8`, `ts: f64`, `seq: u32`, payload (`ScreenFrame=1` JPEG, `AudioIn=2` PCM16 24kHz LE, `VoiceOut=3` PCM16 24kHz LE). |
| `clients/core/src/owner.rs` | `crates/urnav-core/src/owner.rs` | Pure-Rust SHA-256 + HMAC-SHA256 mutual proof (`"freefall owner app\n"` / `"freefall owner brain\n"`), CSPRNG 32-byte hex nonce via `getrandom`, constant-time compare, port probe (`/v1/freefall-probe` returning `CloseCode::Policy = 1008`) & automatic fallback across next 10 consecutive ports (`8766..=8775`). |
| `clients/core/src/transport.rs` | `crates/urnav-core/src/transport.rs` | Loopback-only enforcement (`ws://` on loopback IP, exact `/v1/session`, no `@` credentials), `TCP_NODELAY`, `SO_SNDTIMEO = 30s`, NO `SO_RCVTIMEO` (dedicated reader thread + bounded `sync_channel(64)`), `MemTransport` pair for deterministic tests. |
| `clients/core/src/{consent,disclosure}.rs` | `crates/urnav-core/src/{consent,disclosure}.rs` | Per-recipient-set consent persistence (`client-consent.json`, `0o700` dir on Unix), additive re-prompt on new recipient, local-only still requires first yes, UI consent capsule bridge (`Allow once` / `Always` / `Deny`) + terminal fallback, disclosure recipient mapping for Ollama/Gemini/OpenRouter/etc. |
| `clients/core/src/{privacy,safety,plan,typed,lines,backend,fakes,runner,session}.rs` | `crates/urnav-core/src/...` | `TargetBinding { pid, start_time }`, Private mode black-frame fail-closed cropping (`CROP_PADDING_PT = 8.0`), password-manager window black-out (11 apps + 3 title pairs), 150-element reading-order AX table with password masking, `EVENT_TAG = 0x05C7_D1FE`, Esc-twice 1.0s kill switch, `InputArbiter` takeover detection, `Held::let_go_events()`, `without_typed_text()`, `FakeCapture`/`FakeAccessibility`/`FakeInput`/`FakeProbe`. |
| `clients/brain/pycompat/` | `crates/urnav-core/src/brain/pycompat/` | Python Unicode char classes, regex syntax translator for `fancy-regex`, NFKC URL delimiter check, text normalization helpers. |
| `clients/brain/lines/` | `crates/urnav-core/src/brain/lines/` | Command line grammar (`click`, `double`, `drag`, `type`, `el_type`, `press`, `el_press`, `scroll`, `open`, `release`), draw lines, element tables, key aliases & event planning. |
| `clients/brain/gate/` | `crates/urnav-core/src/brain/gate/` | `Rules::text_rules()` & key-combo rules (`CONFIRM_COMBOS`, `CLOSE_COMBOS`, `SEND_COMBOS`, `WINDOWS_SYSTEM_COMBOS`), `DENY_TEXT`, `WINDOWS_DENY_TEXT`, `BACKTRACK_LIMIT = 50_000_000` (fails closed to `Deny`), continuation joining, invisible-mark stripping, Defender/agent-launch checks. |
| `clients/linux/src/*` | `crates/urnav-platform-linux/src/*` | `atspi`, `ax`, `display`, `frames`, `input`, `keysyms`, `monitor`, `pixels`, `portal`, `proc`, `restore`, `stopfile`, `target`, `windows`, plus `#[cfg(target_os = "linux")]` `atspi_dbus`, `portal_dbus`, `x11`, and optional `pipewire`. |
| `clients/windows/src/*` | `crates/urnav-platform-windows/src/*` | Pure `background`, `brain`, `frame`, `hooks`, `keys`, `uia`, `winlist`, plus `#[cfg(windows)] win/{mod,capture,ax,input,jpeg,monitor,probe}`. |

### Legacy Urnav (`urnav-jarvis-main/`) -> Urnav Jarvis v2 (ZERO Python UI)
| Extracted Concept | Implementation in Rust |
| :--- | :--- |
| Brand Identity | **Urnav** — calm, crisp executive desktop copilot. Zero emojis in status chrome; clean vector icons drawn procedurally. |
| Dual-Brain Routing | `BrainProvider` trait + `DualBrainRouter`: **Local Ollama** (`qwen2.5:1.5b` at `http://127.0.0.1:11434/api/generate`) + **Cloud Gemini** (`gemini-2.5-flash` / configurable model) + **OpenRouter** (`https://openrouter.ai/api/v1/chat/completions`). Supports `LocalFirst`, `CloudFirst`, `LocalOnly`, `CloudOnly` strategies with automatic failover and zero secret logging. |
| Global Hotkey | `Alt + Space` default (configurable in `config.toml`), plus `Esc` twice kill switch. |
| Voice & Audio Spectrum | Push-to-talk capture abstraction (16 kHz mono PCM16, compatible with Freefall `AudioIn` framing), real-time 24-band FFT spectrum feed driving Atoll's `MusicVisualizer` / listening waveform (with graceful synthetic idle pulse when no mic stream is active), optional ElevenLabs/local TTS hooks. |
| Modular Tools (Gated) | All executed through Freefall's `gate::Rules` + UI consent capsule: System Control (volume/brightness/lock/app launch), File Intelligence (5-section Markdown summaries saved to vault), Clipboard History, Timer & Focus, Media Status (MPRIS D-Bus on Linux / SMTC stub on Windows), Screen Assistant & Snip, Optional Gmail Briefing (env-configured IMAP/API or clean offline state — never fake hardcoded emails claiming to be live). |
| Theme Presets | **Obsidian Liquid Glass** (Atoll obsidian depth + crisp white rim + optional Solar Orange `#FF6B00` Urnav accent) & **Warm Cloud-Cream** (light frosted parchment glass + espresso ink + warm terracotta/orange accent). |

## 3. Runtime Process & IPC Topology

```text
┌──────────────────────────────────────────────────────────────────────┐
│                         urnav-ui (Dynamic Island)                    │
│  Wayland Layer-Shell (wlr) / X11 & Win11 (winit) + wgpu SDF Shaders  │
│  Motion Engine (120Hz springs, idle sleep) + Atoll Component Suite   │
└───────────┬──────────────────────────┬───────────────────────────────┘
            │ ws://127.0.0.1:<port>/v1/session (auto fallback 8765..8775)
            │ + in-process event channel for instant HUD updates
            ▼                          ▼
┌────────────────────────┐   ┌─────────────────────────────────────────┐
│  urnav-core            │   │  ~/.config/urnav-jarvis/config.toml     │
│  - Embedded WS Brain   │◄──┤  (%APPDATA%\urnav-jarvis\config.toml)   │
│  - Session + Consent   │   │  Atomic rename + mtime hot-reload       │
│  - Safety Gate + Rules │   └────────────────────▲────────────────────┘
│  - Dual-Brain Router   │                        │
│  - Modular Tool Bus    │   ┌────────────────────┴────────────────────┐
└───────────┬────────────┘   │  urnav-config (Standalone Companion)    │
            │ Backends trait │  Same Atoll Liquid Glass & Spring UI    │
     ┌──────┴──────────────┐ └─────────────────────────────────────────┘
     ▼                     ▼
urnav-platform-linux   urnav-platform-windows   (or --fake dry-run backend)
```

## 4. Safety, Privacy & Failure Guarantees
1. **Fail-Closed Consent**: No screen frame or sensitive action runs before user consent (`Allow once` / `Always` / `Deny` capsule in UI or `--yes` flag in headless CLI).
2. **Port Conflict Resilience**: Probes requested `ws_port` (default `8765`). If occupied by a non-Urnav process (e.g., an existing local Node server), automatically walks `ws_port+1 ..= ws_port+10` and emits a clear non-fatal notice.
3. **Zero Unhandled Panics**: Every WebSocket, HTTP, D-Bus, audio, capture, and config I/O error returns `Result<_, _>` and degrades cleanly to a readable status message in the island HUD.
4. **Idle Efficiency**: The `wgpu` surface only ticks frames while springs are unsettled, a live audio/timer/marquee/breathing animation is active, or an input/state event arrives — sleeping near 0% CPU when idle.
5. **Private Mode Isolation**: Password manager windows are blacked out; password fields never expose names or values; foreign process windows are rejected by `FrameGuard`.
