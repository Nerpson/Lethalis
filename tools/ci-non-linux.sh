#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# What the GitHub runners execute for an ordinary push. Licence checks stay
# on the GitLab job. macOS also tests the x86_64 slice under Rosetta and,
# once a bundle exists, runs auval.

set -euo pipefail

root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"

if [[ -f "${HOME}/.cargo/env" ]]; then
  # shellcheck disable=SC1091
  source "${HOME}/.cargo/env"
fi

rustup show
cargo xtask check-deps
cargo clippy --locked --workspace --all-targets -- -D warnings

if [[ "$(uname -s)" == "Darwin" ]]; then
  export MACOSX_DEPLOYMENT_TARGET=12.0
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo test --locked --workspace --all-targets --target aarch64-apple-darwin
  cargo test --locked --workspace --all-targets --target x86_64-apple-darwin
  bash "${root}/tools/ci-macos-au.sh"
else
  cargo test --locked --workspace --all-targets
fi

cargo test --locked --workspace --doc
