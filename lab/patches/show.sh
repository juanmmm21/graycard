#!/usr/bin/env bash
# Abre los parches en Linux sin que nada los toque por el camino.
set -euo pipefail

page="$(cd "$(dirname "$0")" && pwd)/index.html"
profile="$(mktemp -d)"
trap 'rm -rf "$profile"' EXIT

for browser in brave-browser google-chrome chromium; do
  if command -v "$browser" >/dev/null; then
    # La secuencia dura más que el apagado de pantalla por inactividad, y el color forzado a sRGB
    # hace que el nivel que pide la página sea el que sale por el cable.
    gnome-session-inhibit --inhibit idle --reason "graycard" \
      "$browser" --user-data-dir="$profile" --no-first-run --force-color-profile=srgb \
      --app="file://$page"
    exit
  fi
done
echo "Hace falta Brave, Chrome o Chromium." >&2
exit 1
