#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Install Lethalis.component and run auval against the product Audio Unit
# codes from ADR-0003. The scaffold does not build that bundle yet, so a
# tree without one skips auval instead of failing the macOS job.

set -euo pipefail

root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
found=()
if [[ -d "${root}/target" ]]; then
  while IFS= read -r path; do
    found+=("$path")
  done < <(find "${root}/target" -name 'Lethalis.component' -type d -print)
fi

if [[ ${#found[@]} -eq 0 ]]; then
  echo "No target/**/Lethalis.component. auval is skipped until clap-wrapper produces the product bundle."
  exit 0
fi

if ! command -v auval >/dev/null 2>&1; then
  echo "auval is not on PATH" >&2
  exit 1
fi

dest="${HOME}/Library/Audio/Plug-Ins/Components"
mkdir -p "$dest"
for component in "${found[@]}"; do
  rm -rf "${dest}/$(basename "$component")"
  cp -R "$component" "$dest/"
  echo "installed ${component}"
done

# aumu / Lths / Nrpn. ADR-0003.
auval -v aumu Lths Nrpn
