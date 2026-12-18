#!/usr/bin/env bash
set -euo pipefail

systemctl --user disable --now cyberradio.service || true
sudo apt-get remove -y cyberradio
systemctl --user daemon-reload

echo "CyberRadio removed. Station settings in ~/.config/cyberradio are preserved."
