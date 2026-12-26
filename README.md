# Urnav Jarvis v3.2 (Rust)

A lightweight, **pure-Rust**, dual-platform desktop AI Dynamic Island for **Linux (Fedora / Wayland / X11)** and **Windows 11** — combining the **Freefall/Skyfall automation & safety engine**, **Atoll Liquid Glass UI** (120Hz spring motion + animated 2-color Edge Lighting), **rotating-vinyl Music Player** (real album art via MPRIS / SMTC), and **Play Any Music** instant YouTube playback.

![Urnav Jarvis v3.2 — Hero Preview](docs/media/urnav_hero.gif)

> **[Watch the full 1080p60 launch commercial (34.8s MP4)](docs/media/urnav_jarvis_commercial_16x9.mp4)**

---

## Screenshots & Features

### Home Hub (Emerald Glass)
![Urnav Jarvis Home Hub — Emerald Glass](docs/screenshots/home-emerald-glass.png)
*Command bar with Tier-0 0ms intent bypass + multi-provider AI brain (Gemini, Groq, OpenRouter, OpenAI, Anthropic, Ollama), live action feed, embedded music controller, and quick action pills (`LIVE`, `Snip`, `Voice`, `Mute`, `Lock`).*

### Rotating-Vinyl Music Player (Real Album Art + Play Any Music)
![Urnav Jarvis Rotating-Vinyl Music Player](docs/screenshots/music-vinyl-player.png)
*Circular UV-rotated album cover disc (`file://`, `https://`, `data:image/...;base64,...`) from Linux **MPRIS** or Windows 11 **SMTC**, Instagram-Stories outer progress ring, ambient color-extracted radial glow, 28-band reactive equalizer, scrubber, play/pause/next/prev transport, and Core Audio / PipeWire volume capsule.*

### Compact States (Dynamic Island Notch & Live Activity Pill)
| Collapsed Notch | Compact Live Activity Pill |
| :---: | :---: |
| ![Collapsed Notch](docs/screenshots/collapsed-notch.png) | ![Compact Live Pill](docs/screenshots/compact-live-pill.png) |
| *Zero-focus-steal top-center notch (`zwlr_layer_shell_v1` on Linux, `WS_EX_TOPMOST \| WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE` on Windows 11).* | *Compact live pill for background status, timers, and execution feedback with smooth hover expand (`80ms`) & leave collapse (`180ms`).* |

### Clock, Weather & Live System Telemetry
| Clock (Obsidian Violet) | Weather (Animated Particles) |
| :---: | :---: |
| ![Clock Tab](docs/screenshots/clock-obsidian-violet.png) | ![Weather Tab](docs/screenshots/weather-particles.png) |
| *Day-progress arc, crisp serif clock, daily focus quote, and 1-click 25m Focus timer.* | *Live weather conditions with animated rain/snow/cloud particles and hourly forecast cards.* |

### System Stats (Midnight Cyan)
![Live System Stats](docs/screenshots/stats-midnight-cyan.png)
*Real-time CPU/Memory/GPU radial gauges, 60s CPU history, dual Disk R/W & Network Down/Up graphs, and Top 3 processes (native `/proc` on Linux, native Win32 APIs on Windows 11).*

### Themes, Dynamic Wallpaper Palette & In-App Settings
| In-App Appearance & Edge Lighting | Warm Cloud-Cream Light Theme | Standalone `urnav-config` App |
| :---: | :---: | :---: |
| ![Settings Appearance](docs/screenshots/settings-appearance.png) | ![Warm Cloud-Cream Theme](docs/screenshots/home-warm-cream.png) | ![Standalone Settings App](docs/screenshots/standalone-config.png) |
| *5 themes, 4 accents, Notch/Pill toggle, Blur/Opacity/Rim/Radius/Speed controls, Edge Lighting, and automatic 2-color desktop wallpaper palette extraction.* | *Light translucent parchment pill aesthetic for bright desktops.* | *Dedicated Liquid Glass companion app sharing `config.toml` with atomic hot-reload.* |

---

## Play Any Music & Instant Media Commands

Type directly into Urnav's command bar (or press `Alt + Space` to open it):

| Command | Action |
| :--- | :--- |
| `play <song or artist>` | Resolves and immediately opens the first matching YouTube track (zero API key needed!) |
| `play <song> on youtube` / `play <song> on yt` | Direct YouTube playback |
| `open yt music` / `open youtube` / `open spotify web` | Jumps straight to the music web app |
| `play` / `pause` / `play pause` | Controls active MPRIS (Linux) or SMTC (Windows 11) session |
| `next` / `prev` | Skip to next or previous track |
| `volume 50` / `vol up` / `vol down` / `mute` | Adjusts real PipeWire/PulseAudio or Windows Core Audio volume |

---

## All Core Capabilities

