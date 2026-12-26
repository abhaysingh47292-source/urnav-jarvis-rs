#!/usr/bin/env bash
set -euo pipefail

PURGE=0
for arg in "$@"; do
  case "$arg" in
    --purge) PURGE=1 ;;
    -h|--help)
      echo "Usage: $0 [--purge]"
      echo "  --purge  Also remove ~/.config/urnav-jarvis/ (config.toml & .env)"
      exit 0
      ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

pkill -x urnav-ui 2>/dev/null || true

if command -v systemctl >/dev/null 2>&1; then
  systemctl --user disable --now urnav-jarvis.service >/dev/null 2>&1 || true
fi

DESKTOP_DIR="$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")"

rm -f \
  "$HOME/.local/bin/urnav-ui" \
  "$HOME/.local/bin/urnav-config" \
  "$HOME/.local/bin/urnav-jarvis" \
  "$HOME/.local/share/applications/urnav-jarvis.desktop" \
  "$HOME/.local/share/applications/urnav-config.desktop" \
  "$HOME/.local/share/icons/hicolor/scalable/apps/urnav-jarvis.svg" \
  "$HOME/.config/autostart/urnav-jarvis.desktop" \
  "$HOME/.config/systemd/user/urnav-jarvis.service" \
  "$DESKTOP_DIR/Urnav Jarvis.desktop"

if command -v systemctl >/dev/null 2>&1; then
  systemctl --user daemon-reload >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

if [[ "$PURGE" -eq 1 ]]; then
  rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/urnav-jarvis" "$HOME/.local/state/urnav-jarvis"
  echo "Removed Urnav Jarvis and purged config/logs."
else
  echo "Removed Urnav Jarvis (preserved ${XDG_CONFIG_HOME:-$HOME/.config}/urnav-jarvis)."
fi
