#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
USE_SYSTEMD=0
DO_BUILD=0

for arg in "$@"; do
  case "$arg" in
    --systemd) USE_SYSTEMD=1 ;;
    --build)   DO_BUILD=1 ;;
    -h|--help)
      echo "Usage: $0 [--systemd] [--build]"
      echo "  --systemd  Use a systemd --user service instead of XDG autostart"
      echo "  --build    Force rebuilding release binaries before installing"
      exit 0
      ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

UI_SRC="$REPO_ROOT/target/release/urnav-ui"
CFG_SRC="$REPO_ROOT/target/release/urnav-config"
ICON_SRC="$REPO_ROOT/packaging/linux/urnav-jarvis.svg"

if [[ "$DO_BUILD" -eq 1 || ! -x "$UI_SRC" || ! -x "$CFG_SRC" ]]; then
  echo "Building release binaries (urnav-ui, urnav-config)..."
  (cd "$REPO_ROOT" && cargo build --release --package urnav-ui --package urnav-config)
fi

BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
AUTOSTART_DIR="$HOME/.config/autostart"
SYSTEMD_DIR="$HOME/.config/systemd/user"
STATE_DIR="$HOME/.local/state/urnav-jarvis"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/urnav-jarvis"
DESKTOP_DIR="$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$AUTOSTART_DIR" "$STATE_DIR" "$CONFIG_DIR"

# Install binaries atomically (so replacing a running binary never hits ETXTBSY)
install -m 0755 "$UI_SRC" "$BIN_DIR/urnav-ui.new" && mv -f "$BIN_DIR/urnav-ui.new" "$BIN_DIR/urnav-ui"
install -m 0755 "$CFG_SRC" "$BIN_DIR/urnav-config.new" && mv -f "$BIN_DIR/urnav-config.new" "$BIN_DIR/urnav-config"

# Install detached launcher helper with persistent log output
cat > "$BIN_DIR/urnav-jarvis" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
LOG_DIR="$HOME/.local/state/urnav-jarvis"
mkdir -p "$LOG_DIR"
if [[ "${1:-}" == "--autostart" ]]; then
  shift
  sleep 1.5
fi
exec "$HOME/.local/bin/urnav-ui" "$@" >> "$LOG_DIR/urnav.log" 2>&1
EOF
chmod 0755 "$BIN_DIR/urnav-jarvis"

# Copy repo .env securely (mode 0600) only if config-dir .env does not already exist
if [[ -f "$REPO_ROOT/.env" && ! -f "$CONFIG_DIR/.env" ]]; then
  install -m 0600 "$REPO_ROOT/.env" "$CONFIG_DIR/.env"
  echo "Copied .env to $CONFIG_DIR/.env (mode 0600)"
fi
chmod 0700 "$CONFIG_DIR" 2>/dev/null || true
[[ -f "$CONFIG_DIR/config.toml" ]] && chmod 0600 "$CONFIG_DIR/config.toml" || true
[[ -f "$CONFIG_DIR/.env" ]] && chmod 0600 "$CONFIG_DIR/.env" || true

# Install scalable SVG icon
install -m 0644 "$ICON_SRC" "$ICON_DIR/urnav-jarvis.svg"
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

# Install app-menu .desktop entries using absolute paths
cat > "$APP_DIR/urnav-jarvis.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Urnav Jarvis
GenericName=Desktop AI Copilot
Comment=Pure-Rust Dynamic Island desktop agent powered by the Freefall safety engine
Exec=$BIN_DIR/urnav-ui
Icon=urnav-jarvis
Terminal=false
Categories=Utility;
StartupWMClass=urnav-jarvis
StartupNotify=false
Keywords=ai;copilot;assistant;dynamic island;automation;
Actions=Settings;Restart;Quit;

[Desktop Action Settings]
Name=Open Settings
Exec=$BIN_DIR/urnav-config

