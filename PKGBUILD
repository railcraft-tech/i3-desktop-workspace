# Maintainer: ui-workspace contributors
# The release workflow rewrites url, source, and sha256sums for the GitHub
# repository that publishes the tag, then pushes this file to the AUR.

pkgname=ui-workspace
pkgver=0.1.0
pkgrel=1
pkgdesc='i3 dock, agent tray, and status bar for Claude, Codex, and Grok sessions'
arch=('x86_64')
url='https://github.com/OWNER/ui-workspace'
license=('MIT')
depends=(
  'gcc-libs'
  'gettext'
  'glibc'
  'libglvnd'
  'libx11'
  'libxcb'
  'libxcursor'
  'libxi'
  'libxkbcommon'
  'libxkbcommon-x11'
  'libxrender'
  'wayland'
)
makedepends=(
  'cargo'
  'gettext'
  'pkgconf'
)
optdepends=(
  'i3-wm: dock, tray, status bar, and floating agent panel'
  'claude-code: Claude session list, limits, and prompt delivery'
  'wireless_tools: wireless ESSID in i3-status-aibar'
)
options=('!lto' '!debug')
source=("$pkgname-$pkgver.tar.gz::$url/releases/download/v$pkgver/$pkgname-$pkgver.tar.gz")
sha256sums=('SKIP')

prepare() {
  cd "$pkgname-$pkgver"
  export CARGO_HOME="$srcdir/cargo-home"
  cargo fetch --locked --target "$(rustc -vV | sed -n 's/^host: //p')"
}

build() {
  cd "$pkgname-$pkgver"
  export CARGO_HOME="$srcdir/cargo-home"
  export CARGO_TARGET_DIR=target
  export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$srcdir=/usr/src/$pkgname"
  make build
}

check() {
  cd "$pkgname-$pkgver"
  for lang in en pl de; do
    msgfmt --check -o /dev/null "po/$lang.po"
  done
}

package() {
  cd "$pkgname-$pkgver"
  make install PREFIX=/usr DESTDIR="$pkgdir"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
