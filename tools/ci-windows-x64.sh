#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
# SPDX-FileCopyrightText: 2026 The Lethalis contributors
#
# SPDX-License-Identifier: GPL-3.0-or-later

# Cross-compile the Windows x64 VST3 on the Linux runner.
# This job is separate from tools/ci-linux.sh. It does not run validators.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

export PATH="${ROOT}/.ci-tools/bin:${ROOT}/.ci-tools/cmake/bin:${PATH}"
export XWIN_CACHE_DIR="${ROOT}/.ci-tools/xwin-base"
export DEBIAN_FRONTEND=noninteractive

section() {
  printf '\n== %s ==\n' "$1"
}

clang_is_new_enough() {
  local version
  version="$(clang --version 2>/dev/null | head -1 || true)"
  # The MSVC STL shipped with the current xwin CRT rejects Clang older than 19.
  [[ "$version" =~ clang\ version\ (19|[2-9][0-9]) ]]
}

install_cmake() {
  local version="3.28.6"
  if [[ -x .ci-tools/cmake/bin/cmake ]] \
    && .ci-tools/cmake/bin/cmake --version | grep -q "cmake version ${version}"; then
    return 0
  fi
  if command -v cmake >/dev/null 2>&1 \
    && cmake --version | head -1 | grep -Eq 'version 3\.(2[7-9]|[3-9][0-9])|version [4-9]'; then
    return 0
  fi
  local archive
  archive="$(mktemp)"
  curl -fsSL --retry 3 -o "$archive" \
    "https://github.com/Kitware/CMake/releases/download/v${version}/cmake-${version}-linux-x86_64.tar.gz"
  mkdir -p .ci-tools
  rm -rf .ci-tools/cmake ".ci-tools/cmake-${version}-linux-x86_64"
  tar -xzf "$archive" -C .ci-tools
  rm -f "$archive"
  mv ".ci-tools/cmake-${version}-linux-x86_64" .ci-tools/cmake
}

install_llvm() {
  if clang_is_new_enough && command -v lld-link >/dev/null && command -v llvm-lib >/dev/null \
    && command -v llvm-rc >/dev/null; then
    return 0
  fi
  if [[ "${CI:-}" == "true" ]]; then
    local codename
    codename="$(. /etc/os-release && printf '%s' "${VERSION_CODENAME}")"
    curl -fsSL --retry 3 https://apt.llvm.org/llvm-snapshot.gpg.key \
      -o /etc/apt/trusted.gpg.d/apt.llvm.org.asc
    printf 'deb http://apt.llvm.org/%s/ llvm-toolchain-%s-19 main\n' \
      "$codename" "$codename" > /etc/apt/sources.list.d/llvm-19.list
    apt-get update -qq
    apt-get install -y --no-install-recommends clang-19 lld-19 llvm-19
  fi
  if ! command -v clang-19 >/dev/null; then
    echo "Clang 19 is required. The MSVC STL from xwin rejects older Clang." >&2
    exit 1
  fi
  export PATH="${ROOT}/.ci-tools/bin:${PATH}"
}

install_cargo_xwin() {
  local version="0.25.0"
  if [[ -x .ci-tools/bin/cargo-xwin ]] \
    && .ci-tools/bin/cargo-xwin --version | grep -q "cargo-xwin ${version}"; then
    return 0
  fi
  local archive
  archive="$(mktemp)"
  curl -fsSL --retry 3 -o "$archive" \
    "https://github.com/rust-cross/cargo-xwin/releases/download/v${version}/cargo-xwin-v${version}.x86_64-unknown-linux-musl.tar.gz"
  mkdir -p .ci-tools/bin
  tar -xzf "$archive" -C .ci-tools/bin
  rm -f "$archive"
  chmod +x .ci-tools/bin/cargo-xwin
}

wine_loader() {
  if [[ -x /usr/bin/wine ]]; then
    printf '%s' /usr/bin/wine
  elif [[ -x /usr/lib/wine/wine64 ]]; then
    printf '%s' /usr/lib/wine/wine64
  else
    return 1
  fi
}

to_wine_path() {
  local path="$1"
  path="${path//\//\\}"
  printf 'Z:%s' "$path"
}

