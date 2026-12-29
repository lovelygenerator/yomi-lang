#!/bin/sh
# Builds yomi-wasm and writes the JavaScript bindings to src/pkg (needs wasm-bindgen-cli of the same version as the
# wasm-bindgen crate in Cargo.lock).
set -eu
cd "$(dirname "$0")/../.."
# Smaller wasm: size-optimized, with link-time optimization (only for this build)
CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  cargo build -p yomi-wasm --target wasm32-unknown-unknown --release --locked
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir playground/src/pkg target/wasm32-unknown-unknown/release/yomi_wasm.wasm

CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  cargo build -p yomi-diagram-wasm --target wasm32-unknown-unknown --release --locked
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir playground/src/pkg-diagram target/wasm32-unknown-unknown/release/yomi_diagram_wasm.wasm
