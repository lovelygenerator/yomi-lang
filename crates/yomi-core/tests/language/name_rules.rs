//! Names across modules: `use`, module variables and the associated types of traits
//! (`spec/language/09-modules/`, `06-variables/`, `03-items/06-traits.md`).

use crate::util::run_all;
use yomi_core::{
    CompileOptions, Ctx, Package, PackageReg, Registry, Severity, Source, Sugar, Vm, VmConfig,
};

struct Kit;
impl Package for Kit {
    const NAME: &'static str = "kit";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("kit::two", |_: &Ctx<Kit>| -> i64 { 2 });
        reg.effect("kit::ring", |_: &mut Ctx<Kit>| {});
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Option<yomi_core::Identity>, String), ()>("ui::say_as")
        .unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Quote, "ui::say_as").unwrap();
    r.package::<Kit>().unwrap();
    r
}

/// The codes of the errors and of the warnings of the script DSL modules.
fn codes(modules: &[(&str, &str)]) -> (Vec<&'static str>, Vec<&'static str>) {
    let sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::script(*m, s)).collect();
    let all = match yomi_core::compile(&sources, &registry(), &CompileOptions::default()) {
        Ok((_, w)) => w,
        Err(d) => d,
    };
    let of = |s: Severity| {
        all.iter()
            .filter(|d| d.severity == s)
            .map(|d| d.code.as_str())
            .collect()
    };
    (of(Severity::Error), of(Severity::Warning))
}

fn errors(modules: &[(&str, &str)]) -> Vec<&'static str> {
    codes(modules).0
}

/// The bodies shown when the modules run from `main::start`.
fn texts(modules: &[(&str, &str)]) -> Vec<String> {
    let reg = registry();
    let sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::script(*m, s)).collect();
    let (prog, _) = yomi_core::compile(&sources, &reg, &CompileOptions::default())
        .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    run_all(&mut vm, 20)
}

const LIB: (&str, &str) = (
    "lib",
    "pub fn helper() -> int {\n  1\n}\npub fn other() -> int {\n  5\n}\npub enum Shape { Dot }\n",
);

// @spec: use.legacy-import use.migration-names-reserved use.std-reserved use.builtin-type-name use.item.duplicate
#[test]
fn names_that_use_and_modules_cannot_take() {
    assert_eq!(errors(&[("main", "import lib\n"), LIB]), ["legacy_import"]);
    for name in ["v2", "schema", "migrations", "std"] {
        let got = errors(&[
            ("main", "label start {\n  end\n}\n"),
            (name, "pub fn f() {}\n"),
        ]);
        assert_eq!(got, ["invalid_module_name"], "{name}");
    }
    assert_eq!(
        errors(&[("main", "use lib::Shape as str\n"), LIB]),
        ["import_hides_builtin_type"]
    );
    assert_eq!(
        errors(&[
            ("main", "use lib::helper\nfn helper() -> int {\n  2\n}\n"),
            LIB
        ]),
        ["duplicate_name"]
    );
}

// @spec: use.glob.unused use.glob.lookup-order use.glob.package use.own-names
#[test]
fn glob_names_come_after_the_names_of_the_module() {
    let main = "use lib\nuse lib::*\nuse kit::*\n\nsave var score: int = 10\n\nfn helper() -> int {\n  7\n}\n\nlabel start {\n  @ring()\n  ${helper()} ${other()} ${two()}\n  ${self::helper() + self::score} ${lib::helper()}\n  let s = self::Shape::Dot\n  call self::last()\n}\n\nenum Shape { Dot, Line }\n\nlabel last {\n  おわり\n}\n";
    let (errors, warnings) = codes(&[("main", main), LIB]);
    assert_eq!(errors, [] as [&str; 0]);
    assert!(!warnings.contains(&"unused_import"), "{warnings:?}");
    assert_eq!(
        texts(&[("main", main), LIB]),
        ["7 5 2", "17 1", "おわり", "<end>"]
    );
    // A glob that gives no name that is used is not reported either
    let (_, warnings) = codes(&[("main", "use lib::*\n\nlabel start {\n  end\n}\n"), LIB]);
    assert!(!warnings.contains(&"unused_import"), "{warnings:?}");
}

// @spec: use.identities
#[test]
fn identities_of_a_used_module_go_by_their_names() {
    let cast = "pub identity 案内人 = \"案内人のリラ\"\n";
    let main = "use cast\n\nlabel start {\n  案内人「ようこそ」\n}\n";
    assert_eq!(errors(&[("main", main), ("cast", cast)]), [] as [&str; 0]);
}

// @spec: use.package-module-clash
#[test]
fn a_module_cannot_have_the_name_of_a_package() {
    let got = errors(&[
        ("main", "label start {\n  end\n}\n"),
        ("kit", "pub fn f() {}\n"),
    ]);
    assert_eq!(got, ["duplicate_module"]);
}

