#!/usr/bin/env bash
# Gera Explora-x86_64.AppImage a partir do binário release.
# Uso: ./build-appimage.sh
set -euo pipefail
cd "$(dirname "$0")"

APPDIR="Explora.AppDir"
ARCH_NAME="$(uname -m)"
OUTPUT="Explora-${ARCH_NAME}.AppImage"

bash scripts/gen-icons.sh
echo "==> Compilando em modo release..."
cargo build --release

echo "==> Montando o AppDir..."
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps"
install -Dm755 target/release/explora "$APPDIR/usr/bin/explora"
install -Dm644 assets/explora.desktop "$APPDIR/usr/share/applications/explora.desktop"
install -Dm644 assets/explora.desktop "$APPDIR/explora.desktop"
install -Dm644 assets/explora.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/explora.svg"
install -Dm644 assets/explora.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/explora.png"
install -Dm644 assets/explora.png "$APPDIR/explora.png"
cp "$APPDIR/explora.png" "$APPDIR/.DirIcon"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$HERE/usr/bin/explora" "$@"
EOF
chmod +x "$APPDIR/AppRun"

# Bibliotecas que o winit/glutin carregam via dlopen (não aparecem no ldd
# do binário). libGL/libEGL ficam de fora de propósito: são do driver de
# vídeo da máquina (mesa/nvidia) e empacotá-las quebra a aceleração.
DL_LIBS="libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb.so.1 libxcb-xkb.so.1
libX11.so.6 libXcursor.so.1 libXi.so.6 libXrandr.so.2
libwayland-client.so.0 libwayland-cursor.so.0 libwayland-egl.so.1"

# Nunca empacotar a glibc nem as libs do driver gráfico.
EXCLUDE='^(libc|libm|libdl|libpthread|librt|libresolv|ld-linux|libGL|libEGL|libGLX|libGLdispatch|libOpenGL|libnvidia|libcuda)'

resolve_lib() {
  # Procura a biblioteca nos caminhos do sistema (e em $EXTRA_LIB_DIRS).
  local name="$1" dir
  for dir in ${EXTRA_LIB_DIRS:-} /usr/lib /usr/lib64 /lib/x86_64-linux-gnu /usr/lib/x86_64-linux-gnu; do
    if [ -e "$dir/$name" ]; then
      readlink -f "$dir/$name"
      return 0
    fi
  done
  ldconfig -p 2>/dev/null | awk -v n="$name" '$1 == n {print $NF; exit}'
}

copy_with_deps() {
  local lib_path="$1" dep dep_name
  [ -n "$lib_path" ] && [ -e "$lib_path" ] || return 0
  cp -Ln "$lib_path" "$APPDIR/usr/lib/" 2>/dev/null || true
  # Dependências transitivas via ldd
  ldd "$lib_path" 2>/dev/null | awk '/=> \// {print $3}' | while read -r dep; do
    dep_name="$(basename "$dep")"
    if echo "$dep_name" | grep -Eq "$EXCLUDE"; then
      continue
    fi
    if [ ! -e "$APPDIR/usr/lib/$dep_name" ]; then
      cp -Ln "$dep" "$APPDIR/usr/lib/" 2>/dev/null || true
    fi
  done
}

echo "==> Empacotando bibliotecas..."
for lib in $DL_LIBS; do
  path="$(resolve_lib "$lib" || true)"
  if [ -n "${path:-}" ]; then
    copy_with_deps "$path"
    # Garante também o nome com o soname esperado pelo dlopen
    cp -Ln "$path" "$APPDIR/usr/lib/$lib" 2>/dev/null || true
  else
    echo "Aviso: $lib não encontrada neste sistema; o AppImage vai depender dela no destino."
  fi
done
# Dependências diretas do binário
ldd target/release/explora | awk '/=> \// {print $3}' | while read -r dep; do
  dep_name="$(basename "$dep")"
  echo "$dep_name" | grep -Eq "$EXCLUDE" || cp -Ln "$dep" "$APPDIR/usr/lib/" 2>/dev/null || true
done
ls "$APPDIR/usr/lib"

echo "==> Gerando o AppImage..."
APPIMAGETOOL="${APPIMAGETOOL:-}"
if [ -z "$APPIMAGETOOL" ]; then
  if command -v appimagetool >/dev/null 2>&1; then
    APPIMAGETOOL="appimagetool"
  else
    CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/explora"
    mkdir -p "$CACHE_DIR"
    APPIMAGETOOL="$CACHE_DIR/appimagetool-${ARCH_NAME}.AppImage"
    if [ ! -x "$APPIMAGETOOL" ]; then
      echo "Baixando o appimagetool..."
      curl -L -o "$APPIMAGETOOL" \
        https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH_NAME}.AppImage
      chmod +x "$APPIMAGETOOL"
    fi
  fi
fi

find "$APPDIR" -type d -exec chmod 755 {} +
find "$APPDIR" -type f -exec chmod a+r {} +
chmod 755 "$APPDIR/AppRun" "$APPDIR/usr/bin/explora"
rm -f "$OUTPUT"
ARCH="$ARCH_NAME" "$APPIMAGETOOL" --appimage-extract-and-run --no-check-permissions --comp zstd "$APPDIR" "$OUTPUT"
chmod +x "$OUTPUT"
echo
echo "Pronto: $OUTPUT"
echo "Rode com: ./$OUTPUT"
