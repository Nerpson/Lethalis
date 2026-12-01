#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Load-check the native ARM64 DLL on windows-11-arm. ADR-0004 ships that
# ABI and not arm64ec. The ordinary native test run stays in
# tools/ci-non-linux.sh. Off Windows this exits 0: GitLab never executes
# it, and a Linux checkout can still syntax-check the file.

set -euo pipefail

root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) ;;
  *)
    echo "Windows ARM64 load check runs on the windows-11-arm runner."
    exit 0
    ;;
esac

arch="${PROCESSOR_ARCHITECTURE:-}"
if [[ "$arch" != "ARM64" ]]; then
  echo "this load check needs an ARM64 Windows process (PROCESSOR_ARCHITECTURE=${arch})" >&2
  exit 1
fi

if [[ -f "${HOME}/.cargo/env" ]]; then
  # shellcheck disable=SC1091
  source "${HOME}/.cargo/env"
fi

rustup target add aarch64-pc-windows-msvc

probe="${root}/tools/windows-arm64"
export CARGO_TARGET_DIR="${root}/target/windows-arm64-probe"

echo "building the native ARM64 probe"
(
  cd "$probe"
  cargo build --locked --release --target aarch64-pc-windows-msvc --bin arm64-load --lib
)

native="${CARGO_TARGET_DIR}/aarch64-pc-windows-msvc/release"
"${native}/arm64-load.exe" "${native}/lethalis_arm64_probe.dll" ok aa64

echo "native ARM64 DLL loaded"
