#!/usr/bin/env bash
# Counts the VM's instructions for float and fixed work on QEMU's Cortex-M4F (src/bin/bench.rs). Instruction counts,
# not cycles on a real board.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --locked --features compiler --bin bench
qemu-system-arm -cpu cortex-m4 -machine mps2-an386 -nographic -icount shift=0 \
    -semihosting-config enable=on,target=native \
    -kernel target/thumbv7em-none-eabihf/release/bench
