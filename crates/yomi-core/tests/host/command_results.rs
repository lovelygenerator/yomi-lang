//! A command's return value follows the rules of script values (`spec/host/02-registry.md`, 2.4): floats are finite with
//! `-0.0` read as `0.0`, and the size limit holds for strings inside every kind of
//! nesting and for the value as a whole.

use yomi_core::{
    CommandError, Ctx, Package, PackageReg, Registry, Source, Value, Vm, VmConfig, VmErrorKind,
};

struct Out;

impl Package for Out {
    const NAME: &'static str = "out";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query(
            "out::float",
            |_: &Ctx<Out>, nan: bool| -> Result<(f64, i64), CommandError> {
                Ok((if nan { f64::NAN } else { -0.0 }, 1))
            },
        );
        reg.query(
            "out::text",
            |_: &Ctx<Out>, n: i64| -> Result<(String,), CommandError> {
                Ok(("a".repeat(n as usize),))
            },
        );
        reg.query("out::numbers", |_: &Ctx<Out>, n: i64| -> Vec<i64> {
            (0..n).collect()
        });
    }
}

fn run(src: &str, cfg: VmConfig) -> Result<Vm<'static>, VmErrorKind> {
    let mut reg = Registry::new();
    reg.package::<Out>().unwrap();
    let reg: &'static Registry = Box::leak(Box::new(reg));
    let (prog, _) = yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    let prog: &'static yomi_core::Program = Box::leak(Box::new(prog));
    let mut vm = Vm::new(prog, reg, cfg).unwrap();
    match vm.run() {
        Ok(_) => Ok(vm),
        Err(e) => Err(e.kind),
    }
}

#[test]
fn negative_zero_inside_a_tuple_is_read_as_zero() {
    let src = "use out\nsave var t: (float, int) = (1.0, 0)\nlabel start {\n    t = out::float(false)\n}\n";
    let vm = run(src, VmConfig::default()).unwrap();
    let Value::Tuple(t) = &vm.variables()[0].value else {
        panic!("tuple");
    };
    let Value::Float(x) = t.values()[0] else {
        panic!("float");
    };
    assert_eq!(x.to_bits(), 0.0f64.to_bits());
}

#[test]
fn nan_inside_a_tuple_is_a_runtime_error() {
    let src = "use out\nlabel start {\n    let t = out::float(true)\n}\n";
    assert_eq!(
        run(src, VmConfig::default()).err(),
        Some(VmErrorKind::NonFiniteFloat)
    );
}

#[test]
fn strings_inside_a_tuple_count_toward_the_size_limit() {
    let src = "use out\nlabel start {\n    let t = out::text(4096)\n}\n";
    assert!(run(src, VmConfig::default()).is_ok());
    let small = VmConfig::default().max_value_bytes(1024);
    assert_eq!(run(src, small).err(), Some(VmErrorKind::ValueTooLarge));
}

// @spec: limit.value-bytes
#[test]
fn a_list_over_the_size_limit_is_a_runtime_error() {
    // Not put in a variable: the size is checked when the command returns
    let of = |n: usize| {
        let src = format!("use out\nlabel start {{\n    let n = out::numbers({n}).len()\n}}\n");
        run(&src, VmConfig::default().max_value_bytes(1024)).err()
    };
    // 24 bytes, and 8 for each element
    assert_eq!(of(125), None);
    assert_eq!(of(126), Some(VmErrorKind::ValueTooLarge));
}
