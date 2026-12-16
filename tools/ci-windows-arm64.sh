#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Load-check the native ARM64 DLL on windows-11-arm. ADR-0004 ships that
# ABI and not arm64ec. The ordinary native test run stays in
# tools/ci-non-linux.sh. Off Windows this exits 0: GitLab never executes
# it, and a Linux checkout can still syntax-check the file.
#
# Sourcing this file only defines windows_machine_arch. The check runs
# when the file is executed.

# OS architecture token: ARM64 or something else.
#
# Git Bash on the windows-11-arm runner is an x64 process, so
# PROCESSOR_ARCHITECTURE is AMD64 there. PowerShell's OSArchitecture
# reports the machine. Tests pass LETHALIS_OS_ARCH and
# LETHALIS_PROCESS_ARCH and do not call PowerShell.
windows_machine_arch() {
  local os process
  if [[ -n "${LETHALIS_OS_ARCH+x}" || -n "${LETHALIS_PROCESS_ARCH+x}" ]]; then
    os="${LETHALIS_OS_ARCH:-}"
    process="${LETHALIS_PROCESS_ARCH:-}"
  else
    os=""
    process="${PROCESSOR_ARCHITECTURE:-}"
    if command -v powershell.exe >/dev/null 2>&1; then
      # Close stdin. PowerShell waits forever when both stdin and stdout
      # are pipes, which is how Git Bash runs this command.
      os=$(powershell.exe -NoProfile -NonInteractive -Command \
        'Write-Output ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture)' \
        </dev/null | tr -d '\r')
    fi
  fi
  case "$os" in
    Arm64|ARM64) echo ARM64 ;;
    X64|AMD64|x64|X86|x86) echo AMD64 ;;
    "")
      case "$process" in
        ARM64) echo ARM64 ;;
        *) echo "${process:-unknown}" ;;
      esac
      ;;
    *) echo "$os" ;;
  esac
}

run_windows_arm64_check() {
  set -euo pipefail

  local root arch native
  root=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
  root=$(CDPATH= cd -- "${root}/.." && pwd)
  cd "$root"

  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) ;;
    *)
      echo "Windows ARM64 load check runs on the windows-11-arm runner."
      exit 0
      ;;
  esac

  arch=$(windows_machine_arch)
  if [[ "$arch" != "ARM64" ]]; then
    echo "this load check needs Windows on ARM64 (OS architecture=${arch}, process=${PROCESSOR_ARCHITECTURE:-unset})" >&2
    exit 1
  fi

  if [[ -f "${HOME}/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    source "${HOME}/.cargo/env"
  fi

  rustup target add aarch64-pc-windows-msvc

  local probe="${root}/tools/windows-arm64"
  export CARGO_TARGET_DIR="${root}/target/windows-arm64-probe"

  echo "building the native ARM64 probe"
  (
    cd "$probe"
    cargo build --locked --release --target aarch64-pc-windows-msvc --bin arm64-load --lib
  )

  native="${CARGO_TARGET_DIR}/aarch64-pc-windows-msvc/release"
  "${native}/arm64-load.exe" "${native}/lethalis_arm64_probe.dll" ok aa64

  echo "native ARM64 DLL loaded"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  run_windows_arm64_check
fi
