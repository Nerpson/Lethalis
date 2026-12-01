#!/bin/sh
# Build clap-wrapper 0.18.0 around the clack spike. AUv2 is Apple-only.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
wrapper=${CLAP_WRAPPER_SRC:-}
if [ -z "$wrapper" ]; then
    echo "Set CLAP_WRAPPER_SRC to a clap-wrapper 0.18.0 checkout" >&2
    exit 1
fi
build=${1:-"$root/spike/clack/target/clap-wrapper"}
cmake -S "$wrapper" -B "$build" -G Ninja \
    -DCLAP_WRAPPER_DOWNLOAD_DEPENDENCIES=ON \
    -DCLAP_WRAPPER_OUTPUT_NAME=LethalisSpikeClack \
    -DCLAP_WRAPPER_BUILD_STANDALONE=ON \
    -DCLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS=ON \
    -DCMAKE_BUILD_TYPE=Release
cmake --build "$build"
echo "VST3 and standalone are under $build. Point CLAP_PATH at the directory that holds LethalisSpikeClack.clap."
