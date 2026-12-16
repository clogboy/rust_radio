
#!/usr/bin/env bash


#!/usr/bin/env bash
set -euo pipefail

echo "CyberRadio: controleren van build dependencies..."

missing=0

# Benodigde programma's
for cmd in cargo rustc pkg-config; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "[ONTBREEKT] Programma: $cmd"
        missing=1
    fi
done

# Benodigde native libraries via pkg-config
packages=(
    fontconfig
    gstreamer-1.0
    gstreamer-base-1.0
)

if command -v pkg-config >/dev/null 2>&1; then
    for package in "${packages[@]}"; do
        if pkg-config --exists "$package"; then
            version=$(pkg-config --modversion "$package")
            echo "[OK] $package ($version)"
        else
            echo "[ONTBREEKT] Bibliotheek: $package"
            missing=1
        fi
    done
fi

if [[ "$missing" -ne 0 ]]; then
    echo
    echo "Build afgebroken: ontbrekende dependencies."
    exit 1
fi

echo
echo "Alle gecontroleerde dependencies zijn aanwezig."

set -Eeuo pipefail

APP_NAME="cyberradio"
BIN_NAME="cyberradio"
SERVICE_NAME="cyberradio.service"

INSTALL_DIR="${HOME}/.local/bin"
SERVICE_DIR="${HOME}/.config/systemd/user"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/cyberradio"

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
BINARY_SOURCE="${SCRIPT_DIR}/target/release/${BIN_NAME}"

echo "Installing ${APP_NAME}..."

# Basic checks
for cmd in cargo systemctl install; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Error: required command not found: $cmd" >&2
        exit 1
    fi
done

if ! systemctl --user show-environment >/dev/null 2>&1; then
    echo "Error: no active systemd user manager found." >&2
    exit 1
fi

# Build application
echo "Building release binary..."
cd "$SCRIPT_DIR"
cargo build --release --bin "$BIN_NAME"

if [[ ! -f "$BINARY_SOURCE" ]]; then
    echo "Error: binary not found: $BINARY_SOURCE" >&2
    exit 1
fi

# Install binary
mkdir -p "$INSTALL_DIR"
install -m 755 "$BINARY_SOURCE" "${INSTALL_DIR}/${BIN_NAME}"

# Create data directory
mkdir -p "$DATA_DIR"

# Install systemd user service
mkdir -p "$SERVICE_DIR"

cat > "${SERVICE_DIR}/${SERVICE_NAME}" <<EOF
[Unit]
Description=CyberRadio background service
After=default.target

[Service]
Type=simple
ExecStart=${INSTALL_DIR}/${BIN_NAME} daemon
Restart=on-failure
RestartSec=3
WorkingDirectory=%h
RuntimeDirectory=cyberradio
RuntimeDirectoryMode=0700
Environment=CYBERRADIO_DATA_DIR=${DATA_DIR}
Environment=CYBERRADIO_RUNTIME_DIR=%t/cyberradio

[Install]
WantedBy=default.target
EOF

# Enable and start service
systemctl --user daemon-reload
systemctl --user enable --now "$SERVICE_NAME"

echo
echo "CyberRadio installed successfully."
echo "Binary:  ${INSTALL_DIR}/${BIN_NAME}"
echo "Service: ${SERVICE_NAME}"
echo "Data:    ${DATA_DIR}"
echo
echo "Check status with:"
echo "  systemctl --user status ${SERVICE_NAME}"
