#!/usr/bin/env bash
# Build the Arch package from this working tree.
# The AUR PKGBUILD downloads a release tarball; this script substitutes a
# tarball made from the current sources so CI and local checks do not need
# a published GitHub release.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
pkgver=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
work=${1:-"$root/packaging/work"}
stage="$work/stage"
outdir="$work/out"

mkdir -p "$stage" "$outdir"

if [[ -n "${SOURCE_TARBALL:-}" ]]; then
  cp "$SOURCE_TARBALL" "$stage/ui-workspace-$pkgver.tar.gz"
else
  tar \
    --exclude='./.git' \
    --exclude='./target' \
    --exclude='./locale' \
    --exclude='./pkg' \
    --exclude='./src' \
    --exclude='./packaging/work' \
    --exclude='./*.pkg.tar.*' \
    -C "$root" \
    -czf "$stage/ui-workspace-$pkgver.tar.gz" \
    --transform "s,^\./,ui-workspace-$pkgver/," \
    .
fi

cp "$root/PKGBUILD" "$stage/PKGBUILD"
cd "$stage"
sed -i \
  -e "s|^pkgver=.*|pkgver=$pkgver|" \
  -e "s|^source=.*|source=(\"ui-workspace-$pkgver.tar.gz\")|" \
  -e "s|^sha256sums=.*|sha256sums=('SKIP')|" \
  PKGBUILD

makepkg --noconfirm --cleanbuild
cp -v ./*.pkg.tar.* "$outdir/"
makepkg --printsrcinfo > "$outdir/.SRCINFO"
printf 'package: %s\n' "$outdir"/ui-workspace-"$pkgver"-*.pkg.tar.*
