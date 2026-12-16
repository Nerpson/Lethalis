#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Linux checks for a merge request: formatting, Clippy, tests, cargo-deny
# and REUSE. One script so GitLab starts a single runner. Tool downloads
# go to .ci-tools, which the pipeline caches.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

export PATH="${ROOT}/.ci-tools:${ROOT}/.ci-tools/venv/bin:${PATH}"

section() {
  printf '\n== %s ==\n' "$1"
}

install_cargo_deny() {
  local archive
  archive="$(mktemp)"
  curl -fsSL --retry 3 -o "$archive" \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.2/cargo-deny-0.22.2-x86_64-unknown-linux-musl.tar.gz"
  mkdir -p .ci-tools
  tar -xzf "$archive" -C .ci-tools --strip-components=1 \
    cargo-deny-0.22.2-x86_64-unknown-linux-musl/cargo-deny
  rm -f "$archive"
  chmod +x .ci-tools/cargo-deny
}

install_reuse() {
  # The Rust image ships Python without ensurepip, so `import venv` can
  # succeed and `python3 -m venv` still fail. Install the Debian package
  # whenever the cached virtualenv is not already usable.
  if [[ -x .ci-tools/venv/bin/reuse ]] && .ci-tools/venv/bin/reuse --version >/dev/null 2>&1; then
    return 0
  fi
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y --no-install-recommends python3 python3-venv ca-certificates
  rm -rf .ci-tools/venv
  python3 -m venv .ci-tools/venv
  .ci-tools/venv/bin/pip install --disable-pip-version-check --no-cache-dir 'reuse==6.3.0'
}

require_tool() {
  local name="$1"
  local install="$2"
  if "$name" --version >/dev/null 2>&1; then
    return 0
  fi
  if [[ "${CI:-}" == "true" ]]; then
    "$install"
    return 0
  fi
  echo "${name} is not on PATH. CI installs it; locally, install the version named in CONTRIBUTING.md." >&2
  exit 1
}

lint_commits() {
  if [[ "${CI_PIPELINE_SOURCE:-}" != "merge_request_event" ]]; then
    echo "skipped (not a merge request pipeline)"
    return 0
  fi
  local base="${CI_MERGE_REQUEST_DIFF_BASE_SHA:-}"
  if [[ -z "$base" ]]; then
    echo "CI_MERGE_REQUEST_DIFF_BASE_SHA is empty" >&2
    exit 1
  fi
  if ! git cat-file -e "${base}^{commit}" 2>/dev/null; then
    echo "base commit ${base} is not in this clone" >&2
    exit 1
  fi
  local sha subject parents failed=0
  while read -r sha; do
    [[ -z "$sha" ]] && continue
    parents="$(git rev-list --parents -n 1 "$sha" | wc -w)"
    if [[ "$parents" -gt 2 ]]; then
      continue
    fi
    subject="$(git log -1 --format='%s' "$sha")"
    if ! git log -1 --format='%B' "$sha" | grep -q '^Signed-off-by: '; then
      echo "DCO: ${sha} is missing a Signed-off-by trailer" >&2
      echo "    ${subject}" >&2
      failed=1
    fi
    if ! [[ "$subject" =~ ^(feat|fix|perf|refactor|test|docs|build|ci|chore)(\([a-z0-9-]+\))?\!?:\ .+ ]]; then
      echo "conventional commit: ${sha}" >&2
      echo "    ${subject}" >&2
      failed=1
    fi
  done < <(git rev-list "${base}..HEAD")
  if [[ "$failed" -ne 0 ]]; then
    exit 1
  fi
  echo "sign-off and conventional subjects ok"
}

section "toolchain"
rustup component add rustfmt clippy
rustc --version

section "commit messages"
lint_commits

require_tool cargo-deny install_cargo_deny
require_tool reuse install_reuse

section "fmt"
cargo fmt --all -- --check

section "dependency direction"
cargo run --locked --package xtask -- check-deps

section "clippy"
cargo clippy --locked --workspace --all-targets -- -D warnings

section "software vulkan"
# The headless iced frame test asks wgpu for its CPU adapter. On Linux that
# is lavapipe, which the stock Rust image does not ship.
if [[ "${CI:-}" == "true" ]]; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y --no-install-recommends mesa-vulkan-drivers libvulkan1
  icd=""
  for candidate in \
    /usr/share/vulkan/icd.d/lvp_icd.x86_64.json \
    /usr/share/vulkan/icd.d/lvp_icd.json
  do
    if [[ -f "$candidate" ]]; then
      icd="$candidate"
      break
    fi
  done
  if [[ -z "$icd" ]]; then
    echo "lavapipe ICD was not installed" >&2
    exit 1
  fi
  # Use lavapipe only. A hardware ICD in the same package cannot open a
  # device on the GitLab runner, and that failure can hide the software one.
  export VK_DRIVER_FILES="$icd"
  export VK_ICD_FILENAMES="$icd"
  echo "lavapipe ICD: $icd"
