#!/usr/bin/env bash
set -euo pipefail

if [[ $# -gt 1 ]]; then
    echo "Usage: $0 [path-to-cyberradio.deb]" >&2
    exit 2
fi

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
PACKAGE="${1:-}"

if [[ -z "$PACKAGE" ]]; then
    PACKAGE="$(find "$ROOT_DIR/dist" -maxdepth 1 -type f -name 'cyberradio_*_amd64.deb' -print -quit 2>/dev/null || true)"
fi

if [[ -z "$PACKAGE" || ! -f "$PACKAGE" ]]; then
    echo "Package not found. Build it first with: ./scripts/build-deb.sh" >&2
    exit 1
fi

for command in apt-get systemctl; do
    command -v "$command" >/dev/null 2>&1 || {
        echo "Missing required command: $command" >&2
        exit 1
    }
done

if ! systemctl --user show-environment >/dev/null 2>&1; then
    echo "No active systemd user manager. Open a Crostini terminal session and retry." >&2
    exit 1
fi

sudo apt-get update
sudo apt-get install -y "$PACKAGE"

systemctl --user daemon-reload
systemctl --user enable --now cyberradio.service

echo
echo "CyberRadio service installed and started."
echo "Status: systemctl --user status cyberradio.service"
echo "Logs:   journalctl --user -u cyberradio.service -f"
echo "Launch the tuner with: cyberradio ui"
