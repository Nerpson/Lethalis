#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Succeed only when the three non-Linux GitHub jobs reported success.
# GitHub plays this job and passes the results in. A hand-started run with
# the variables unset fails closed, so the merge stays blocked.

set -euo pipefail

failed=0
for name in GITHUB_WINDOWS_X64 GITHUB_WINDOWS_ARM64 GITHUB_MACOS; do
  value="${!name:-}"
  if [[ "$value" != "success" ]]; then
    echo "${name} is '${value:-unset}', expected success" >&2
    failed=1
  else
    echo "${name}=success"
  fi
done

if [[ -n "${GITHUB_RUN_URL:-}" ]]; then
  echo "GitHub run: ${GITHUB_RUN_URL}"
fi

if [[ "$failed" -ne 0 ]]; then
  exit 1
fi

echo "Windows x64, Windows ARM64 and macOS agreed"
