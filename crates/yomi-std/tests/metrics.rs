//! Tests of `metrics` (declarations, recorded values, errors, the limit, clearing).

use yomi_core::{
    DiagCode, Input, Registry, RegistryError, Source, Value, Vm, VmConfig, VmErrorKind, Yield,
};
use yomi_std::metrics::{
    self, Attr, DeclareError, MAX_MEASUREMENTS, MetricDecl, MetricKind, Metrics,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    metrics::declare(
        &mut r,
        &[
            MetricDecl::counter("quest.accepted")
                .unit("{quest}")
                .description("受けたクエストの数")
                .attributes(&["region"]),
            MetricDecl::histogram("quest.reward").unit("{gold}"),
            MetricDecl::gauge("shop.stock").attributes(&["open"]),
        ],
    )
    .unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default()).map(|(p, _)| p)
}

fn start(body: &str) -> String {
    format!(
        "use std::metrics\nlabel start {{\n{body}    @ui::show(\"x\")\n    @ui::show(\"y\")\n}}\n"
    )
}

// @spec: pkg-metrics.cues.cleared pkg-metrics.effect
#[test]
fn values_are_recorded_in_order_and_cleared_on_resume() {
    let reg = registry();
    let src = start(
        "    @metrics::counter(\"quest.accepted\", 2, map { \"region\": Str(\"east\") })\n    @metrics::counter(\"quest.accepted\")\n    @metrics::histogram(\"quest.reward\", 120.0)\n    @metrics::gauge(\"shop.stock\", 7.0, map { \"open\": Bool(true) })\n",
    );
    let prog = compile(&src, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let cues = vm.package_cues::<Metrics>().unwrap();
    let got: Vec<(MetricKind, &str, f64)> = cues
        .measurements
        .iter()
        .map(|m| (m.kind, m.name.as_str(), m.value))
        .collect();
    assert_eq!(
        got,
        [
            (MetricKind::Counter, "quest.accepted", 2.0),
            (MetricKind::Counter, "quest.accepted", 1.0),
            (MetricKind::Histogram, "quest.reward", 120.0),
            (MetricKind::Gauge, "shop.stock", 7.0),
        ]
    );
    assert_eq!(
        cues.measurements[0].attrs,
        [("region".to_string(), Attr::Str("east".into()))]
    );
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert!(
        vm.package_cues::<Metrics>()
            .unwrap()
            .measurements
            .is_empty()
    );
}

// @spec: pkg-metrics.declared-names
#[test]
fn undeclared_names_and_wrong_kinds_do_not_compile() {
    let reg = registry();
    for body in [
        "    @metrics::counter(\"quest.acepted\")\n",
        "    @metrics::histogram(\"quest.accepted\", 1.0)\n",
    ] {
        let errs = compile(&start(body), &reg).unwrap_err();
        assert_eq!(errs[0].code, DiagCode::ValueNotAllowed, "{body}");
    }
    let errs = compile(
        &start("    let n = \"quest.accepted\"\n    @metrics::counter(n)\n"),
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
    for body in [
        "    @metrics::counter(\"quest.accepted\", 1, map { \"regoin\": Str(\"east\") })\n",
        "    @metrics::histogram(\"quest.reward\", 1.0, map { \"region\": Str(\"east\") })\n",
        "    @metrics::gauge(\"shop.stock\", 1.0, map { \"\": Int(1) })\n",
    ] {
        let errs = compile(&start(body), &reg).unwrap_err();
        assert_eq!(errs[0].code, DiagCode::KeyNotAllowed, "{body}");
    }
    let errs = compile(
        &start("    let a = map { \"region\": metrics::Attr::Str(\"east\") }\n    @metrics::counter(\"quest.accepted\", 1, a)\n"),
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
}

fn failure(body: &str) -> String {
    let reg = registry();
    let prog = compile(&start(body), &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind) {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-metrics.negative-counter
#[test]
fn invalid_values_are_errors() {
    assert_eq!(
        failure("    @metrics::counter(\"quest.accepted\", -1)\n"),
        "metrics.negative"
    );
}

// @spec: pkg-metrics.cues.limit
#[test]
fn values_beyond_the_limit_drop_the_oldest() {
    let reg = registry();
    let src = format!(
        "use std::metrics\nlabel start {{\n    for i in range(0, {}) {{\n        @metrics::gauge(\"shop.stock\", 1.0)\n    }}\n    @ui::show(\"x\")\n}}\n",
        MAX_MEASUREMENTS + 3
    );
    let prog = compile(&src, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let cues = vm.package_cues::<Metrics>().unwrap();
    assert_eq!(cues.measurements.len(), MAX_MEASUREMENTS);
    assert_eq!(cues.dropped, 3);
}

// @spec: pkg-metrics.decl.declare
#[test]
fn declarations_are_checked() {
    let mut r = Registry::new();
    assert!(matches!(
        metrics::declare(&mut r, &[MetricDecl::counter("a")]),
        Err(DeclareError::Registry(RegistryError::UnknownCommand(_)))
    ));
    r.package::<Metrics>().unwrap();
    for bad in ["", "1a", "a b", "読み", &"a".repeat(256)] {
        assert_eq!(
            metrics::declare(&mut r, &[MetricDecl::gauge(bad)]),
            Err(DeclareError::InvalidName(bad.to_string()))
        );
    }
    assert!(metrics::is_valid_name(&format!("a{}", "b".repeat(254))));
    assert!(metrics::is_valid_name("http.server/request-duration_2"));
    assert_eq!(
        metrics::declare(&mut r, &[MetricDecl::gauge("g").attributes(&[""])]),
        Err(DeclareError::EmptyAttribute("g".to_string()))
    );
    metrics::declare(&mut r, &[MetricDecl::counter("a")]).unwrap();
    let before = r.export_decls();
    assert_eq!(
        metrics::declare(
            &mut r,
            &[MetricDecl::gauge("b"), MetricDecl::histogram("a")]
        ),
        Err(DeclareError::DuplicateName("a".to_string()))
    );
    assert_eq!(r.export_decls(), before);
}

// @spec: pkg-metrics.attrs
#[test]
fn attributes_are_a_map_literal_of_the_declared_names() {
    let reg = registry();
    let errs = compile(
        &start("    @metrics::counter(\"quest.accepted\", 1, map { \"zone\": Str(\"east\") })\n"),
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::KeyNotAllowed);
    let errs = compile(
        &start("    let attrs = map { \"region\": metrics::Attr::Str(\"east\") }\n    @metrics::counter(\"quest.accepted\", 1, attrs)\n"),
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
    compile(
        &start("    let region = \"ea\" + \"st\"\n    @metrics::counter(\"quest.accepted\", 1, map { \"region\": Str(region) })\n"),
        &reg,
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
}

// @spec: pkg-metrics.decl.builders pkg-metrics.decl.decls-file
#[test]
fn declarations_are_built_step_by_step_and_written_to_the_declarations_file() {
    let decl = MetricDecl::counter("quest.done")
        .unit("{quest}")
        .description("終えたクエストの数")
        .attributes(&["region"])
        .attribute("rank", "クエストの難しさ");
    assert_eq!(
        (decl.kind, decl.name.as_str(), decl.unit.as_str()),
        (MetricKind::Counter, "quest.done", "{quest}")
    );
    assert_eq!(decl.description, "終えたクエストの数");
    let names: Vec<&str> = decl.attributes.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["region", "rank"]);
    assert_eq!(decl.attributes[1].description, "クエストの難しさ");
    assert_eq!(MetricDecl::histogram("h").kind, MetricKind::Histogram);
    assert_eq!(MetricDecl::gauge("g").kind, MetricKind::Gauge);

    let mut r = Registry::new();
    r.package::<Metrics>().unwrap();
    metrics::declare(&mut r, &[decl]).unwrap();
    let decls = r.export_decls();
    for part in [
        "quest.done",
        "\"region\"",
        "\"rank\"",
        "`counter` · `{quest}`",
    ] {
        assert!(decls.contains(part), "{part}: {decls}");
    }
}