1. **Freefall/Skyfall Automation Engine & Safety Core** — AT-SPI D-Bus / UIA accessibility trees, X11/Wayland Portal (+ optional PipeWire) & Windows.Graphics.Capture / silent GDI screen capture, own-window capture exclusion (`WDA_EXCLUDEFROMCAPTURE` on Windows, compositor layer exclusion on Linux), password-manager masking, mutual HMAC-SHA256 owner proof, automatic loopback port fallback (`8765..=8780`), verbatim safety-gate deny rules, and fail-closed consent gates.
2. **Atoll Liquid Glass UI & 120Hz Spring Motion System** — Analytical SDF `NotchShape` (concave top ears) and `DynamicIslandPillShape`, 6-layer WGSL Liquid Glass shader with **animated 2-color Edge Lighting**, native Linux `zwlr_layer_shell_v1` & Windows 11 DWM Acrylic/rounded-corner overlay (`WM_NCHITTEST` + dynamic `WS_EX_TRANSPARENT` pass-through), and dynamic 2-color wallpaper palette extractor.
3. **Urnav Dual-Brain Identity** — Cloud-first (**Groq / Gemini / OpenRouter / OpenAI / Anthropic / Custom**) + local **Ollama (`qwen2.5:1.5b`)** routing, closed-loop Vision Freefall agent, tab/window hotkeys (`close tab`, `new tab`, `reopen tab`, `next tab`, `previous tab`, `reload`, `go back`, `go forward`, `close window`), common-sense file/app search (`search_files`, `list_dir`, `open_path`, `copy_file`, `send_whatsapp`), and global `Alt+Space` hotkey.

## Architecture

```text
urnav-jarvis-rs/
├── crates/urnav-protocol/          # Freefall v1 wire contract (C<->B envelopes & binary framing)
├── crates/urnav-core/              # Embedded WS brain, safety gate, dual-brain router, vision agent loop,
│                                   # intent bypass, Win32/Linux input injection, telemetry, file & web tools
├── crates/urnav-platform-linux/    # X11 (x11rb), Wayland Portal (zbus), AT-SPI D-Bus, optional PipeWire
├── crates/urnav-platform-windows/  # Pure cross-platform modules + #[cfg(windows)] SMTC, Core Audio,
│                                   # silent GDI capture, UIA, WGC/D3D11, SendInput, EnumWindows, hooks
├── crates/urnav-ui/                # Dynamic Island bar (wgpu + WGSL SDF glass + layer_shell / win32_overlay)
├── crates/urnav-config/            # Standalone companion settings app sharing config.toml (hot-reload)
└── docs/screenshots/               # Showcase screenshots rendered by `urnav-ui --snapshot-dir`
```

## Installation & Quickstart

### Linux (Fedora / Ubuntu / Arch)

```bash
# Install dev deps on Fedora
sudo dnf install wayland-devel libX11-devel libxcb-devel libxkbcommon-devel fontconfig-devel pipewire-devel clang pkgconf-pkg-config

# Build & run tests
cargo test --workspace --lib
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p urnav-ui -p urnav-config

# Install binaries, desktop shortcuts, icon, autostart & KWin/Hyprland rules
./scripts/install-linux.sh

# Or launch directly
./target/release/urnav-ui
./target/release/urnav-config
```

Uninstall cleanly with `./scripts/uninstall-linux.sh` (add `--purge` to remove `~/.config/urnav-jarvis/config.toml`).

### Windows 11 (x86_64)

```powershell
# One-command setup: builds release binaries (if missing), stops any running urnav-ui,
# installs to %LOCALAPPDATA%\UrnavJarvis\bin, creates Start Menu + Desktop shortcuts,
# registers HKCU Run autostart, and launches urnav-ui.exe silently
pwsh scripts/install-windows.ps1

# Pass -Build to force a fresh release rebuild
pwsh scripts/install-windows.ps1 -Build

# Optional: run tests or build the MSI installer (requires WiX v4+)
cargo test --workspace --lib
pwsh packaging/windows/build-msi.ps1
```

Uninstall cleanly with `pwsh scripts/uninstall-windows.ps1` (add `-Purge` to remove `%APPDATA%\urnav-jarvis\config.toml`).

> **Cross-checking Windows from Linux:** install `mingw64-gcc` (`sudo dnf install mingw64-gcc`) and run `cargo check --workspace --target x86_64-pc-windows-gnu`. GitHub Actions (`.github/workflows/release.yml`) builds and tests both native `ubuntu-latest` and `windows-latest` targets automatically.

## `.env` & Shared Configuration

Copy `.env.example` to `.env` (never commit `.env` or `config.toml`):

```bash
cp .env.example .env
```

Supported API key environment variables (auto-detected in priority order `config.toml` > `.env` > OS env):
- `GROQ_API_KEY` (`gsk_...`)
- `GEMINI_API_KEY` (`AIza...` / `AQ....`)
- `OPENROUTER_API_KEY` (`sk-or-...`)
- `OPENAI_API_KEY` (`sk-...`)
- `ANTHROPIC_API_KEY` (`sk-ant-...`)

Shared configuration path:
- **Linux:** `~/.config/urnav-jarvis/config.toml`
- **Windows 11:** `%APPDATA%\urnav-jarvis\config.toml`

## Keybindings & Safety Controls

| Shortcut | Action |
| :--- | :--- |
| `Alt + Space` | Toggle / focus Dynamic Island command hub |
| `Esc` twice (within 1.0s) | Immediate kill switch across automation modes |
| `Enter` | Submit command (runs through Tier-0 bypass or Freefall safety gate) |

## Docs

- [`ARCHITECTURE.md`](ARCHITECTURE.md)
- [`DESIGN_SYSTEM.md`](DESIGN_SYSTEM.md)
- [`DESIGN.md`](DESIGN.md)
- [`PRODUCT.md`](PRODUCT.md)
