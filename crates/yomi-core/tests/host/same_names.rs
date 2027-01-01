//! A module of the scripts with the name of a package with a namespace (`gfx.yomi` and `kit::gfx`), whose types and traits
//! can have the names of the package's too (`spec/language/09-modules/03-use.md`, 9.3).

use yomi_core::{
    CompileOptions, Ctx, DiagCode, Diagnostic, LoadPolicy, Package, PackageReg, Program, Registry,
    Severity, Source, Value, Vm, VmConfig,
};

#[derive(yomi_core::YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "gfx")]
struct Shape {
    pub x: f64,
    pub tag: String,
}

#[derive(yomi_core::YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "gfx")]
enum Style {
    Plain,
    Wide(f64),
}

/// A package whose types and commands are registered by the host.
struct Gfx;
impl Package for Gfx {
    const NAME: &'static str = "gfx";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Shape>();
        reg.ty::<Style>();
        reg.query("gfx::shape", |_: &Ctx<Gfx>, x: f64| Shape {
            x,
            tag: "host".to_string(),
        });
        reg.query("gfx::dot", |_: &Ctx<Gfx>, x: f64| Shape {
            x,
            tag: "dot".to_string(),
        });
        reg.query("gfx::tag", |_: &Ctx<Gfx>, s: Shape| s.tag);
        reg.query("gfx::count", |_: &Ctx<Gfx>, s: Vec<Shape>| -> i64 {
            s.iter().map(|s| s.x as i64).sum()
        });
    }
}

/// The package before it had types.
struct OldGfx;
impl Package for OldGfx {
    const NAME: &'static str = "gfx";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("gfx::one", |_: &Ctx<OldGfx>| 1_i64);
    }
}

/// A package written in Yomi.
struct Art;
impl Package for Art {
    const NAME: &'static str = "art";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source(
            r#"pub struct Dot { pub n: int }

pub struct Box { pub w: int = 8, pub h: int }

struct Hidden { pub n: int }

pub trait Draw {
    fn draw(self) -> int
}

impl Dot {
    pub fn twice(self) -> int { self.n * 2 }
}

impl Draw for Dot {
    fn draw(self) -> int { self.n + 1000 }
}

pub fn dot(n: int) -> Dot {
    Dot { n }
}

pub fn hide(n: int) -> Hidden {
    Hidden { n }
}

pub fn show(d: dyn Draw) -> int {
    d.draw()
}

pub fn sum(items: list<Dot>) -> int {
    let mut t = 0
    for i in items {
        t += i.n
    }
    t
}
"#,
        );
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Gfx>().unwrap();
    r.package::<Art>().unwrap();
    r
}

fn compile(
    modules: &[(&str, &str)],
    r: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::core(*m, s)).collect();
    yomi_core::compile(&sources, r, &CompileOptions::default())
}

fn errors(modules: &[(&str, &str)]) -> Vec<DiagCode> {
    match compile(modules, &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => (d.iter().filter(|d| d.severity == Severity::Error))
            .map(|d| d.code)
            .collect(),
    }
}

fn text(s: &str) -> Value {
    Value::Str(s.into())
}

/// The value of `main::f()`, from the program and from the program read back from its bytes.
fn value_of_f(modules: &[(&str, &str)]) -> Value {
    let r = registry();
    let (p, _) = compile(modules, &r).unwrap_or_else(|d| panic!("{modules:?}: {d:?}"));
    let run = |p: &Program| {
        let mut vm = Vm::new(p, &r, VmConfig::default().start("")).unwrap();
        vm.call_fn("main::f", vec![]).unwrap()
    };
    let value = run(&p);
    let bytes = p.to_bytes(&r).unwrap();
    assert_eq!(run(&Program::from_bytes(&bytes, &r).unwrap()), value);
    value
}

