# CyberRadio — Crostini package

The first binary package targets Debian-based ChromeOS Crostini on **amd64 or arm64**, matching the Crostini container architecture.

## Build

Build on the Crostini Debian environment with the Rust toolchain and the native Slint/GStreamer build dependencies already installed:

```bash
bash scripts/build-deb.sh
```

The package is written to `dist/cyberradio_<version>_amd64.deb`. The build uses the checked-in Cargo lockfile and does not install Rust or build tools on the target as part of the package.

## Install

```bash
bash scripts/install-crostini.sh
```

Or pass a package path explicitly:

```bash
bash scripts/install-crostini.sh dist/cyberradio_0.1.0_amd64.deb
```

The installer uses apt to install the local package and its declared Debian runtime dependencies, then enables and starts the systemd **user** service.

Launch the tuner separately:

```bash
cyberradio ui
```

The UI connects to the background audio daemon over a Unix domain socket in `$XDG_RUNTIME_DIR/cyberradio/`. The daemon continues playing when the UI closes.

## Service operations

```bash
systemctl --user status cyberradio.service
journalctl --user -u cyberradio.service -f
systemctl --user restart cyberradio.service
systemctl --user stop cyberradio.service
```

## Uninstall

```bash
bash scripts/uninstall-crostini.sh
```

Uninstalling the package deliberately preserves station settings in `~/.config/cyberradio/`.

## Scope and limitations

- The package is built natively for the current Crostini architecture (amd64 or arm64) and is intended for Debian-based Crostini.
- GStreamer and Slint runtime libraries are system dependencies declared by the Debian package; they are not bundled.
- The package contains the application binary and systemd user unit. The installation scripts remain in the source repository.
- The daemon and UI use a small newline-delimited local socket protocol. The socket is placed in a user-owned runtime directory with restrictive permissions.
- A build/package has not yet been validated in a live Crostini session. The first install should be treated as an integration test, not a production release.
