//! Bit operators, integer literals in other radixes, the bit methods of `int` and the operator traits for them.

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm,
    VmConfig, VmErrorKind, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
}

fn run(src: &str) -> Result<Vec<String>, VmErrorKind> {
    let reg = registry();
    let (p, _) = compile(src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().map_err(|e| e.kind)? {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return Ok(out),
        }
    }
}

fn in_start(body: &str) -> String {
    format!("label start {{\n{body}\n    end\n}}\n")
}

fn said(body: &str) -> Vec<String> {
    run(&in_start(body)).unwrap()
}

fn errors(src: &str) -> Vec<DiagCode> {
    match compile(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

// @spec: op.bitwise
#[test]
fn operators_on_int_and_bool() {
    let out = said(
        r#"    let a = 0b1100
    let b = 0b1010
    @ui::say("${a & b} ${a | b} ${a ^ b} ${!0} ${!a} ${1 << 63} ${-8 >> 1}")
    @ui::say("${true & false} ${true | false} ${true ^ true} ${!true}")"#,
    );
    assert_eq!(
        out,
        [
            "8 14 6 -1 -13 -9223372036854775808 -4",
            "false true false false"
        ]
    );
}

#[test]
fn precedence_follows_rust() {
    let out = said(
        r#"    @ui::say("${1 + 2 << 1} ${1 | 2 == 3} ${6 & 3 ^ 1} ${1 | 2 & 0} ${-1 >> 1 + 1}")"#,
    );
    assert_eq!(out, ["6 true 3 1 -1"]);
}

// @spec: number.int
#[test]
fn literals_in_other_radixes() {
    let out = said(
        r#"    @ui::say("${0xFF} ${0xff_ff} ${0o17} ${0b_1010} ${0x7FFF_FFFF_FFFF_FFFF} ${-0x10}")"#,
    );
    assert_eq!(out, ["255 65535 15 10 9223372036854775807 -16"]);
    for bad in ["0x", "0x_", "0b102", "0o8", "0xFFFF_FFFF_FFFF_FFFF", "0x1_"] {
        assert_eq!(
            errors(&in_start(&format!("    let n = {bad}"))),
            [DiagCode::InvalidNumber],
            "{bad}"
        );
    }
}

#[test]
fn compound_assignments() {
    let out = said(
        r#"    let mut x = 1
    x <<= 3
    x |= 1
    x ^= 0xF
    x &= !1
    x >>= 1
    let mut f = true
    f &= false
    f |= true
    let mut xs = [1, 2]
    xs[0] <<= 2
    @ui::say("${x} ${f} ${xs}")"#,
    );
    assert_eq!(out, ["3 true [4, 2]"]);
}

#[test]
fn constants_use_bit_operators() {
    let src = "const MASK = 0xF0 | 1 << 2\nconst FLIP = !0 ^ 1\n\nlabel start {\n    @ui::say(\"${MASK} ${FLIP}\")\n    end\n}\n";
    assert_eq!(run(src).unwrap(), ["244 -2"]);
    assert_eq!(
        errors("const BAD = 1 << 64\n\nlabel start {\n    end\n}\n"),
        [DiagCode::ConstEvalFailed]
    );
}

#[test]
fn bit_methods_of_int() {
    let out = said(
        r#"    @ui::say("${(-1).count_ones()} ${1.leading_zeros()} ${0.trailing_zeros()} ${8.trailing_zeros()}")
    @ui::say("${1.rotate_right(1)} ${1.rotate_left(65)} ${1.wrapping_shl(65)} ${(-16).wrapping_shr(2)} ${(-1).unsigned_shr(60)}")"#,
    );
    assert_eq!(out, ["64 63 64 3", "-9223372036854775808 2 2 -4 15"]);
}

// @spec: op.shift
#[test]
fn shift_amounts_out_of_range_are_runtime_errors() {
    for (expr, amount) in [
        ("1 << n", 64),
        ("1 >> n", 64),
        ("1 << -n", -64),
        ("1.unsigned_shr(n)", 64),
        ("1.rotate_left(-n)", -64),
    ] {
        assert_eq!(
            run(&in_start(&format!("    let n = 64\n    let v = {expr}"))),
            Err(VmErrorKind::InvalidShift { amount }),
            "{expr}"
        );
    }
}

#[test]
fn unsigned_rem_reads_the_number_as_unsigned() {
    let out = said(
        r#"    @ui::say("${(-1).unsigned_rem(10)} ${int::MIN.unsigned_rem(int::MAX)} ${7.unsigned_rem(3)} ${(-1).unsigned_rem(1)}")"#,
    );
    let first = u64::MAX % 10;
    assert_eq!(out, [format!("{first} 1 1 0")]);
    for (n, error) in [
        ("0", VmErrorKind::DivisionByZero),
        ("-3", VmErrorKind::NegativeDivisor { n: -3 }),
    ] {
        let src = in_start(&format!("    let n = {n}\n    let v = 5.unsigned_rem(n)"));
        assert_eq!(run(&src), Err(error), "{n}");
    }
}

// @spec: op.bitwise-wrong-type
#[test]
fn misuse_is_reported() {
    for (body, code) in [
        ("let a = 1.5 & 2.5", DiagCode::InvalidOperation),
        ("let a = true << 1", DiagCode::InvalidOperation),
        ("let a = \"a\" | \"b\"", DiagCode::InvalidOperation),
        ("let a = 1 & true", DiagCode::TypeMismatch),
    ] {
        assert_eq!(errors(&in_start(&format!("    {body}"))), [code], "{body}");
    }
}

// @spec: op-trait.list
#[test]
fn operator_traits_for_bits() {
    let src = r#"struct Flags { bits: int }

impl BitOr for Flags {
    type Output = Flags
    fn bitor(self, rhs: Flags) -> Flags {
        return Flags { bits: self.bits | rhs.bits }
    }
}

impl Shl<int> for Flags {
    type Output = Flags
    fn shl(self, rhs: int) -> Flags {
        return Flags { bits: self.bits << rhs }
    }
}

impl Not for Flags {
    type Output = Flags
    fn not(self) -> Flags {
        return Flags { bits: !self.bits }
    }
}

label start {
    let mut f = Flags { bits: 1 } | Flags { bits: 4 }
    f |= Flags { bits: 8 }
    @ui::say("${f.bits} ${(f << 1).bits} ${(!f).bits}")
    end
}
"#;
    assert_eq!(run(src).unwrap(), ["13 26 -14"]);
}
