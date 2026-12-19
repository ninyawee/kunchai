#!/bin/bash
set -eu
cd "$(dirname "$0")"
src="${KUNCHAI_SRC:-$(cd ../.. && pwd)}"
(cd "$src"; git rev-parse HEAD)
export KUNCHAI_LEXICON="${KUNCHAI_LEXICON:-$src/data/lexicon.bin}"
test -f "$KUNCHAI_LEXICON" || { echo "Build data/lexicon.bin first" >&2; exit 1; }
cargo build --release --locked --manifest-path "$src/Cargo.toml" -p kunchai-ffi --target-dir "$PWD/build"
cc -O2 replay.c -I"$src/crates/ffi/include" build/release/libkunchai_ffi.a -ldl -lm -lpthread -o replay
cc layout.c -lxkbcommon -o layout
./layout > layout.txt
python3 bench.py
python3 travel.py
