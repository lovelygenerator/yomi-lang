//! Broken saves and persistent data that pass the checksums, and a
//! host that uses what still loads.

// Also compiled in the fuzzing tools, which are not `no_std`
use std::prelude::rust_2024::*;

use super::rng::Rng;
use yomi_core::{Input, LoadPolicy, Program, Registry, Value, Vm, VmConfig, Yield};

/// The length of the header, before the schema table.
const HEADER: usize = 32;
/// The length of the footer (a checksum).
const FOOTER: usize = 4;

/// Bytes that mean something in the saved form: numbers and lengths at their limits, and tags of `enum`s and `Option`s.
const PIECES: &[&[u8]] = &[
    &[0],
    &[1],
    &[2],
    &[0x7F],
    &[0x80, 0x01],
    &[0xFF, 0xFF, 0xFF, 0xFF, 0x07],
    &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F],
    &[0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
    &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
];

/// `bytes` with one to three places of its body (or, once in a while, of its schema table) changed, and the lengths and
/// checksums made to match again. `other` gives pieces to copy: another save of the same script.
pub fn broken(rng: &mut Rng, bytes: &[u8], other: &[u8]) -> Vec<u8> {
    let table = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
    let mut head = bytes[..HEADER].to_vec();
    let (mut schema, mut payload) = {
        let (s, p) = bytes[HEADER..bytes.len() - FOOTER].split_at(table);
        (s.to_vec(), p.to_vec())
    };
    for _ in 0..1 + rng.below(3) {
        if rng.chance(1, 12) {
            change(rng, &mut schema, other);
        } else {
            change(rng, &mut payload, other);
        }
    }
    head[20..24].copy_from_slice(&(schema.len() as u32).to_le_bytes());
    let mut out = [head, schema, payload, vec![0; FOOTER]].concat();
    super::reseal(&mut out);
    out
}

/// Changes one place.
fn change(rng: &mut Rng, part: &mut Vec<u8>, other: &[u8]) {
    let at = rng.below(part.len() + 1);
    let end = (at + 1 + rng.below(8)).min(part.len());
    match rng.below(8) {
        0 | 1 if at < part.len() => part[at] ^= 1 << rng.below(8),
        2 if at < part.len() => {
            part[at] = part[at].wrapping_add(if rng.chance(1, 2) { 1 } else { 255 })
        }
        3 if at < part.len() => _ = part.splice(at..at + 1, rng.pick(PIECES).iter().copied()),
        4 => _ = part.splice(at..at, rng.pick(PIECES).iter().copied()),
        5 => _ = part.drain(at..end),
        6 => {
            let copy = part[at..end].to_vec();
            part.splice(at..at, copy);
        }
        _ => {
            let from = rng.below(other.len());
            let to = (from + 1 + rng.below(24)).min(other.len());
            part.splice(at..end, other[from..to].iter().copied());
        }
    }
}

/// Loads broken bytes with both policies and, when they load, uses the VM in every way a host does. Nothing may panic, and
/// what was loaded can be saved and loaded again. Whether anything loaded.
pub fn use_broken_save(
    program: &Program,
    registry: &Registry,
    config: &VmConfig,
    bytes: &[u8],
) -> bool {
    let _ = (
        yomi_core::pending_stop(bytes),
        yomi_core::pending_stops(bytes),
    );
    let mut loaded = false;
    for policy in [LoadPolicy::Strict, LoadPolicy::Lenient] {
        let with = config.clone().load_policy(policy);
        let Ok((mut vm, _)) = Vm::load(program, registry, with, bytes) else {
            continue;
        };
        loaded = true;
        use_vm(program, registry, config, &mut vm);
    }
    loaded
}

/// The same with persistent data: put into a VM that runs, and given with the settings.
pub fn use_broken_persistent(
    program: &Program,
    registry: &Registry,
    config: &VmConfig,
    bytes: &[u8],
) -> bool {
    let given = config.clone().persistent_data(bytes.to_vec());
    let from_settings = Vm::new(program, registry, given).map(|mut vm| {
        use_vm(program, registry, config, &mut vm);
    });
    let Ok(mut vm) = Vm::new(program, registry, config.clone()) else {
        return from_settings.is_ok();
    };
    let _ = vm.run();
    let put = vm.load_persistent(bytes).is_ok();
    use_vm(program, registry, config, &mut vm);
    from_settings.is_ok() || put
}

/// Looks at `vm`, saves it, goes back and forward, and runs it for some stop points.
fn use_vm<'a>(program: &'a Program, registry: &'a Registry, config: &VmConfig, vm: &mut Vm<'a>) {
    for turn in 0..12 {
        let _ = (vm.variables(), vm.fibers(), vm.history().len());
        if let Ok(bytes) = vm.save() {
            let config = config.clone().load_policy(LoadPolicy::Lenient);
            let again = Vm::load(program, registry, config, &bytes).err();
            assert!(
                again.is_none(),
                "saved, but cannot be loaded again: {again:?}"
            );
        }
        let _ = vm.save_persistent();
        if let Ok(snapshot) = vm.snapshot() {
            vm.restore(&snapshot).expect("a snapshot of the same VM");
        }
        let _ = vm.reload(program).map(|_| ());
        if turn == 5
            && let Some(f) = vm.fibers().last().copied()
        {
            let _ = vm.cancel_fiber(f);
        }
        if vm.is_stopped() {
            for y in vm.waiting() {
                let Yield::Stop { fiber, .. } = y else {
                    continue;
                };
                let _ = [
                    Value::Unit,
                    Value::Int(1),
                    Value::Bool(true),
                    Value::Float(0.5),
                    Value::Str("a".into()),
                ]
                .into_iter()
                .any(|v| vm.resume_fiber(fiber, Input::Return(v)).is_ok());
            }
        }
        if !matches!(vm.run(), Ok(Yield::Stop { .. })) {
            let _ = (vm.variables(), vm.save(), vm.save_persistent());
            break;
        }
    }
}
