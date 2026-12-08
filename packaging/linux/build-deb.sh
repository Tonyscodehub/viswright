#!/bin/sh
# Build a .deb from a compiled release binary: packaging/linux/build-deb.sh [path/to/viswright]
set -e
BIN=${1:-target/release/viswright}
VER=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
ARCH=$(dpkg --print-architecture 2>/dev/null || echo amd64)
ROOT=$(mktemp -d)
install -Dm755 "$BIN" "$ROOT/usr/bin/viswright"
install -Dm644 packaging/linux/viswright.desktop "$ROOT/usr/share/applications/viswright.desktop"
install -Dm644 packaging/linux/viswright-mime.xml "$ROOT/usr/share/mime/packages/viswright.xml"
install -Dm644 packaging/icon.png "$ROOT/usr/share/icons/hicolor/256x256/apps/viswright.png"
mkdir -p "$ROOT/DEBIAN"
cat > "$ROOT/DEBIAN/control" <<CTRL
Package: viswright
Version: $VER
Section: graphics
Priority: optional
Architecture: $ARCH
Depends: libc6, libgl1, libxkbcommon0, libgtk-3-0 | xdg-desktop-portal
Maintainer: Tony Johncock <noreply@github.com>
Homepage: https://github.com/Tonyscodehub/viswright
Description: Diagram editor compatible with Visio files
 Viswright is a clean-room diagramming application written in Rust.
 Flowcharts, org charts, network, UML, BPMN and ER diagrams; opens and
 saves .vsdx drawings and imports .vssx stencils.
CTRL
cat > "$ROOT/DEBIAN/postinst" <<'PI'
#!/bin/sh
command -v update-mime-database >/dev/null && update-mime-database /usr/share/mime || true
command -v update-desktop-database >/dev/null && update-desktop-database -q || true
PI
chmod 755 "$ROOT/DEBIAN/postinst"
mkdir -p dist
dpkg-deb --root-owner-group --build "$ROOT" "dist/viswright_${VER}_${ARCH}.deb"
rm -rf "$ROOT"
