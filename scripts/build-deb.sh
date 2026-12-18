#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

for command in cargo dpkg-deb dpkg; do
    command -v "$command" >/dev/null 2>&1 || {
        echo "Missing required command: $command" >&2
        exit 1
    }
done

ARCH="$(dpkg --print-architecture)"
case "$ARCH" in
    amd64|arm64) ;;
    *)
        echo "Unsupported Debian architecture for this first package: $ARCH" >&2
        exit 1
        ;;
esac

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)"
if [[ -z "$VERSION" ]]; then
    echo "Could not read package version from Cargo.toml" >&2
    exit 1
fi

cargo build --release --locked --bin cyberradio

STAGE="$ROOT_DIR/target/deb-package"
PACKAGE_ROOT="$STAGE/cyberradio"
rm -rf "$STAGE"
install -D -m 0755 target/release/cyberradio "$PACKAGE_ROOT/usr/bin/cyberradio"
install -D -m 0644 packaging/systemd/cyberradio.service "$PACKAGE_ROOT/usr/lib/systemd/user/cyberradio.service"

mkdir -p "$PACKAGE_ROOT/DEBIAN" "$ROOT_DIR/dist"
sed "s/^Version: .*/Version: $VERSION/; s/^Architecture: .*/Architecture: $ARCH/" \
    packaging/deb/control > "$PACKAGE_ROOT/DEBIAN/control"

dpkg-deb --build --root-owner-group "$PACKAGE_ROOT" \
    "$ROOT_DIR/dist/cyberradio_${VERSION}_${ARCH}.deb"

echo "Package created: dist/cyberradio_${VERSION}_${ARCH}.deb"
