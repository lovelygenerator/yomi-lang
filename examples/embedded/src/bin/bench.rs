//! Counts the instructions the VM runs for the same work in `float` and in `fixed` on a Cortex-M4F.
//!
//! Run with `bench.sh`: QEMU's `-icount shift=0` makes each instruction one nanosecond of the board's time, and SysTick
//! (25 MHz on MPS2 AN386) counts that time, so one tick is 40 instructions. These are instruction counts, not cycles on
//! a real board (QEMU does not model the pipeline, the FPU's or the flash's waits).

#![no_std]
#![no_main]

extern crate alloc;

use alloc::{format, string::String, vec::Vec};
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU32, Ordering};

use cortex_m::peripheral::{SYST, syst::SystClkSource};
use cortex_m_rt::{entry, exception};
use cortex_m_semihosting::{debug, hprintln};
use embedded_alloc::LlffHeap as Heap;
use panic_semihosting as _;
use yomi_core::{Registry, Value, Vm, VmConfig, Yield};

const HEAP_SIZE: usize = 1024 * 1024;
const RELOAD: u32 = 0x00FF_FFFF;
/// Instructions per SysTick tick: 1 ns per instruction, 40 ns per tick at 25 MHz.
const PER_TICK: u64 = 40;

#[global_allocator]
static HEAP: Heap = Heap::empty();

static WRAPS: AtomicU32 = AtomicU32::new(0);

#[exception]
fn SysTick() {
    WRAPS.fetch_add(1, Ordering::Relaxed);
}

include!("../registry.rs");

/// The ticks since SysTick started (the counter counts down from `RELOAD`).
fn now() -> u64 {
    loop {
        let before = WRAPS.load(Ordering::Relaxed);
        let v = SYST::get_current();
        if WRAPS.load(Ordering::Relaxed) == before {
            return u64::from(before) * (u64::from(RELOAD) + 1) + u64::from(RELOAD - v);
        }
    }
}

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
    let mut p = cortex_m::Peripherals::take().expect("peripherals");
    p.SYST.set_clock_source(SystClkSource::Core);
    p.SYST.set_reload(RELOAD);
    p.SYST.clear_current();
    p.SYST.enable_interrupt();
    p.SYST.enable_counter();
    let code = match run() {
        Ok(()) => debug::EXIT_SUCCESS,
        Err(e) => {
            hprintln!("error: {}", e);
            debug::EXIT_FAILURE
        }
    };
    loop {
        debug::exit(code);
    }
}

/// Instructions to run `call` (a `fn` of `bench.yomi` taking the count), and the value it returned.
fn measure(reg: &Registry, call: &str, n: i64) -> Result<(u64, String), String> {
    let src = format!(
        "{}\nlabel start {{\n    let r = {call}({n})\n    @ui::say(\"${{r}}\")\n}}\n",
        include_str!("../bench.yomi")
    );
    let (program, _) = yomi_core::compile(
        &[yomi_core::Source::core("bench", &src)],
        reg,
        &yomi_core::CompileOptions::default(),
    )
    .map_err(|d| format!("{d:?}"))?;
    let config = VmConfig::default().max_cost_per_run(None);
    let mut vm = Vm::new(&program, reg, config).map_err(|e| format!("{e:?}"))?;
    let start = now();
    let got = vm.run().map_err(|e| format!("{e:?}"))?;
    let ticks = now() - start;
    match got {
        Yield::Stop { args, .. } => match args.first() {
            Some(Value::Str(s)) => Ok((ticks * PER_TICK, String::from(&**s))),
            other => Err(format!("{other:?}")),
        },
        other => Err(format!("{other:?}")),
    }
}

fn run() -> Result<(), String> {
    let reg = registry()?;
    const N: i64 = 2000;
    let (base, _) = measure(&reg, "empty_loop", N)?;
    let mut rows: Vec<(&str, u64, String)> = Vec::new();
    for call in ["float_arith", "fixed_arith", "float_work", "fixed_work"] {
        let (count, value) = measure(&reg, call, N)?;
        rows.push((call, count, value));
    }
    hprintln!(
        "instructions for {} iterations (the empty loop: {} per iteration)",
        N,
        base / N as u64
    );
    for (call, count, value) in rows {
        let per = count.saturating_sub(base) / N as u64;
        hprintln!(
            "{}: {} per iteration (total {}, result {})",
            call,
            per,
            count,
            value
        );
    }
    Ok(())
}
