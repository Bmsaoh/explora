#!/usr/bin/env bash
# Instala o Explora no Arch Linux para o usuário atual (~/.local),
# sem precisar de root além do pacman para as dependências.
set -euo pipefail
cd "$(dirname "$0")"

if command -v pacman >/dev/null 2>&1; then
  echo "==> Instalando dependências com o pacman..."
  sudo pacman -S --needed rust cargo libglvnd libxkbcommon libxkbcommon-x11 libx11 wayland
else
  echo "Aviso: pacman não encontrado. Garanta Rust/cargo e as libs gráficas instaladas."
fi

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

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" || true
fi
# Sem atualizar o cache, o menu continua mostrando o icone generico antigo.
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
  kbuildsycoca5 --noincremental >/dev/null 2>&1 || true
fi
touch "$HOME/.local/share/applications/explora.desktop"

echo
echo "Pronto. Rode com:  explora"
echo "(Se o comando não for encontrado, adicione ~/.local/bin ao seu PATH.)"
echo "Também dá para abrir pelo menu de aplicativos: Explora."
