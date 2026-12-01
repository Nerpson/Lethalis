#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Open the iced GUI spike and save a screenshot. ADR-0005 was accepted on
# Linux evidence; this is the Windows and macOS re-check. The spike branch
# is not merged.
#
# Usage: ci-spike-gui.sh <spike repo root> <png path>

set -euo pipefail

spike=$(CDPATH= cd -- "${1:?spike root}" && pwd)
png=${2:?png path}
cd "$spike"

if [[ -f "${HOME}/.cargo/env" ]]; then
  # shellcheck disable=SC1091
  source "${HOME}/.cargo/env"
fi

rustup show
echo "== headless widget tests =="
cargo test --locked -p lethalis-widgets

echo "== standalone =="
cargo build --locked --release -p lethalis-plugin --bin lethalis-gui-spike

host=$(uname -s)
case "$host" in
  Darwin)
    bin="${spike}/target/release/lethalis-gui-spike"
    ;;
  MINGW*|MSYS*|CYGWIN*)
    bin="${spike}/target/release/lethalis-gui-spike.exe"
    ;;
  *)
    echo "ci-spike-gui.sh is for Windows and macOS runners (uname=${host})" >&2
    exit 2
    ;;
esac

log="${png}.log"
"$bin" >"$log" 2>&1 &
pid=$!
cleanup() {
  if kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
}
trap cleanup EXIT

sleep 12
if ! kill -0 "$pid" 2>/dev/null; then
  echo "the GUI process exited before the screenshot" >&2
  cat "$log" >&2 || true
  exit 1
fi

case "$host" in
  Darwin)
    screencapture -x "$png"
    ;;
  *)
    win_png=$(cygpath -w "$png")
    powershell.exe -NoProfile -Command "& {
      Add-Type -AssemblyName System.Windows.Forms,System.Drawing
      \$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
      \$bitmap = New-Object System.Drawing.Bitmap \$bounds.Width, \$bounds.Height
      \$graphics = [System.Drawing.Graphics]::FromImage(\$bitmap)
      \$graphics.CopyFromScreen(\$bounds.Location, [System.Drawing.Point]::Empty, \$bounds.Size)
      \$bitmap.Save('${win_png}')
    }"
    ;;
esac

if [[ ! -s "$png" ]]; then
  echo "screenshot ${png} is empty" >&2
  exit 1
fi
echo "wrote ${png}"
cat "$log" || true
