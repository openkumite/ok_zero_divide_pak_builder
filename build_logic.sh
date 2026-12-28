#!/bin/sh
# Also run from build.rs. Use a separate target directory to avoid the parent Cargo process's lock.
set -eu
cd "$(dirname "$0")"
rustup target add wasm32-wasip1 >/dev/null 2>&1 || true
export CARGO_TARGET_DIR="$PWD/target/logic"
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --locked --profile dist --target wasm32-wasip1 -p zd_pak
built="$CARGO_TARGET_DIR/wasm32-wasip1/dist/zd_pak.wasm"
mkdir -p logic
cmp -s "$built" logic/zd.wasm || cp "$built" logic/zd.wasm
