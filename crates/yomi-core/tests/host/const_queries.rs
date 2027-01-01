//! Constant query commands (`PackageReg::query_const`): calls in constant expressions, in `const fn` bodies, in ordinary
//! expressions, and through declaration files.

use yomi_core::{
    CommandError, Ctx, Package, PackageReg, Registry, Source, Value, Vm, VmConfig, Yield,
};

struct Num;

impl Package for Num {
    const NAME: &'static str = "num";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query_const("num::twice", |n: i64| n * 2)
            .param_names(&["n"]);
        reg.query_const("num::add", |a: i64, b: i64| a + b)
            .param_names(&["a", "b"])
            .defaults(&[("b", Value::Int(10))]);
        reg.query_const("num::checked", |n: i64| -> Result<i64, CommandError> {
            if n < 0 {
                return Err(CommandError::with_code("num.negative", [("n", n.into())]));
            }
            Ok(n)
        })
        .param_names(&["n"]);
        reg.query_const("num::many", |n: i64| vec![0i64; n.max(0) as usize])
            .param_names(&["n"]);
        reg.query("num::state", |_: &Ctx<Num>| 7i64);
        reg.query_const("num::weigh", |a: i64, b: i64, c: i64, d: i64, e: i64| {
            a + 10 * b + 100 * c + 1000 * d + 10000 * e
        });
    }
}

fn registry() -> Registry {
    let mut reg = Registry::new();
    reg.stop::<(i64,), ()>("ui::show").unwrap();
    reg.package::<Num>().unwrap();
    reg
}

fn compiled(reg: &Registry, src: &str) -> Result<i64, Vec<String>> {
    let prog = match yomi_core::compile(&[Source::core("main", src)], reg, &Default::default()) {
        Ok((p, _)) => p,
        Err(diags) => {
            return Err(diags
                .iter()
                .map(|d| {
                    let args: Vec<String> =
                        d.args.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
                    format!(
                        "{}:{} {} {}",
                        d.line,
                        d.col,
                        d.code.as_str(),
                        args.join(" ")
                    )
                })
                .collect());
        }
    };
    let mut vm = Vm::new(&prog, reg, VmConfig::default()).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Int(n)] => Ok(*n),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn run(decls: &str, expr: &str) -> Result<i64, Vec<String>> {
    let src = format!("use num\n{decls}\nlabel start {{\n    @ui::show({expr})\n}}\n");
    compiled(&registry(), &src)
}

// @spec: command-reg.query-const command-kind.query-const command-reg.query-in-const
#[test]
fn constant_queries_work_in_constant_expressions() {
    assert_eq!(run("const A = num::twice(21)", "A"), Ok(42));
    assert_eq!(run("const A = num::add(1)", "A"), Ok(11));
    assert_eq!(run("const A = num::add(a: 1, b: 2)", "A"), Ok(3));
    assert_eq!(
        run("const A = num::add(b: 2, a: 1)", "A"),
        Err(vec![
            "2:26 argument_out_of_order name=Str(\"num::add\") arg=Str(\"a\")".into()
        ])
    );
    assert_eq!(
        run("const A: int = num::twice(num::add(1, 2)) + 1", "A"),
        Ok(7)
    );
    assert_eq!(run("save var a: int = num::twice(4)", "a"), Ok(8));
    assert_eq!(
        run(
            "fn f(x: int = num::twice(3)) -> int {\n    return x\n}",
            "f()"
        ),
        Ok(6)
    );
}

#[test]
fn constant_queries_are_ordinary_queries_in_expressions() {
    assert_eq!(run("", "num::twice(5) + num::state()"), Ok(17));
}

#[test]
fn constant_query_failures_and_limits_are_compile_errors() {
    assert_eq!(
        run("const A = num::checked(-1)", "A"),
        Err(vec![
            "2:11 const_eval_failed error=Str(\"num.negative\") n=Int(-1)".into()
        ])
    );
    assert_eq!(
        run("const A = num::many(5000000)", "0"),
        Err(vec![
            "2:11 const_eval_failed error=Str(\"value_too_large\")".into()
        ])
    );
    assert_eq!(
        run("const A = num::twice(\"x\")", "0"),
        Err(vec![
            "2:22 type_mismatch expected=Str(\"int\") found=Str(\"str\")".into()
        ])
    );
}

#[test]
fn other_queries_stay_not_constant() {
    assert_eq!(
        run("const A = num::state()", "0"),
        Err(vec!["2:11 not_constant ".into()])
    );
}

#[test]
fn const_fn_bodies_can_call_constant_queries() {
    let decls = "const fn f(n: int) -> int {\n    return num::twice(n) + 1\n}\nconst A = f(4)";
    assert_eq!(run(decls, "A"), Ok(9));
    let bad = "const fn f(n: int) -> int {\n    return num::checked(n)\n}\nconst A = f(-3)";
    assert_eq!(
        run(bad, "A"),
        Err(vec![
            "5:11 const_eval_failed error=Str(\"num.negative\") n=Int(-3)".into()
        ])
    );
    let other = "const fn f() -> int {\n    return num::state()\n}";
    let e = run(other, "0").unwrap_err();
    assert!(e[0].contains("const_fn_violation"), "{e:?}");
}