/// Everything a module can declare about a `struct`, with the name `$S`.
const STRUCT: &str = r#"pub struct $S { pub n: int, k: int }
pub trait Draw {
    fn draw(self) -> int
}
impl $S {
    pub const UNIT: int = 7
    pub fn of(n: int) -> Self { $S { n, k: 1 } }
    pub fn twice(self) -> int { self.n * 2 + self.k }
}
impl Draw for $S {
    fn draw(self) -> int { self.n + 100 }
}
impl Display for $S {
    fn fmt(self) -> str { "<${self.n}>" }
}
impl Add for $S {
    type Output = $S
    fn add(self, o: $S) -> $S { $S { n: self.n + o.n, k: self.k } }
}
pub const ONE: $S = $S { n: 1, k: 1 }
pub fn any(n: int) -> dyn Draw { $S.of(n) }
pub fn total(items: list<$S>) -> int {
    let mut t = 0
    for i in items {
        t += i.n
    }
    t
}
pub fn dot(n: int) -> $S { $S { n, k: 0 } }
"#;

// @spec: use.package-module-clash
#[test]
fn a_struct_and_its_impls_in_a_module_do_not_mix_with_the_type_of_the_package() {
    let main = r#"use $M

fn f() -> str {
    let a = $M::$S::of(3)
    let $M::$S { n, .. } = a
    let list: list<$M::$S> = [a, $M::ONE, a + $M::ONE]
    let block = $M::total() {
        dot(5)
        dot(6)
    }
    "${a} ${a.n} ${n} ${a.twice()} ${$M::$S::UNIT} ${a.draw()} ${$M::any(2).draw()} ${list} ${block}"
}
"#;
    // (module, type): the host's type, the type of a package's source, and names that no package has
    for (m, s) in [
        ("gfx", "Shape"),
        ("art", "Dot"),
        ("gfx", "Mine"),
        ("other", "Shape"),
    ] {
        let module = STRUCT.replace("$S.of", "$S::of").replace("$S", s);
        let main = main.replace("$M", m).replace("$S", s);
        assert_eq!(
            value_of_f(&[("main", &main), (m, &module)]),
            text("<3> 3 3 7 7 103 102 [<3>, <1>, <4>] 11"),
            "{m}::{s}"
        );
    }
}

// @spec: use.package-module-clash
#[test]
fn the_default_values_of_the_fields_are_those_of_the_modules_type() {
    let gfx = "pub struct Shape { pub n: int = 4, pub on: bool = true }\npub enum Style { Wide { w: int = 6 }, Plain }\n";
    let main = "use gfx\n\nfn f() -> str {\n    let d: gfx::Shape = Default::default()\n    \"${gfx::Shape { on: false, .. }} ${d.n} ${gfx::Style::Wide { .. }}\"\n}\n";
    assert_eq!(
        value_of_f(&[("main", main), ("gfx", gfx)]),
        text("Shape { n: 4, on: false } 4 Style::Wide { w: 6 }")
    );
}

#[test]
fn the_default_values_of_the_fields_of_a_package_written_in_yomi_are_used() {
    let main = "use kit::art\n\nfn f() -> str {\n    \"${art::Box { h: 1, .. }}\"\n}\n";
    assert_eq!(value_of_f(&[("main", main)]), text("Box { w: 8, h: 1 }"));
}

// @spec: use.package-module-clash
#[test]
fn an_enum_in_a_module_does_not_mix_with_the_type_of_the_package() {
    let gfx = "pub enum Style { Plain(int), Fancy { k: int }, Nil }\n\npub fn pick(n: int) -> Style {\n    match n {\n        0 => Style::Plain(4),\n        1 => Style::Fancy { k: 5 },\n        _ => Style::Nil,\n    }\n}\n";
    let main = "use gfx\n\nfn v(s: gfx::Style) -> int {\n    match s {\n        gfx::Style::Plain(n) => n,\n        Fancy { k } => k * 10,\n        Nil => 1,\n    }\n}\n\nfn f() -> int {\n    v(gfx::pick(0)) + v(gfx::pick(1)) + v(gfx::pick(2)) + v(gfx::Style::Plain(1000))\n}\n";
    assert_eq!(
        value_of_f(&[("main", main), ("gfx", gfx)]),
        Value::Int(1055)
    );
}

