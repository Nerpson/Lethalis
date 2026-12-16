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

# Machine token: ARM64 or something else.
#
# Git Bash on windows-11-arm is an x64 process, so PROCESSOR_ARCHITECTURE
# is AMD64. An x64 PowerShell on that machine also reports its own
# architecture, not the OS. GitHub Actions sets RUNNER_ARCH from the
# runner process, which is ARM64 on windows-11-arm. Tests pass
# LETHALIS_RUNNER_ARCH and LETHALIS_PROCESS_ARCH.
windows_machine_arch() {
  local reported process
  if [[ -n "${LETHALIS_RUNNER_ARCH+x}" || -n "${LETHALIS_PROCESS_ARCH+x}" ]]; then
    reported="${LETHALIS_RUNNER_ARCH:-}"
    process="${LETHALIS_PROCESS_ARCH:-}"
  else
    reported="${RUNNER_ARCH:-}"
    process="${PROCESSOR_ARCHITECTURE:-}"
  fi
  case "$reported" in
    Arm64|ARM64) echo ARM64 ;;
    X64|AMD64|x64|X86|x86) echo AMD64 ;;
    "")
      case "$process" in
        ARM64) echo ARM64 ;;
        *) echo "${process:-unknown}" ;;
      esac
      ;;
    *) echo "$reported" ;;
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
    echo "this load check needs Windows on ARM64 (detected=${arch}, RUNNER_ARCH=${RUNNER_ARCH:-unset}, process=${PROCESSOR_ARCHITECTURE:-unset})" >&2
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
