#!/usr/bin/env bash
# Gera os PNGs do icone a partir do SVG (o repositorio guarda so o SVG).
# Requer rsvg-convert (pacote librsvg2-bin no Debian/Ubuntu, librsvg no Arch/Fedora).
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -f assets/icons/512.png ] && [ -f assets/explora.png ]; then
  exit 0
fi
if ! command -v rsvg-convert >/dev/null 2>&1; then
  echo "rsvg-convert nao encontrado; instale librsvg2-bin (Debian/Ubuntu) ou librsvg (Arch/Fedora)." >&2
  exit 1
fi
mkdir -p assets/icons
for size in 16 22 24 32 48 64 128 256 512; do
  rsvg-convert -w "$size" -h "$size" assets/explora.svg -o "assets/icons/$size.png"
done
cp assets/icons/256.png assets/explora.png
cp assets/icons/512.png assets/explora-512.png
cp assets/icons/128.png assets/explora-128.png
echo "Icones gerados em assets/icons/"