[Desktop Action Restart]
Name=Restart Urnav Jarvis
Exec=$BIN_DIR/urnav-ui --replace

[Desktop Action Quit]
Name=Quit Urnav Jarvis
Exec=pkill -x urnav-ui
EOF
chmod 0755 "$APP_DIR/urnav-jarvis.desktop"

cat > "$APP_DIR/urnav-config.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Urnav Jarvis Settings
GenericName=Urnav Jarvis Configuration
Comment=Configure brain providers, Liquid Glass theme, motion, and safety rules
Exec=$BIN_DIR/urnav-config
Icon=urnav-jarvis
Terminal=false
Categories=Settings;
StartupWMClass=urnav-config
StartupNotify=false
Keywords=urnav;jarvis;settings;config;ai;
EOF
chmod 0755 "$APP_DIR/urnav-config.desktop"

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$APP_DIR/urnav-jarvis.desktop"
  desktop-file-validate "$APP_DIR/urnav-config.desktop"
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

# Create clean Desktop shortcut
if [[ -d "$DESKTOP_DIR" ]]; then
  DESKTOP_FILE="$DESKTOP_DIR/Urnav Jarvis.desktop"
  install -m 0755 "$APP_DIR/urnav-jarvis.desktop" "$DESKTOP_FILE"
  if command -v gio >/dev/null 2>&1; then
    gio set "$DESKTOP_FILE" metadata::trusted true >/dev/null 2>&1 || true
  fi
  echo "Created Desktop shortcut: $DESKTOP_FILE"
fi

# Configure exactly ONE autostart mechanism (never both)
if [[ "$USE_SYSTEMD" -eq 1 ]]; then
  rm -f "$AUTOSTART_DIR/urnav-jarvis.desktop"
  mkdir -p "$SYSTEMD_DIR"
  cat > "$SYSTEMD_DIR/urnav-jarvis.service" <<EOF
[Unit]
Description=Urnav Jarvis Dynamic Island Desktop Agent
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=simple
ExecStart=$BIN_DIR/urnav-ui
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target
EOF
  systemctl --user daemon-reload
  systemctl --user enable urnav-jarvis.service
  echo "Enabled systemd --user autostart: $SYSTEMD_DIR/urnav-jarvis.service"
else
  if command -v systemctl >/dev/null 2>&1 && systemctl --user is-enabled urnav-jarvis.service >/dev/null 2>&1; then
    systemctl --user disable urnav-jarvis.service >/dev/null 2>&1 || true
  fi
  rm -f "$SYSTEMD_DIR/urnav-jarvis.service"
  cat > "$AUTOSTART_DIR/urnav-jarvis.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Urnav Jarvis
GenericName=Desktop AI Copilot
Comment=Auto-start Urnav Jarvis Dynamic Island at login
Exec=$BIN_DIR/urnav-jarvis --autostart
Icon=urnav-jarvis
Terminal=false
Hidden=false
NoDisplay=false
StartupWMClass=urnav-jarvis
X-GNOME-Autostart-enabled=true
X-KDE-autostart-after=panel
EOF
  chmod 0644 "$AUTOSTART_DIR/urnav-jarvis.desktop"
  if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$AUTOSTART_DIR/urnav-jarvis.desktop"
  fi
  echo "Enabled XDG autostart: $AUTOSTART_DIR/urnav-jarvis.desktop"
fi

# Apply compositor blur/glass rules if script exists
if [[ -x "$REPO_ROOT/scripts/setup-window-rules.sh" ]]; then
  "$REPO_ROOT/scripts/setup-window-rules.sh" || true
fi

# Friendly check for ydotoold (Wayland cursor/key injection)
if ! pgrep -x ydotoold >/dev/null 2>&1; then
  echo "Tip: ydotoold is not currently running (needed for Wayland cursor clicks/typing)."
fi

echo "Done! Installed Urnav Jarvis into $BIN_DIR"
