#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Build the workspace for arm64ec and load-check both Windows ARM ABIs.
# ADR-0004. The native ARM64 test run stays in tools/ci-non-linux.sh.
# Off Windows this exits 0: GitLab never executes it, and a Linux checkout
# can still syntax-check the file.

set -euo pipefail

root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) ;;
  *)
    echo "Windows ARM64 build and load check runs on the windows-11-arm runner."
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

rustup target add aarch64-pc-windows-msvc arm64ec-pc-windows-msvc

echo "building the workspace for arm64ec-pc-windows-msvc"
cargo build --locked --workspace --target arm64ec-pc-windows-msvc

probe="${root}/tools/windows-arm64"
export CARGO_TARGET_DIR="${root}/target/windows-arm64-probe"

echo "building the ABI probe for both targets"
(
  cd "$probe"
  cargo build --locked --release --target aarch64-pc-windows-msvc
  cargo build --locked --release --target arm64ec-pc-windows-msvc
)

native="${CARGO_TARGET_DIR}/aarch64-pc-windows-msvc/release"
ec="${CARGO_TARGET_DIR}/arm64ec-pc-windows-msvc/release"
native_dll="${native}/lethalis_arm64_probe.dll"
ec_dll="${ec}/lethalis_arm64_probe.dll"

echo "native process loads the native DLL and refuses the ARM64EC DLL"
"${native}/arm64-load.exe" "$native_dll" ok aa64
"${native}/arm64-load.exe" "$ec_dll" fail a641

echo "ARM64EC process loads the ARM64EC DLL and refuses the native DLL"
"${ec}/arm64-load.exe" "$ec_dll" ok a641
"${ec}/arm64-load.exe" "$native_dll" fail aa64

echo "Windows ARM64 ABIs linked and loaded"