else
  echo "local run uses the host Vulkan software adapter (mesa-vulkan-drivers)"
fi

section "test"
cargo test --locked --workspace --all-targets
cargo test --locked --workspace --doc

section "clap bundle"
# The in-process tests link the rlib. bundle only copies; it does not
# start another Cargo, which would deadlock inside `cargo run`.
cargo build --locked --package lethalis-plugin --lib
so="target/debug/liblethalis_plugin.so"
if [[ ! -f "$so" ]]; then
  echo "CLAP cdylib was not produced at ${so}" >&2
  exit 1
fi
if ! grep -q -a clap_entry "$so"; then
  echo "CLAP cdylib is missing the clap_entry symbol" >&2
  exit 1
fi
cargo run --locked --package xtask -- bundle
clap="target/debug/Lethalis.clap"
if [[ ! -f "$clap" ]]; then
  echo "Lethalis.clap was not written" >&2
  exit 1
fi
if [[ "$(basename "$clap")" != "Lethalis.clap" ]]; then
  echo "bundle file name is not Lethalis.clap" >&2
  exit 1
fi
if ! cmp -s "$so" "$clap"; then
  echo "Lethalis.clap is not a copy of the cdylib" >&2
  exit 1
fi
if ! grep -q -a "the editor is an embedded native window" "$clap"; then
  echo "Lethalis.clap was built without the editor" >&2
  exit 1
fi
echo "Lethalis.clap matches the cdylib and includes the editor"

install_cmake() {
  # clap-wrapper 0.18.0 sets CMP0149. CMake learned that policy in 3.27.
  # Bookworm ships 3.25, so the job uses the Kitware 3.28.6 binary.
  local version="3.28.6"
  if [[ -x .ci-tools/cmake/bin/cmake ]] \
    && .ci-tools/cmake/bin/cmake --version | grep -q "cmake version ${version}"; then
    return 0
  fi
  local archive
  archive="$(mktemp)"
  curl -fsSL --retry 3 -o "$archive" \
    "https://github.com/Kitware/CMake/releases/download/v${version}/cmake-${version}-linux-x86_64.tar.gz"
  rm -rf .ci-tools/cmake ".ci-tools/cmake-${version}-linux-x86_64"
  tar -xzf "$archive" -C .ci-tools
  rm -f "$archive"
  mv ".ci-tools/cmake-${version}-linux-x86_64" .ci-tools/cmake
}

section "vst3 and standalone"
# clap-wrapper 0.18.0 is fetched by the CMake project. The clone is not
# patched. AUv2 and the Windows toolchains are not configured here.
if [[ "${CI:-}" == "true" ]]; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y --no-install-recommends g++ pkg-config libx11-dev libasound2-dev xvfb xauth ca-certificates curl
  install_cmake
  export PATH="${ROOT}/.ci-tools/cmake/bin:${PATH}"
fi
cmake --version
cargo run --locked --package xtask -- wrap

section "validators"
# clap-validator 0.3.2 and pluginval 1.0.4, released binaries. The VST3
# SDK is the one wrap already fetched. Steinberg's validator is built
# from that tree; this section does not clone it again. Bundles stay
# unsigned. The Windows cross-compile is a different job.
if [[ "${CI:-}" == "true" ]]; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get install -y --no-install-recommends ninja-build unzip
fi
cargo run --locked --package xtask -- validate

section "cargo-deny"
cargo deny check

section "reuse"
reuse lint

section "licence text"
if ! cmp -s LICENSE LICENSES/GPL-3.0-or-later.txt; then
  echo "LICENSE and LICENSES/GPL-3.0-or-later.txt differ" >&2
  exit 1
fi
echo "LICENSE matches LICENSES/GPL-3.0-or-later.txt"

section "github gate"
if ! GITHUB_WINDOWS_X64=success GITHUB_WINDOWS_ARM64=success GITHUB_MACOS=success \
  bash tools/ci-github-gate.sh >/dev/null 2>&1; then
  echo "the gate rejected three successes" >&2
  exit 1
fi
if GITHUB_WINDOWS_X64=success GITHUB_WINDOWS_ARM64=failure GITHUB_MACOS=success \
  bash tools/ci-github-gate.sh >/dev/null 2>&1; then
  echo "the gate accepted a failed Windows ARM64 job" >&2
  exit 1
fi
if GITHUB_WINDOWS_X64=success GITHUB_MACOS=success \
  bash tools/ci-github-gate.sh >/dev/null 2>&1; then
  echo "the gate accepted a missing Windows ARM64 result" >&2
  exit 1
fi
bash tools/ci-macos-au.sh
bash tools/ci-windows-arm64-test.sh
echo "gate script and auval skip ok"

echo
echo "linux checks passed"
