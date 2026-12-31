//! Runs a Yomi script with the standard packages on a Cortex-M4F board, without `std`.
//!
//! The board reads `device.yomi` compiled on the PC by the build script (or, with the feature `compiler`, compiles it
//! itself), runs it, saves at a stop and resumes from the save, and checks the lines the script
//! showed. Output goes through semihosting, and the exit code tells whether the lines were the expected ones.
//!
//! `cargo run --release` or `cargo run --release --features compiler` (needs `qemu-system-arm`; see `README.md`)

#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use core::mem::MaybeUninit;

use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
use embedded_alloc::LlffHeap as Heap;
use panic_semihosting as _;
use yomi_core::{Input, Program, Registry, Timestamp, Value, Vm, VmConfig, Yield};

const EXPECTED: &[&str] = &[
    "temp-1 = 23",
    "error 12",
    "error 7",
    "due 2027-01-15",
    "gray #808080ff",
    "dice ok true",
    "width 12",
];

const HEAP_SIZE: usize = 1024 * 1024;

#[global_allocator]
static HEAP: Heap = Heap::empty();

#[entry]
fn main() -> ! {
    {
        static mut HEAP_MEM: [MaybeUninit<u8>; HEAP_SIZE] = [MaybeUninit::uninit(); HEAP_SIZE];
        // SAFETY: called once, before the first allocation, with memory used for nothing else
        #[expect(unsafe_code, reason = "ヒープには、始めに一度だけメモリを渡す")]
        unsafe {
            HEAP.init(&raw mut HEAP_MEM as usize, HEAP_SIZE)
        }
    }
    let code = match run() {
        Ok(lines) if lines == EXPECTED => {
            hprintln!("ok: {} lines", lines.len());
            debug::EXIT_SUCCESS
        }
        Ok(lines) => {
            hprintln!("unexpected lines: {:?}", lines);
            debug::EXIT_FAILURE
        }
        Err(e) => {
            hprintln!("error: {}", e);
            debug::EXIT_FAILURE
        }
    };
    loop {
        debug::exit(code);
    }
}

include!("registry.rs");

/// Limits for a board: the defaults are for a PC and allow far more memory than a board has.
fn small_limits() -> VmConfig {
    VmConfig::default()
        .max_cost_per_run(Some(100_000))
        .max_call_depth(8)
        .max_fibers(4)
        .max_value_bytes(16 * 1024)
        .max_total_bytes(Some(64 * 1024))
        .history_limit(8)
}

/// Runs the script and returns the lines it showed.
fn run() -> Result<Vec<String>, String> {
    let reg = registry()?;
    let bytes = program_bytes(&reg)?;
    let program = Program::from_bytes(&bytes, &reg).map_err(|e| format!("{e:?}"))?;
    hprintln!(
        "program: {} bytes, {} bytes of heap in use",
        bytes.len(),
        HEAP.used()
    );

    // A board without a clock leaves it out; `log` then records no time. The seed would come from a hardware source
    let config = small_limits()
        .clock(|| Timestamp::from_unix_millis(1_781_568_000_000))
        .seed(0x5eed);
    let mut vm = Vm::new(&program, &reg, config.clone()).map_err(|e| format!("{e:?}"))?;
    let mut lines = Vec::new();
    let mut saved = false;
    loop {
        match vm.run().map_err(|e| format!("{e:?}"))? {
            Yield::End => break,
            Yield::Stop { command, args, .. } if reg.command(command).name == "ui::say" => {
                if let Some(Value::Str(text)) = args.first() {
                    hprintln!("{}", text);
                    lines.push(String::from(&**text));
                }
                if !saved {
                    // Save at the first stop and go on from the save, as a board does across a power cycle
                    let save = vm.save().map_err(|e| format!("{e:?}"))?;
                    let (loaded, _report) = Vm::load(&program, &reg, config.clone(), &save)
                        .map_err(|e| format!("{e:?}"))?;
                    vm = loaded;
                    saved = true;
                    hprintln!("saved and loaded: {} bytes", save.len());
                }
                vm.resume(Input::Return(Value::Unit))
                    .map_err(|e| format!("{e:?}"))?;
            }
            other => return Err(format!("unexpected {other:?}")),
        }
    }
    hprintln!("finished: {} bytes of heap in use", HEAP.used());
    Ok(lines)
}

/// The program as bytes, compiled on the board.
#[cfg(feature = "compiler")]
fn program_bytes(reg: &Registry) -> Result<Vec<u8>, String> {
    let (program, _warnings) = yomi_core::compile(
        &[yomi_core::Source::core(
            "device",
            include_str!("device.yomi"),
        )],
        reg,
        &yomi_core::CompileOptions::default(),
    )
    .map_err(|d| format!("{d:?}"))?;
    program.to_bytes(reg).map_err(|e| format!("{e:?}"))
}

/// The program as bytes, compiled on the PC by the build script.
#[cfg(not(feature = "compiler"))]
fn program_bytes(_: &Registry) -> Result<Vec<u8>, String> {
    Ok(Vec::from(
        &include_bytes!(concat!(env!("OUT_DIR"), "/device.program"))[..],
    ))
}
