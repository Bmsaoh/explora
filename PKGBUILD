# PKGBUILD local: rode `makepkg -si` dentro desta pasta no Arch Linux.
pkgname=explora
pkgver=1.5.0
pkgrel=1
pkgdesc="Explorador de arquivos gráfico em Rust (egui, Wayland/X11)"
arch=('x86_64')
license=('MIT')
depends=('libglvnd' 'libxkbcommon' 'libxkbcommon-x11' 'libx11' 'wayland')
makedepends=('rust' 'cargo')
options=('!debug')

build() {
  cd "$startdir"
  cargo build --release --locked
}

package() {
  cd "$startdir"
  install -Dm755 target/release/explora "$pkgdir/usr/bin/explora"
  install -Dm644 assets/explora.desktop "$pkgdir/usr/share/applications/explora.desktop"
  install -Dm644 assets/explora.svg "$pkgdir/usr/share/icons/hicolor/scalable/apps/explora.svg"
  for size in 16 22 24 32 48 64 128 256 512; do
    install -Dm644 "assets/icons/$size.png" \
      "$pkgdir/usr/share/icons/hicolor/${size}x${size}/apps/explora.png"
  done
}