// @spec: module-var.name-table module-var.no-shadow module-var.not-saveable
#[test]
fn module_variables_share_one_table_of_names() {
    let dup = |src: &str| assert_eq!(errors(&[("main", src)]), ["duplicate_name"], "{src}");
    dup("save var x: int = 1\npersistent var x: int = 2\n");
    dup("save var start: int = 0\n\nlabel start {\n  end\n}\n");
    dup("save var x: int = 1\n\nlabel start {\n  let x = 3\n  ${x}\n}\n");
    assert_eq!(
        errors(&[("main", "save var it: Iter<int> = [1].iter()\n")]),
        ["fn_not_saveable"]
    );
}

// @spec: module-var.own-module module-var.other-module module-var.label-let-is-local
#[test]
fn module_variables_are_named_across_modules_and_lets_stay_in_their_label() {
    let chapter2 = "pub save var favor: int = 1\n";
    let main = "use chapter2\n\nsave var gold: int = 5\n\nlabel start {\n  gold += 1\n  chapter2::favor += 10\n  let local = 3\n  ${gold} ${chapter2::favor} ${local}\n}\n";
    assert_eq!(
        texts(&[("main", main), ("chapter2", chapter2)]),
        ["6 11 3", "<end>"]
    );
    let main = "label start {\n  let local = 3\n  call next()\n}\n\nlabel next {\n  ${local}\n}\n";
    assert_eq!(errors(&[("main", main)]), ["unknown_name"]);
}

const CONTAINER: &str = "trait Container {\n  type Item\n  fn first(&self) -> Self::Item\n}\n\nstruct Ints { xs: list<int> }\n\nimpl Container for Ints {\n  type Item = int\n  fn first(&self) -> int {\n    self.xs[0]\n  }\n}\n\nstruct Strs { xs: list<str> }\n\nimpl Container for Strs {\n  type Item = str\n  fn first(&self) -> str {\n    self.xs[0]\n  }\n}\n\nfn next_of<T: Container<Item = int>>(c: T) -> int {\n  c.first() + 1\n}\n\nfn head<T: Container>(c: T) -> T::Item {\n  c.first()\n}\n\n";

// @spec: trait.assoc-type.constraint trait.assoc-type.inferred
#[test]
fn an_associated_type_is_decided_by_the_impl_of_the_type_argument() {
    let main = format!(
        "{CONTAINER}label start {{\n  let word: str = head(Strs {{ xs: [\"木\"] }})\n  let n: int = head(Ints {{ xs: [4] }})\n  ${{word}} ${{n}} ${{next_of(Ints {{ xs: [1] }})}}\n}}\n"
    );
    assert_eq!(texts(&[("main", &main)]), ["木 4 2", "<end>"]);
    let main = format!(
        "{CONTAINER}label start {{\n  let n = next_of(Strs {{ xs: [\"木\"] }})\n  ${{n}}\n}}\n"
    );
    assert_eq!(errors(&[("main", &main)]), ["constraint_not_met"]);
}

// @spec: module-var.allowed-values
#[test]
fn each_kind_of_variable_takes_the_values_of_its_column() {
    let ok = |src: &str| assert_eq!(errors(&[("main", src)]), [""; 0], "{src}");
    let no = |src: &str| assert_eq!(errors(&[("main", src)]), ["fn_not_saveable"], "{src}");
    let decls = "fn twice(n: int) -> int {\n  return n * 2\n}\n\nlabel side(n: int) {\n  end\n}\n\nstruct Slot { run: fn(int) -> int }\n\n";
    // A named fn and the value of a label go anywhere, inside another type too
    for kind in ["save var", "persistent var", "const"] {
        let name = if kind == "const" { "F" } else { "f" };
        ok(&format!("{decls}{kind} {name}: fn(int) -> int = twice\n"));
        ok(&format!("{decls}{kind} {name}: label(int) = side\n"));
        ok(&format!(
            "{decls}{kind} {name}: Slot = Slot {{ run: twice }}\n"
        ));
        // A lambda only in a local variable (in a `const` it is not a constant expression)
        let code = if kind == "const" {
            "not_constant"
        } else {
            "fn_not_saveable"
        };
        for rest in [
            "fn(int) -> int = |n| n + 1",
            "list<fn(int) -> int> = [|n| n + 1]",
        ] {
            let src = format!("{decls}{kind} {name}: {rest}\n");
            assert_eq!(errors(&[("main", &src)]), [code], "{src}");
        }
    }
    ok(&format!(
        "{decls}label start {{\n  let f = |n: int| n + 1\n  let it = [1].iter()\n  ${{f(1)}} ${{it.count()}}\n}}\n"
    ));
    // Handles of flows and channels live for one run
    ok("save var worker: Option<Fiber<int>> = None\nsave var inbox: list<Receiver<int>> = []\n");
    no("persistent var worker: Option<Fiber<int>> = None\n");
    no("persistent var outbox: list<Sender<int>> = []\n");
    no("save var it: Option<Iter<int>> = None\n");
    no("persistent var it: Option<Iter<int>> = None\n");
}