#[cfg(feature = "json")]
// @spec: decls.constant
#[test]
fn declaration_files_keep_constant_queries() {
    let json = registry().export_decls();
    assert!(json.contains("\"constant\": true"));
    let decl_only = Registry::from_decls(&json).unwrap();
    let src = "use num\nconst A = num::twice(21)\nlabel start {\n    @ui::show(A)\n}\n";
    yomi_core::compile(
        &[Source::core("main", src)],
        &decl_only,
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    // The constant mark survives a second export
    assert_eq!(decl_only.export_decls(), json);
    let state = "use num\nconst A = num::state()\nlabel start {\n    @ui::show(A)\n}\n";
    assert!(
        yomi_core::compile(
            &[Source::core("main", state)],
            &decl_only,
            &Default::default()
        )
        .is_err()
    );
}

/// The errors of compiling `src` with a registry that has only the declarations of `registry`.
#[cfg(feature = "json")]
fn declared_only(src: &str) -> Vec<String> {
    errors_with(
        &Registry::from_decls(&registry().export_decls()).unwrap(),
        src,
    )
}

#[cfg(feature = "json")]
fn errors_with(decls: &Registry, src: &str) -> Vec<String> {
    let (Ok((_, all)) | Err(all)) =
        yomi_core::compile(&[Source::core("main", src)], decls, &Default::default());
    all.iter()
        .filter(|d| d.severity == yomi_core::Severity::Error)
        .map(|d| format!("{}:{} {} {:?}", d.line, d.col, d.code.as_str(), d.args))
        .collect()
}

#[cfg(all(feature = "json", feature = "unstable-dialect"))]
// @spec: decls.constant-dialect-registry decls.constant-added dialect-config.registry
#[test]
fn constant_queries_are_computed_by_the_dialect_registry_or_are_the_initial_value_when_added() {
    let json = registry().export_decls();
    let src = |value: &str| {
        format!("use num\nconst A: int = {value}\nlabel start {{\n    @ui::show(A)\n}}\n")
    };
    let mut decls = Registry::from_decls(&json).unwrap();
    decls.set_dialect_registry(registry());
    let e = errors_with(&decls, &src("10 / (num::twice(3) - 6)"));
    assert!(e[0].contains("division_by_zero"), "{e:?}");
    assert_eq!(errors_with(&decls, &src("10 / num::twice(3)")), [""; 0]);
    let mut added = Registry::new();
    added.add_decls(&json).unwrap();
    let e = errors_with(&added, &src("10 / num::twice(3)"));
    assert!(e[0].contains("division_by_zero"), "{e:?}");
}

#[cfg(feature = "json")]
// @spec: decls.constant decls.constant-unknown
#[test]
fn a_declaration_file_computes_const_fns_and_reports_only_what_it_knows() {
    let with = |decls: &str| {
        declared_only(&format!(
            "use num\n{decls}\nlabel start {{\n    @ui::show(A)\n}}\n"
        ))
    };
    // A `const fn` needs no function of the host
    let square = "const fn square(n: int) -> int { n * n }\n";
    assert_eq!(with(&format!("{square}const A: int = square(12)")), [""; 0]);
    let e = with(&format!(
        "{square}const A: int = square(9223372036854775807)"
    ));
    assert!(
        e[0].contains("const_eval_failed") && e[0].contains("integer_overflow"),
        "{e:?}"
    );
    let e = with("const fn again(n: int) -> int { again(n + 1) }\nconst A: int = again(0)");
    assert!(e[0].contains("call_depth_exceeded"), "{e:?}");
    // The value of a constant query is not known, so that nothing computed from it is reported as a failure
    for decls in [
        "const A: int = 10 / num::twice(3)",
        "const A = 1 << (num::twice(3) - 1)",
        "const B = num::twice(3)\nconst A: int = 10 / B",
        "const fn f(n: int) -> int { 10 / num::twice(n) }\nconst A: int = f(3)",
        "const fn f(n: int) -> int { 10 / n }\nconst A: int = f(num::twice(3))",
        "const fn f(n: int) -> int { 10 / n }\nconst B = f(num::twice(3))\nconst A = 7 % B",
    ] {
        assert_eq!(with(decls), [""; 0], "{decls}");
    }
    // The types are still checked, and what does not depend on a query is computed
    let e = with("const A: str = num::twice(3)");
    assert!(e[0].contains("type_mismatch"), "{e:?}");
    let e = with("const B = num::twice(3)\nconst A: int = 10 / 0");
    assert!(e.iter().any(|e| e.contains("division_by_zero")), "{e:?}");
}

#[test]
fn tuple_struct_values_and_field_reads_are_constant() {
    let decls = "struct Dim(int)\nstruct Pad { x: Dim, y: Dim = Dim(2) }\nconst D = Dim(num::twice(3))\nconst P = Pad { x: D, .. }\nconst S = P.x.0 + P.y.0";
    assert_eq!(run(decls, "S"), Ok(8));
    assert_eq!(run("struct Dim(int)\nconst D = Dim(4)", "D.0"), Ok(4));
}

#[test]
fn constant_queries_brought_in_by_use_are_constant_by_their_short_names() {
    let of = |uses: &str| {
        let src = format!("{uses}\nconst A = twice(21)\nlabel start {{\n    @ui::show(A)\n}}\n");
        compiled(&registry(), &src)
    };
    assert_eq!(of("use num::*"), Ok(42));
    assert_eq!(of("use num::twice"), Ok(42));
    assert_eq!(of("use num"), Err(vec!["2:11 not_constant ".into()]));
}

#[test]
fn a_command_gets_each_of_its_arguments_in_order() {
    // At run time: not all of the arguments are constants
    assert_eq!(run("", "num::add(num::state(), 2)"), Ok(9));
    assert_eq!(
        run(
            "",
            "num::weigh(num::state(), 2, 3, 4, num::twice(num::state() - 2))"
        ),
        Ok(104_327)
    );
    assert_eq!(run("", "num::weigh(1, 2, 3, 4, 5)"), Ok(54_321));
}