#[test]
fn diagnostics_write_the_variants_as_the_script_does() {
    let gfx = "pub enum Style { Bold, Thin }\n";
    for (uses, name) in [
        ("use gfx", "gfx"),
        ("use kit::gfx\nuse gfx as mine", "mine"),
    ] {
        let main = format!(
            "{uses}\n\nfn f(s: {name}::Style) -> int {{\n    match s {{\n        {name}::Style::Bold => 1,\n    }}\n}}\n"
        );
        let d = compile(&[("main", &main), ("gfx", gfx)], &registry()).unwrap_err();
        let args = format!("{:?}", d[0].args);
        assert!(args.contains(&format!("\"{name}::Style::Thin")), "{args}");
    }
}

// @spec: use.package-module-clash.type-names
#[test]
fn both_types_are_used_in_one_module() {
    let gfx = STRUCT.replace("$S.of", "$S::of").replace("$S", "Shape");
    let main = "use kit::gfx\nuse gfx as mine\n\nfn f() -> str {\n    let host = gfx::shape(1.5)\n    let own = mine::Shape::of(2)\n    \"${host.x} ${gfx::tag(host)} ${own.twice()}\"\n}\n";
    assert_eq!(
        value_of_f(&[("main", main), ("gfx", &gfx)]),
        text("1.5 host 5")
    );
    let art = STRUCT.replace("$S.of", "$S::of").replace("$S", "Dot");
    let main = "use kit::art\nuse art as mine\n\nfn f() -> str {\n    let theirs = art::dot(1)\n    let own = mine::Dot::of(2)\n    \"${theirs.twice()} ${art::show(theirs)} ${own.twice()} ${own.draw()}\"\n}\n";
    assert_eq!(
        value_of_f(&[("main", main), ("art", &art)]),
        text("2 1001 5 102")
    );
    // One is not the other
    for (wrong, code) in [
        (
            "fn g() -> str {\n    gfx::tag(mine::Shape::of(1))\n}\n",
            DiagCode::ArgTypeMismatch,
        ),
        (
            "fn g() -> gfx::Shape {\n    mine::Shape::of(1)\n}\n",
            DiagCode::TypeMismatch,
        ),
        (
            "fn g() -> mine::Shape {\n    gfx::shape(1.0)\n}\n",
            DiagCode::TypeMismatch,
        ),
    ] {
        let main = format!("use kit::gfx\nuse gfx as mine\n\n{wrong}");
        assert_eq!(errors(&[("main", &main), ("gfx", &gfx)]), [code], "{wrong}");
    }
}

// @spec: use.package-module-clash
#[test]
fn a_private_type_of_a_package_stays_private_beside_a_module_of_its_name() {
    let main = "use kit::art\n\nfn f() -> int {\n    let { n } = art::hide(3)\n    n\n}\n";
    let alone = errors(&[("main", main)]);
    assert_eq!(alone[0], DiagCode::PrivateItem);
    let other = "pub fn name() -> str {\n    \"art\"\n}\n";
    assert_eq!(errors(&[("main", main), ("art", other)]), alone);
}

