#!/usr/bin/env bash
# Instala o Explora para o usuario atual (~/.local) em qualquer distro:
# Arch/Manjaro, Debian/Ubuntu/Mint, Fedora, openSUSE...
set -euo pipefail
cd "$(dirname "$0")"

echo "==> Instalando dependencias de compilacao..."
if command -v pacman >/dev/null 2>&1; then
  sudo pacman -S --needed rust cargo libglvnd libxkbcommon libxkbcommon-x11 libx11 wayland librsvg
elif command -v apt-get >/dev/null 2>&1; then
  sudo apt-get update
  sudo apt-get install -y cargo rustc libgl1-mesa-dev libxkbcommon-dev \
    libxkbcommon-x11-dev libx11-dev libwayland-dev librsvg2-bin pkg-config
elif command -v dnf >/dev/null 2>&1; then
  sudo dnf install -y cargo rust mesa-libGL-devel libxkbcommon-devel \
    libxkbcommon-x11-devel libX11-devel wayland-devel librsvg2-tools
elif command -v zypper >/dev/null 2>&1; then
  sudo zypper install -y cargo rust Mesa-libGL-devel libxkbcommon-devel \
    libxkbcommon-x11-devel libX11-devel wayland-devel rsvg-convert
else
  echo "Gerenciador de pacotes nao reconhecido."
  echo "Garanta Rust/cargo e as libs: OpenGL, libxkbcommon (+x11), libX11, Wayland, rsvg-convert."
fi

bash scripts/gen-icons.sh
echo "==> Compilando em modo release..."
cargo build --release

echo "==> Instalando em ~/.local..."
install -Dm755 target/release/explora "$HOME/.local/bin/explora"
install -Dm644 assets/explora.desktop "$HOME/.local/share/applications/explora.desktop"
install -Dm644 assets/explora.svg "$HOME/.local/share/icons/hicolor/scalable/apps/explora.svg"
for size in 16 22 24 32 48 64 128 256 512; do
  install -Dm644 "assets/icons/$size.png" \
    "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/explora.png"
done
command -v update-desktop-database >/dev/null 2>&1 && \
  update-desktop-database "$HOME/.local/share/applications" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" || true
command -v kbuildsycoca6 >/dev/null 2>&1 && kbuildsycoca6 --noincremental >/dev/null 2>&1 || true

echo
echo "Pronto. Rode com:  explora"
echo "Ou abra pelo menu de aplicativos: Explora."
