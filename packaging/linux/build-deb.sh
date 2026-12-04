#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.1.0}"
ARCH="amd64"
PKG_DIR="target/pkg/aero-browser_${VERSION}_${ARCH}"

cargo build --release -p aero-app
rm -rf "$PKG_DIR"
mkdir -p "$PKG_DIR/DEBIAN" "$PKG_DIR/usr/bin" "$PKG_DIR/etc/aero"

cp target/release/aero "$PKG_DIR/usr/bin/aero"
cp packaging/linux/policies.json "$PKG_DIR/etc/aero/policies.json"

cat > "$PKG_DIR/DEBIAN/control" <<EOF
Package: aero-browser
Version: ${VERSION}
Section: web
Priority: optional
Architecture: ${ARCH}
Maintainer: Md. Firoze Hossain <firoze.hossain@outlook.com>
Description: Pure-Rust multi-process privacy-first web browser
EOF

dpkg-deb --build "$PKG_DIR"
echo "Built ${PKG_DIR}.deb"