// @spec: collect-block.short-names.package-beside-module
#[test]
fn a_block_of_the_packages_type_omits_the_names_of_the_package_beside_an_aliased_module() {
    let block = "    gfx::count() {\n        $N\n    }\n";
    let main = |name: &str| {
        let block = block.replace("$N", name);
        format!("use kit::gfx\nuse gfx as mine\n\nfn f() -> int {{\n{block}}}\n")
    };
    let gfx = "pub fn two() -> int { 2 }\n";
    let modules = |main: &str, gfx: &str| -> Value { value_of_f(&[("main", main), ("gfx", gfx)]) };
    assert_eq!(modules(&main("dot(3.0)"), gfx), Value::Int(3));
    // A name of the module is written with it
    assert_eq!(
        errors(&[("main", &main("two()")), ("gfx", gfx)]),
        [DiagCode::UnknownFunction]
    );
    // A name both have does not change its meaning without a word
    let both = "use kit::gfx\n\npub fn dot(x: float) -> gfx::Shape { gfx::shape(x * 100.0) }\n";
    let d = compile(&[("main", &main("dot(3.0)")), ("gfx", both)], &registry()).unwrap_err();
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].code, DiagCode::AmbiguousName);
    let args = format!("{:?}", d[0].args);
    assert!(
        args.contains("gfx::dot") && args.contains("mine::dot"),
        "{args}"
    );
    for (written, value) in [("gfx::dot(3.0)", 3), ("mine::dot(3.0)", 300)] {
        assert_eq!(
            modules(&main(written), both),
            Value::Int(value),
            "{written}"
        );
    }
}

/// Runs `main::f` after loading the persistent data of `from` into `to`.
fn carried(from: (&[(&str, &str)], &Registry), to: (&[(&str, &str)], &Registry)) -> Value {
    let (p, _) = compile(from.0, from.1).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, from.1, VmConfig::default().start("main::start")).unwrap();
    vm.run().unwrap();
    let bytes = vm.save_persistent().unwrap();
    let (p, _) = compile(to.0, to.1).unwrap_or_else(|d| panic!("{d:?}"));
    let cfg = VmConfig::default()
        .start("")
        .load_policy(LoadPolicy::Strict);
    let mut vm = Vm::new(&p, to.1, cfg).unwrap();
    vm.load_persistent(&bytes)
        .unwrap_or_else(|e| panic!("{e:?}"));
    vm.call_fn("main::f", vec![]).unwrap()
}

// @spec: load.same-name-as-package
#[test]
fn values_saved_before_the_package_had_a_type_of_the_name_are_read_as_the_scripts_type() {
    let main = "use gfx\n\npersistent var kept: list<gfx::Shape> = []\npersistent var any: Option<dyn gfx::Draw> = None\n\nlabel start {\n    kept = [gfx::Shape::of(3)]\n    any = Some(gfx::any(4))\n    end\n}\n\nfn f() -> str {\n    \"${kept} ${any.map(|d| d.draw())}\"\n}\n";
    let mut before = Registry::new();
    before.package::<OldGfx>().unwrap();
    let now = registry();
    let gfx = STRUCT.replace("$S.of", "$S::of").replace("$S", "Shape");
    let old: &[(&str, &str)] = &[("main", main), ("gfx", &gfx)];
    let want = text("[<3>] Some(104)");
    assert_eq!(carried((old, &before), (old, &before)), want);
    assert_eq!(carried((old, &before), (old, &now)), want);
    assert_eq!(carried((old, &now), (old, &now)), want);
    // The traits of a package written in Yomi too
    let main_art = main.replace("gfx", "art").replace("Shape", "Dot");
    let art = STRUCT.replace("$S.of", "$S::of").replace("$S", "Dot");
    let old_art: &[(&str, &str)] = &[("main", &main_art), ("art", &art)];
    assert_eq!(carried((old_art, &before), (old_art, &now)), want);
    // With a field added in the same step
    let added = gfx
        .replace(
            "pub n: int, k: int }",
            "pub n: int, k: int, pub more: int = 5 }",
        )
        .replace("k: 1 }", "k: 1, more: 5 }")
        .replace("k: 0 }", "k: 0, more: 5 }")
        .replace("k: self.k }", "k: self.k, more: 5 }")
        .replace("<${self.n}>", "<${self.n} ${self.more}>");
    let new: &[(&str, &str)] = &[("main", main), ("gfx", &added)];
    for r in [&before, &now] {
        assert_eq!(carried((old, &before), (new, r)), text("[<3 5>] Some(104)"));
    }
}