prove_windows_vst3_factory() {
  local wine probe module bundled prefix output status
  wine="$(wine_loader)" || {
    echo "wine is required to load the Windows VST3" >&2
    exit 1
  }
  if ! command -v x86_64-w64-mingw32-gcc >/dev/null; then
    echo "x86_64-w64-mingw32-gcc is required to build the VST3 probe" >&2
    exit 1
  fi
  if ! command -v xvfb-run >/dev/null; then
    echo "xvfb-run is required to load the Windows VST3" >&2
    exit 1
  fi
  probe="${ROOT}/.ci-tools/windows-vst3-factory.exe"
  x86_64-w64-mingw32-gcc -O2 -o "$probe" "${ROOT}/tools/windows-vst3-factory.c"
  module="${ROOT}/dist/windows-x64/Lethalis.vst3/Contents/x86_64-win/Lethalis.vst3"
  bundled="${ROOT}/dist/windows-x64/Lethalis.vst3/Contents/x86_64-win/Lethalis.clap"
  if [[ ! -f "$module" || ! -f "$bundled" ]]; then
    echo "Windows bundle is missing the module or the CLAP beside it" >&2
    exit 1
  fi
  prefix="${ROOT}/.ci-tools/wine-vst3"
  rm -rf "$prefix"
  export WINEPREFIX="$prefix"
  export WINEDEBUG=-all
  export WINEDLLOVERRIDES="mscoree,mshtml="
  xvfb-run -a "$wine" wineboot --init >/dev/null
  # Bookworm's Wine 8 ships vcruntime140.dll as a builtin and does not copy
  # it into the prefix. The CLAP imports that DLL. Wine 9 copies it itself.
  copy_wine_builtin() {
    local name="$1"
    local src
    src="$(find /usr/lib -path "*/x86_64-windows/${name}" -print -quit)"
    if [[ -z "$src" ]]; then
      echo "Wine builtin ${name} was not found" >&2
      exit 1
    fi
    cp "$src" "${prefix}/drive_c/windows/system32/${name}"
  }
  copy_wine_builtin vcruntime140.dll
  copy_wine_builtin vcruntime140_1.dll

  load_log="${ROOT}/.ci-tools/vst3-load.log"
  rm -f "$load_log"
  export LETHALIS_VST3_LOAD_LOG="$(to_wine_path "$load_log")"
  # DLL load traces stay on stderr, so a missing import shows up in the job log.
  export WINEDEBUG=+loaddll

  run_probe() {
    set +e
    output="$(xvfb-run -a "$wine" "$probe" "$(to_wine_path "$module")")"
    status=$?
    set -e
    printf '%s\n' "$output"
    if [[ -f "$load_log" ]]; then
      echo "---- vst3 load log ----"
      cat "$load_log"
      echo "----"
    fi
  }

  # The CLAP at the artifact root stays. Only the file beside the module
  # is hidden, which is the path the exported entry loads.
  mv "$bundled" "${bundled}.aside"
  run_probe
  mv "${bundled}.aside" "$bundled"
  if [[ "$status" -eq 0 ]]; then
    echo "VST3 factory succeeded without the CLAP beside the module" >&2
    exit 1
  fi
  echo "factory is null without the bundled CLAP (exit ${status})"

  run_probe
  if [[ "$status" -ne 0 ]]; then
    echo "VST3 factory failed with the CLAP beside the module (exit ${status})" >&2
    exit 1
  fi
  if ! printf '%s\n' "$output" | grep -q 'vendor=Nerpson'; then
    echo "VST3 factory did not report vendor Nerpson" >&2
    exit 1
  fi
  echo "factory reports Nerpson with no CLAP install"
}

link_clang_cl() {
  mkdir -p .ci-tools/bin
  local clang_bin lld_bin lib_bin rc_bin
  clang_bin="$(command -v clang-19 || command -v clang)"
  lld_bin="$(command -v lld-link-19 || command -v lld-link)"
  lib_bin="$(command -v llvm-lib-19 || command -v llvm-lib)"
  rc_bin="$(command -v llvm-rc-19 || command -v llvm-rc)"
  ln -sfn "$clang_bin" .ci-tools/bin/clang
  ln -sfn "${clang_bin}" .ci-tools/bin/clang-cl
  ln -sfn "$lld_bin" .ci-tools/bin/lld-link
  ln -sfn "$lib_bin" .ci-tools/bin/llvm-lib
  ln -sfn "$rc_bin" .ci-tools/bin/llvm-rc
}

section "tools"
if [[ "${CI:-}" == "true" ]]; then
  apt-get update -qq
    apt-get install -y --no-install-recommends \
      ca-certificates curl xz-utils ninja-build pkg-config \
      wine64 xvfb xauth g++-mingw-w64-x86-64
fi
install_cmake
install_llvm
install_cargo_xwin
link_clang_cl
cmake --version | head -1
clang-cl --version | head -1
cargo-xwin --version

section "rust target"
rustup target add x86_64-pc-windows-msvc
rustup component add llvm-tools

section "windows cdylib"
cargo xwin build --locked --release --target x86_64-pc-windows-msvc \
  --package lethalis-plugin --lib \
  --xwin-arch x86_64 \
  --cross-compiler clang-cl \
  --xwin-cache-dir "${XWIN_CACHE_DIR}"

section "windows vst3"
cargo run --locked --package xtask -- wrap-windows

section "windows vst3 factory"
# The wrapper used to return a null factory unless Lethalis.clap was already
# in a CLAP search path. The bundle now carries that file beside the module,
# and the module exports clap_entry. This load does not install a CLAP.
prove_windows_vst3_factory

echo
echo "Windows x64 artifact: dist/windows-x64"
