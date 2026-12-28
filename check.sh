#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo fmt --all --check
sh build_logic.sh
cargo clippy --locked --workspace --all-targets --release -- -D warnings
cargo test --locked --workspace --release
