#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Build and check the clack + clap-wrapper shell on spike/plugin-framework.
# The spike is not merged. ADR-0002 stays proposed until this has run on
# Windows and macOS. AUv2 codes are clap-wrapper's defaults (aumu / gWrp /
# clAd), not the product codes in ADR-0003.
#
# Usage: ci-spike-clack.sh <spike repo root>

set -euo pipefail

spike=$(CDPATH= cd -- "${1:?spike root}" && pwd)
cd "$spike"

if [[ -f "${HOME}/.cargo/env" ]]; then
  # shellcheck disable=SC1091
  source "${HOME}/.cargo/env"
fi

rustup toolchain install 1.100.1 --profile minimal
rustup default 1.100.1

echo "== clack tests =="
cargo test --locked --release --manifest-path spike/clack/Cargo.toml

echo "== clack CLAP =="
host=$(uname -s)
case "$host" in
  Darwin)
    export MACOSX_DEPLOYMENT_TARGET=12.0
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    cargo build --locked --release --manifest-path spike/clack/Cargo.toml --target aarch64-apple-darwin
    cargo build --locked --release --manifest-path spike/clack/Cargo.toml --target x86_64-apple-darwin
    clap_dir="${spike}/spike/clack/target/clap"
    mkdir -p "$clap_dir"
    lipo -create -output "${clap_dir}/LethalisSpikeClack.clap" \
      "${spike}/spike/clack/target/aarch64-apple-darwin/release/liblethalis_spike_clack.dylib" \
      "${spike}/spike/clack/target/x86_64-apple-darwin/release/liblethalis_spike_clack.dylib"
    ;;
  MINGW*|MSYS*|CYGWIN*)
    cargo build --locked --release --manifest-path spike/clack/Cargo.toml
    clap_dir="${spike}/spike/clack/target/release"
    cp -f "${clap_dir}/lethalis_spike_clack.dll" "${clap_dir}/LethalisSpikeClack.clap"
    ;;
  *)
    echo "ci-spike-clack.sh is for Windows and macOS runners (uname=${host})" >&2
    exit 2
    ;;
esac

echo "== probe =="
export CLAP_PATH="$clap_dir"
cargo run --locked --release --manifest-path spike/probe/Cargo.toml -- \
  clack "${clap_dir}/LethalisSpikeClack.clap"

echo "== clap-wrapper 0.18.0 =="
wrapper="${spike}/spike/clack/target/clap-wrapper-src"
build="${spike}/spike/clack/target/clap-wrapper-build"
if [[ ! -f "${wrapper}/CMakeLists.txt" ]]; then
  git clone --depth 1 --branch v0.18.0 https://github.com/free-audio/clap-wrapper.git "$wrapper"
fi

cmake_args=(
  -S "$wrapper"
  -B "$build"
  -DCLAP_WRAPPER_DOWNLOAD_DEPENDENCIES=ON
  -DCLAP_WRAPPER_OUTPUT_NAME=LethalisSpikeClack
  -DCLAP_WRAPPER_BUILD_STANDALONE=ON
  -DCLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS=ON
  -DCMAKE_BUILD_TYPE=Release
)
if [[ "$host" == "Darwin" ]]; then
  cmake_args+=(
    -DCLAP_WRAPPER_BUILD_AUV2=ON
    -DCLAP_WRAPPER_COPY_AFTER_BUILD=ON
    -DCMAKE_OSX_DEPLOYMENT_TARGET=12.0
    -DCMAKE_OSX_ARCHITECTURES=arm64\;x86_64
  )
fi
cmake "${cmake_args[@]}"
cmake --build "$build" --config Release

if [[ "$host" == "Darwin" ]]; then
  echo "== auval (spike codes aumu / gWrp / clAd) =="
  auval -v aumu gWrp clAd
fi

echo "clack shell ok"