// @spec: load.same-name-as-package
#[test]
fn values_of_the_packages_type_stay_so_when_a_module_declares_the_name() {
    let main = "use kit::gfx\n\npersistent var kept: list<gfx::Shape> = []\n\nlabel start {\n    kept = [gfx::shape(2.5)]\n    end\n}\n\nfn f() -> str {\n    \"${kept}\"\n}\n";
    let r = registry();
    let want = text("[Shape { x: 2.5, tag: host }]");
    for own in [
        "pub struct Shape { pub n: int }\n",
        // The same fields as the package's
        "pub struct Shape { pub x: float, pub tag: str }\n",
    ] {
        let after: &[(&str, &str)] = &[("main", main), ("gfx", own)];
        assert_eq!(carried((&[("main", main)], &r), (after, &r)), want, "{own}");
    }
}

/// Compiles with the frozen schema `v1` and the text of `migrations`.
fn migrated(
    modules: &[(&str, &str)],
    schema: &str,
    migrations: &str,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::core(*m, s)).collect();
    sources.push(Source::new(
        yomi_core::SourceKind::Schema,
        "schema/v1.schema.yomi",
        schema,
    ));
    if !migrations.is_empty() {
        sources.push(Source::new(
            yomi_core::SourceKind::Migrations,
            "save.migrations.yomi",
            migrations,
        ));
    }
    yomi_core::compile(&sources, &registry(), &CompileOptions::default())
}

// @spec: frozen-schema.same-name-as-package
#[test]
fn a_frozen_schema_and_migrate_blocks_name_the_types_of_both() {
    let r = registry();
    let main = "use gfx\n\npersistent var a: gfx::Bag = gfx::Bag { all: [], n: 1 }\npersistent var b: gfx::Shape = gfx::Shape { n: 2 }\n\nlabel start {\n    a = gfx::Bag { all: [gfx::Shape { n: 5 }], n: 9 }\n    b = gfx::Shape { n: 7 }\n    end\n}\n";
    let gfx =
        "pub struct Shape { pub n: int }\npub struct Bag { pub all: list<Shape>, pub n: int }\n";
    let modules: &[(&str, &str)] = &[("main", main), ("gfx", gfx)];
    let (old, _) = compile(modules, &r).unwrap();
    let schema = yomi_core::tools::schema::frozen_schema(&old, &r);
    assert!(
        schema.contains("module crate::gfx {\n    struct Shape { n: int }"),
        "{schema}"
    );
    assert!(
        schema.contains("struct Bag { all: list<crate::gfx::Shape>, n: int }"),
        "{schema}"
    );
    // Nothing has changed since
    let (_, warnings) = migrated(modules, &schema, "").unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    // The changed types
    let main = "use gfx\n\npersistent var a: gfx::Bag = gfx::Bag { all: [], n: \"\" }\npersistent var b: gfx::Shape = gfx::Shape { m: 2 }\n\nfn f() -> str {\n    \"${a} ${b}\"\n}\n";
    let gfx =
        "pub struct Shape { pub m: int }\npub struct Bag { pub all: list<Shape>, pub n: str }\n";
    let modules: &[(&str, &str)] = &[("main", main), ("gfx", gfx)];
    let migrations = "migrate 2 {\n    rename v1::crate::gfx::Shape.n -> crate::gfx::Shape.m\n    convert type v1::gfx::Bag -> gfx::Bag = |v| gfx::Bag { all: v.all.map(|s| crate::gfx::Shape { m: s.n * 10 }), n: \"${v.n}\" }\n}\n";
    let (new, warnings) =
        migrated(modules, &schema, migrations).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut vm = Vm::new(&old, &r, VmConfig::default().start("main::start")).unwrap();
    vm.run().unwrap();
    let bytes = vm.save_persistent().unwrap();
    let mut vm = Vm::new(&new, &r, VmConfig::default().start("")).unwrap();
    vm.load_persistent(&bytes).unwrap();
    assert_eq!(
        vm.call_fn("main::f", vec![]).unwrap(),
        text("Bag { all: [Shape { m: 50 }], n: 9 } Shape { m: 7 }")
    );
}

