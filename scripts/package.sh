#!/usr/bin/env bash
# Gera os pacotes de release para a arquitetura atual (x86_64 ou aarch64):
# AppImage, .deb, .rpm, pacote Arch e tar.gz, em dist/.
# Requer: cargo, nfpm (https://nfpm.goreleaser.com) e rsvg-convert.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
ARCH_NAME="$(uname -m)"
case "$ARCH_NAME" in
  x86_64)  NFPM_ARCH="amd64" ;;
  aarch64) NFPM_ARCH="arm64" ;;
  *) echo "Arquitetura nao suportada: $ARCH_NAME" >&2; exit 1 ;;
esac
export VERSION NFPM_ARCH

bash scripts/gen-icons.sh
cargo build --release
mkdir -p dist

echo "==> AppImage ($ARCH_NAME)"
bash build-appimage.sh
cp "Explora-${ARCH_NAME}.AppImage" dist/

if command -v nfpm >/dev/null 2>&1; then
  echo "==> Pacotes nativos (deb/rpm/arch)"
  nfpm package --packager deb       --target "dist/explora_${VERSION}_${NFPM_ARCH}.deb"
  nfpm package --packager rpm       --target "dist/explora-${VERSION}-1.${ARCH_NAME}.rpm"
  nfpm package --packager archlinux --target "dist/explora-${VERSION}-1-${ARCH_NAME}.pkg.tar.zst"
else
  echo "Aviso: nfpm nao encontrado; pulando deb/rpm/arch." >&2
fi

echo "==> tar.gz portatil"
STAGE="$(mktemp -d)"
mkdir -p "$STAGE/explora-${VERSION}-${ARCH_NAME}"
cp target/release/explora assets/explora.desktop assets/explora.svg LICENSE README.md \
   "$STAGE/explora-${VERSION}-${ARCH_NAME}/"
tar -czf "dist/explora-${VERSION}-${ARCH_NAME}.tar.gz" -C "$STAGE" "explora-${VERSION}-${ARCH_NAME}"
rm -rf "$STAGE"

echo
echo "Pronto em dist/:"
ls -lh dist/
