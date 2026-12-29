#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked
name=devcache-manager
version=$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)
arch=$(dpkg --print-architecture)
bin="${CARGO_TARGET_DIR:-target}/release/$name"
install -m 755 "$bin" "$name"
stage=$(mktemp -d)
chmod 755 "$stage"
trap 'rm -rf -- "$stage"' EXIT
install -Dm755 "$bin" "$stage/usr/bin/$name"
install -Dm644 "packaging/$name.desktop" "$stage/usr/share/applications/$name.desktop"
install -Dm644 "assets/$name.svg" "$stage/usr/share/icons/hicolor/scalable/apps/$name.svg"
install -Dm644 assets/Inter-LICENSE.md "$stage/usr/share/doc/$name/Inter-LICENSE.md"
install -Dm644 assets/Phosphor-LICENSE.txt "$stage/usr/share/doc/$name/Phosphor-LICENSE.txt"
mkdir -p "$stage/DEBIAN"
glibc=$(objdump -T "$bin" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1 | cut -d_ -f2)
cat > "$stage/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: $arch
Maintainer: DevCache Manager <devcache-manager@localhost>
Section: utils
Priority: optional
Depends: git, libc6 (>= $glibc), libgcc-s1, libgl1, libegl1, libxkbcommon0, libwayland-client0 | libx11-6, libglib2.0-bin, xdg-utils
Recommends: xdg-desktop-portal
Description: Inspect project caches and build artifacts
 Find inactive development projects, review disk usage and move selected
 folders to the desktop trash.
CONTROL
dpkg-deb --root-owner-group --build "$stage" "${name}_${version}_${arch}.deb"
