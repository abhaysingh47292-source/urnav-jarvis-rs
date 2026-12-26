# Urnav Jarvis v3.2

A lightweight, **pure-Rust**, dual-platform desktop AI agent for **Linux (Fedora / Wayland / X11)** and **Windows 11** combining:

1. **Freefall/Skyfall Automation Engine & Safety Core** — AT-SPI D-Bus / UIA accessibility trees, X11/Wayland Portal (+ optional PipeWire) & Windows.Graphics.Capture / GDI screen capture, own-window capture exclusion (`WDA_EXCLUDEFROMCAPTURE` on Windows, compositor layer exclusion on Linux), password-manager masking, mutual HMAC-SHA256 owner proof, automatic loopback port fallback (`8765..=8780`), verbatim safety-gate deny rules, and fail-closed consent gates.
2. **Atoll Liquid Glass UI & 120Hz Spring Motion System** — Analytical SDF `NotchShape` (concave top ears) and `DynamicIslandPillShape`, 6-layer WGSL Liquid Glass shader with **animated 2-color Edge Lighting**, native Linux `zwlr_layer_shell_v1` & Windows 11 DWM Acrylic/rounded-corner overlay (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `WM_NCHITTEST` & dynamic `WS_EX_TRANSPARENT` pass-through), dynamic 2-color wallpaper palette extractor, weather particle engine, and zero-stutter hover expand (`80ms`) / leave collapse (`180ms`).
3. **Urnav Dual-Brain Identity** — Cloud-first (**Groq / Gemini / OpenRouter / OpenAI / Anthropic / Custom**) + local **Ollama (`qwen2.5:1.5b`)** routing, closed-loop Vision Freefall agent, rotating-vinyl Music player (Linux **MPRIS** / Windows **SMTC** with real album cover thumbnails + Core Audio volume/mute), live system telemetry, `Alt+Space` global activation hotkey, and common-sense file/app tools.

## Architecture

```text
urnav-jarvis/
├── crates/urnav-protocol/          # Freefall v1 wire contract (C<->B envelopes & binary framing)
├── crates/urnav-core/              # Embedded WS brain, safety gate, dual-brain router, vision agent loop,
│                                   # intent bypass, Win32/Linux input injection, telemetry, file & web tools
├── crates/urnav-platform-linux/    # X11 (x11rb), Wayland Portal (zbus), AT-SPI D-Bus, optional PipeWire
├── crates/urnav-platform-windows/  # Pure cross-platform modules + #[cfg(windows)] SMTC, Core Audio,
│                                   # silent GDI capture, UIA, WGC/D3D11, SendInput, EnumWindows, hooks
├── crates/urnav-ui/                # Dynamic Island bar (wgpu + WGSL SDF glass + layer_shell / win32_overlay)
└── crates/urnav-config/            # Standalone companion settings app sharing config.toml (hot-reload)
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
# Build & run tests (requires Visual Studio Build Tools C++ workload + Rust stable MSVC)
cargo test --workspace --lib
cargo build --release -p urnav-ui -p urnav-config

# Install to %LOCALAPPDATA%\UrnavJarvis\bin, Start Menu + Desktop shortcuts & HKCU Run autostart
pwsh scripts/install-windows.ps1

# Or build the optional MSI installer (requires WiX v4+)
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
