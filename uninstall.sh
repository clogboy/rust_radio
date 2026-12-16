
#!/usr/bin/env bash
set -Eeuo pipefail

APP_NAME="cyberradio"
BIN_NAME="cyberradio"
SERVICE_NAME="cyberradio.service"

INSTALL_DIR="${HOME}/.local/bin"
SERVICE_DIR="${HOME}/.config/systemd/user"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/cyberradio"

PURGE=false

if [[ "${1:-}" == "--purge" ]]; then
    PURGE=true
elif [[ $# -gt 0 ]]; then
    echo "Usage: $0 [--purge]"
    exit 1
fi

echo "Uninstalling ${APP_NAME}..."

# Stop and disable service
if command -v systemctl >/dev/null 2>&1; then
    systemctl --user disable --now "$SERVICE_NAME" 2>/dev/null || true
fi

# Remove service definition
rm -f "${SERVICE_DIR}/${SERVICE_NAME}"

# Remove binary
rm -f "${INSTALL_DIR}/${BIN_NAME}"

# Reload systemd
if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload 2>/dev/null || true
    systemctl --user reset-failed "$SERVICE_NAME" 2>/dev/null || true
fi

# Optionally remove user data
if [[ "$PURGE" == true ]]; then
    rm -rf -- "$DATA_DIR"
    echo "User data removed."
else
    echo "User data preserved at: ${DATA_DIR}"
    echo "Use --purge to remove it."
fi

echo
echo "CyberRadio uninstalled."
