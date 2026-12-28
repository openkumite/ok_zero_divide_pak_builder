//! Keep the embedded logic in sync for both cargo run and the installable module.
use std::process::Command;

fn main() {
    for path in ["game", "build_logic.sh", "Cargo.toml", "Cargo.lock", "logic/zd.wasm"] {
        println!("cargo::rerun-if-changed={path}");
    }
    let made = Command::new("sh")
        .arg("build_logic.sh")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("CLIPPY_ARGS")
        .status();
    assert!(
        made.is_ok_and(|s| s.success()),
        "building the game's logic requires sh and rustup target add wasm32-wasip1"
    );
}