// @spec: frozen-schema.same-name-as-package
#[test]
fn a_schema_frozen_before_the_package_had_the_type_has_the_scripts_type() {
    let mut before = Registry::new();
    before.package::<OldGfx>().unwrap();
    let main = "use gfx\n\npersistent var b: gfx::Shape = gfx::Shape { n: 2 }\n\nlabel start {\n    b = gfx::Shape { n: 7 }\n    end\n}\n\nfn f() -> str {\n    \"${b}\"\n}\n";
    let gfx = "pub struct Shape { pub n: int }\n";
    let modules: &[(&str, &str)] = &[("main", main), ("gfx", gfx)];
    let (old, _) = compile(modules, &before).unwrap();
    let schema = yomi_core::tools::schema::frozen_schema(&old, &before);
    assert!(schema.contains("module gfx {\n    struct Shape { n: int }"));
    let (new, warnings) =
        migrated(modules, &schema, "migrate 2 {\n}\n").unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut vm = Vm::new(&old, &before, VmConfig::default().start("main::start")).unwrap();
    vm.run().unwrap();
    let bytes = vm.save_persistent().unwrap();
    let r = registry();
    let mut vm = Vm::new(&new, &r, VmConfig::default().start("")).unwrap();
    vm.load_persistent(&bytes).unwrap();
    assert_eq!(
        vm.call_fn("main::f", vec![]).unwrap(),
        text("Shape { n: 7 }")
    );
}

// @spec: frozen-schema.same-name-as-package
#[test]
fn the_variants_of_both_enums_are_written_in_convert_expressions() {
    let r = registry();
    let main = "use gfx\n\npersistent var a: gfx::Style = gfx::Style::Thin(1)\npersistent var b: gfx::Mode = gfx::Mode::On(2)\n\nlabel start {\n    end\n}\n";
    let gfx = "pub enum Style { Thin(int), Plain }\npub enum Mode { On(int), Off }\n";
    let modules: &[(&str, &str)] = &[("main", main), ("gfx", gfx)];
    let (old, _) = compile(modules, &r).unwrap_or_else(|d| panic!("{d:?}"));
    let schema = yomi_core::tools::schema::frozen_schema(&old, &r);
    let main = "use gfx\n\npersistent var a: gfx::Style = gfx::Style::Plain\npersistent var b: gfx::Mode = gfx::Mode::Off\n\nfn f() -> str {\n    \"${a} ${b}\"\n}\n";
    let gfx = "pub enum Style { Bold(str), Plain }\npub enum Mode { Set(str), Off }\n";
    let migrations = "migrate 2 {\n    convert type v1::crate::gfx::Style -> crate::gfx::Style = |v| match v {\n        v1::crate::gfx::Style::Thin(n) => crate::gfx::Style::Bold(\"${n}\"),\n        _ => crate::gfx::Style::Plain,\n    }\n    convert type v1::gfx::Mode -> gfx::Mode = |v| match v {\n        v1::gfx::Mode::On(n) => gfx::Mode::Set(\"${n}\"),\n        _ => gfx::Mode::Off,\n    }\n}\n";
    let (new, warnings) = migrated(&[("main", main), ("gfx", gfx)], &schema, migrations)
        .unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut vm = Vm::new(&old, &r, VmConfig::default().start("main::start")).unwrap();
    vm.run().unwrap();
    let bytes = vm.save_persistent().unwrap();
    let mut vm = Vm::new(&new, &r, VmConfig::default().start("")).unwrap();
    vm.load_persistent(&bytes).unwrap();
    assert_eq!(
        vm.call_fn("main::f", vec![]).unwrap(),
        text("Style::Bold(1) Mode::Set(2)")
    );
}
