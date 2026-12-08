#!/usr/bin/env bash
# Compila a interface (web/dist), o binário Rust (target/) e abre a janela
# nativa (Electron) do NullLock. Uso: ./desktop/run-linux.sh
set -euo pipefail

DESKTOP="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(dirname "$DESKTOP")"

echo "[1/3] Compilando a interface (Tailwind/React → web/dist)..."
(cd "$ROOT/web" && npm run build)

echo "[2/3] Compilando o binário Rust (release)..."
(cd "$ROOT" && cargo build --release)

echo "[3/3] Verificando o Electron..."
if [ ! -x "$DESKTOP/node_modules/electron/dist/electron" ]; then
  (cd "$DESKTOP" && npm install)
fi

echo "Abrindo a janela nativa (Ctrl+C no terminal encerra o servidor)..."
exec "$DESKTOP/node_modules/electron/dist/electron" "$DESKTOP"