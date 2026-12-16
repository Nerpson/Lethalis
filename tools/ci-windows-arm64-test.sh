#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# The windows-11-arm runner's Git Bash is an x64 process. It reports
# PROCESSOR_ARCHITECTURE=AMD64 while Windows itself is Arm64. The load
# check has to follow the OS, because the probe executable is native ARM64.

set -euo pipefail

root=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
# shellcheck source=ci-windows-arm64.sh
source "${root}/ci-windows-arm64.sh"

fail() {
  echo "windows arch detection: $*" >&2
  exit 1
}

expect() {
  local name="$1"
  local want="$2"
  local os="$3"
  local process="$4"
  local got
  got=$(LETHALIS_OS_ARCH="$os" LETHALIS_PROCESS_ARCH="$process" windows_machine_arch)
  if [[ "$got" != "$want" ]]; then
    fail "${name}: got '${got}', want '${want}'"
  fi
}

expect "git bash on windows-11-arm" ARM64 Arm64 AMD64
expect "native arm64 shell" ARM64 "" ARM64
expect "windows x64" AMD64 X64 AMD64
expect "no os query on x64" AMD64 "" AMD64

echo "windows arch detection ok"
