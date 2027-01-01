//! Unit tests of the editor queries: completion, hover, signature help, inlay hints, definition, references, rename and outline.

use super::*;

const MAIN: &str = "\
struct Item {
  name: str,
  count: int,
}

fn add(a: int, b: int) -> int {
  return a + b
}

label start {
  let item = Item { name: \"剣\", count: 1 }
  let n = add(1, 2)
  item.
  jump next
}

label next {
  end
}
";

fn workspace(text: &str) -> Workspace {
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[Source::new(SourceKind::Core, "main", text)]);
    ws
}

#[test]
fn completion_after_a_dot_lists_the_fields() {
    let mut ws = workspace(MAIN);
    let items = ws.completion("main", Pos::new(13, 8));
    let fields: Vec<(&str, CompletionKind)> = items
        .iter()
        .filter(|i| i.kind == CompletionKind::Field)
        .map(|i| (i.label.as_str(), i.kind))
        .collect();
    assert!(
        fields.contains(&("name", CompletionKind::Field)),
        "{items:?}"
    );
    assert!(
        fields.contains(&("count", CompletionKind::Field)),
        "{items:?}"
    );
}

#[test]
fn completion_after_self_lists_this_modules_names() {
    let mut ws = workspace(&MAIN.replace("  item.\n", "  self::\n"));
    let items = ws.completion("main", Pos::new(13, 9));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    for name in ["Item", "add", "start", "next"] {
        assert!(labels.contains(&name), "{name}: {items:?}");
    }
    assert!(
        !labels.contains(&"n"),
        "locals are not module names: {items:?}"
    );
}

#[test]
fn hover_shows_the_inferred_type_of_a_local() {
    let mut ws = workspace(MAIN);
    assert_eq!(
        ws.hover("main", Pos::new(12, 7)).as_deref(),
        Some("```yomi\nn: int\n```")
    );
    assert_eq!(ws.hover("other", Pos::new(1, 1)), None);
}

#[test]
fn signature_help_names_the_argument_being_written() {
    let mut ws = workspace(&MAIN.replace("add(1, 2)", "add(1, "));
    let sig = ws
        .signature_help("main", Pos::new(12, 18))
        .expect("in a call");
    assert_eq!(sig.params, ["a: int", "b: int"]);
    assert_eq!(sig.active, 1);
}

// @spec: editor-inlay.parameter
#[test]
fn inlay_hints_name_parameters_and_types() {
    let mut ws = workspace(MAIN);
    let hints = ws.inlay_hints("main", 12..=12);
    let labels: Vec<(&str, InlayHintKind)> =
        hints.iter().map(|h| (h.label.as_str(), h.kind)).collect();
    assert!(
        labels.contains(&(": int", InlayHintKind::Type)),
        "{hints:?}"
    );
    assert!(
        labels.contains(&("a:", InlayHintKind::Parameter)),
        "{hints:?}"
    );
    let a = hints.iter().find(|h| h.label == "a:").expect("found");
    assert_eq!(a.pos, Pos::new(12, 15));
}

// @spec: editor.source editor.range-end
#[test]
fn definition_references_and_rename_use_character_positions() {
    let mut ws = workspace(MAIN);
    let def = ws.definition("main", Pos::new(14, 8)).expect("label");
    assert_eq!(def.source, "main");
    assert_eq!(def.range, Range::new(Pos::new(17, 7), Pos::new(17, 11)));
    assert_eq!(ws.references("main", Pos::new(14, 8), true).len(), 2);
    let edits = ws.rename("main", Pos::new(14, 8), "後").expect("renamed");
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|e| e.text == "後"));
    assert_eq!(
        ws.rename("main", Pos::new(14, 8), "label"),
        Err(RenameError::InvalidName)
    );
    assert_eq!(
        ws.rename("main", Pos::new(1, 1), "x"),
        Err(RenameError::NotAName)
    );
}

#[test]
fn outline_has_types_with_their_fields() {
    let mut ws = workspace(MAIN);
    let outline = ws.outline("main");
    let item = outline.iter().find(|o| o.name == "Item").expect("struct");
    assert_eq!(item.kind, SymbolKind::Struct);
    let names: Vec<&str> = item.children.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["name", "count"]);
    let found = ws.workspace_symbols("ite");
    assert!(
        found
            .iter()
            .any(|s| s.name == "Item" && s.location.source == "main")
    );
}

// @spec: editor-action.diagnostic
#[test]
fn suggestions_become_replacements_of_the_written_name() {
    let mut ws = workspace("label start {\n  jump nxt\n}\n\nlabel next {\n  end\n}\n");
    let diags = ws.diagnostics();
    let d = diags
        .iter()
        .position(|d| d.arg_list("suggestions").is_some())
        .expect("suggests");
    let range = ws.diagnostic_range(&diags[d]).expect("in main");
    assert_eq!(range, Range::new(Pos::new(2, 8), Pos::new(2, 11)));
    let actions = ws.code_actions("main", &diags);
    let fix = actions
        .iter()
        .find(|a| a.diagnostic == Some(d))
        .expect("a fix");
    assert_eq!(
        fix.kind,
        CodeActionKind::Replace {
            with: "next".into()
        }
    );
    assert!(fix.preferred);
    assert_eq!(fix.edits[0].range, range);
}

#[test]
fn unchanged_sources_keep_the_analysis() {
    let mut ws = workspace(MAIN);
    ws.hover("main", Pos::new(12, 7));
    ws.set_sources(&[Source::new(SourceKind::Core, "main", MAIN)]);
    assert!(ws.snapshot.is_some());
    ws.set_sources(&[Source::new(SourceKind::Core, "main", "label start {}\n")]);
    assert!(ws.snapshot.is_none());
}

// @spec: editor.position
#[test]
fn columns_count_characters_not_bytes_or_utf16_units() {
    let mut ws = workspace("label start {\n  let a = 1\n  let b = \"😀\" == \"x\" || a == 1\n}\n");
    let def = ws.definition("main", Pos::new(3, 25)).expect("local");
    assert_eq!(def.range, Range::new(Pos::new(2, 7), Pos::new(2, 8)));
}

const OTHER: &str = "pub struct P {\n  secret: int,\n  pub open: int,\n}\n\npub fn make() -> P {\n  return P::new()\n}\n\nimpl P {\n  pub fn new() -> P {\n    return P { secret: 1, open: 2 }\n  }\n\n  pub fn peek(self) -> int {\n    return self.secret\n  }\n}\n";
const USER: &str =
    "use a\n\nlabel start {\n  let p = a::make()\n  p.\n  let q = a::P::new()\n  a::P::\n}\n";

fn two_modules() -> Workspace {
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[
        Source::new(SourceKind::Core, "a", OTHER),
        Source::new(SourceKind::Core, "main", USER),
    ]);
    ws
}

fn labels(items: &[CompletionItem], kind: CompletionKind) -> Vec<&str> {
    items
        .iter()
        .filter(|i| i.kind == kind)
        .map(|i| i.label.as_str())
        .collect()
}

#[test]
fn other_modules_see_public_fields_and_inherent_methods_only() {
    let mut ws = two_modules();
    let items = ws.completion("main", Pos::new(5, 5));
    assert_eq!(labels(&items, CompletionKind::Field), ["open"]);
    assert_eq!(labels(&items, CompletionKind::Method), ["peek"]);
    assert_eq!(
        ws.hover("a", Pos::new(2, 3)).as_deref(),
        Some("```yomi\nsecret: int\n```")
    );
}

#[test]
fn submodules_and_scoped_items_complete_as_the_compiler_sees_them() {
    let a = "struct P {\n  secret: int,\n  pub(crate) wide: int,\n}\n\npub fn make() -> P {\n  return P { secret: 1, wide: 2 }\n}\n\nfn hidden() -> int {\n  return 1\n}\n\npub(crate) fn shared() -> int {\n  return 2\n}\n";
    let sub = "use a\n\nfn f() {\n  let p = a::make()\n  p.\n  a::\n}\n";
    let other = "use a\n\nfn g() {\n  let p = a::make()\n  p.\n  a::\n}\n";
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[
        Source::new(SourceKind::Core, "a", a),
        Source::new(SourceKind::Core, "a::sub", sub),
        Source::new(SourceKind::Core, "other", other),
    ]);
    let items = ws.completion("a::sub", Pos::new(5, 5));
    assert_eq!(labels(&items, CompletionKind::Field), ["secret", "wide"]);
    let items = ws.completion("a::sub", Pos::new(6, 6));
    let fns = labels(&items, CompletionKind::Fn);
    assert!(
        fns.contains(&"hidden") && fns.contains(&"shared"),
        "{fns:?}"
    );
    let items = ws.completion("other", Pos::new(5, 5));
    assert_eq!(labels(&items, CompletionKind::Field), ["wide"]);
    let items = ws.completion("other", Pos::new(6, 6));
    let fns = labels(&items, CompletionKind::Fn);
    assert!(
        !fns.contains(&"hidden") && fns.contains(&"shared"),
        "{fns:?}"
    );
    assert_eq!(
        ws.hover("a", Pos::new(3, 14)).as_deref(),
        Some("```yomi\npub(crate) wide: int\n```")
    );
}

#[test]
fn results_of_calls_to_other_modules_list_their_public_fields() {
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[
        Source::new(SourceKind::Core, "a", OTHER),
        Source::new(
            SourceKind::Core,
            "main",
            "use a\n\nlabel start {\n  a::make().\n}\n",
        ),
    ]);
    let items = ws.completion("main", Pos::new(4, 13));
    assert_eq!(labels(&items, CompletionKind::Field), ["open"]);
    assert_eq!(labels(&items, CompletionKind::Method), ["peek"]);
}

#[test]
fn members_of_other_modules_types_complete_whatever_the_case_of_the_type_name() {
    let a = "pub struct 道具 {\n  pub 重さ: int,\n}\n\npub struct 人 {\n  pub 名前: str,\n  pub 持ち物: 道具,\n}\n\npub fn 作る() -> 人 {\n  return 人 { 名前: \"\", 持ち物: 道具 { 重さ: 1 } }\n}\n";
    let main = "use a\n\nlabel start {\n  a::作る().\n  let p: a::人 = a::作る()\n  p.持ち物.\n}\n";
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[
        Source::new(SourceKind::Core, "a", a),
        Source::new(SourceKind::Core, "main", main),
    ]);
    let mut fields = |line, col| {
        let items = ws.completion("main", Pos::new(line, col));
        let mut names: Vec<String> = labels(&items, CompletionKind::Field)
            .into_iter()
            .map(str::to_string)
            .collect();
        names.sort_unstable();
        names
    };
    assert_eq!(fields(4, 11), ["名前", "持ち物"]);
    assert_eq!(fields(6, 9), ["重さ"]);
}

const IMPLS: &str = "struct P {\n  n: int,\n}\n\ntrait D {\n  fn d(self) -> int\n}\n\nimpl D for P {\n  fn d(self) -> int {\n    self.\n    return 0\n  }\n}\n\nimpl P {\n  fn g(self, m: int) -> int {\n    let z = m\n    self.\n    return z\n  }\n}\n";

#[test]
fn self_and_locals_complete_inside_impls() {
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[Source::new(SourceKind::Core, "a", IMPLS)]);
    for line in [11, 19] {
        let items = ws.completion("a", Pos::new(line, 10));
        assert_eq!(labels(&items, CompletionKind::Field), ["n"], "line {line}");
    }
    let items = ws.completion("a", Pos::new(19, 5));
    let mut locals = labels(&items, CompletionKind::Var);
    locals.sort_unstable();
    assert_eq!(locals, ["m", "self", "z"]);
}

#[test]
fn type_paths_complete_and_link_inherent_fns() {
    let mut ws = two_modules();
    let items = ws.completion("main", Pos::new(7, 9));
    assert_eq!(labels(&items, CompletionKind::Fn), ["new"]);
    assert!(labels(&items, CompletionKind::Field).is_empty());
    let new = Range::new(Pos::new(11, 10), Pos::new(11, 13));
    assert_eq!(
        ws.definition("main", Pos::new(6, 17)).map(|l| l.range),
        Some(new)
    );
    assert_eq!(
        ws.definition("a", Pos::new(7, 13)).map(|l| l.range),
        Some(new)
    );
    assert_eq!(ws.references("a", Pos::new(11, 10), false).len(), 2);
    let make = ws
        .definition("main", Pos::new(4, 14))
        .expect("a fn of another module");
    assert_eq!(
        (make.source.as_str(), make.range.start),
        ("a", Pos::new(6, 8))
    );
    let edits = ws.rename("a", Pos::new(11, 10), "create").expect("renamed");
    assert_eq!(edits.len(), 3);
}

const METHODS: &str = "struct P {\n  n: int,\n}\n\nimpl P {\n  fn new() -> Self {\n    return Self::make(1)\n  }\n  fn make(n: int) -> P {\n    return P { n: n }\n  }\n  fn peek(self) -> int {\n    return self.n\n  }\n  fn bump(&mut self) {\n    self.n += 1\n  }\n}\n\nlabel start {\n  let p = P::new()\n  let a = \"${p.peek()}\"\n  @p.bump()\n  let q = [p].map(|x| x.peek())\n  end\n}\n";

#[test]
fn inherent_method_calls_and_self_paths_link_to_their_fns() {
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[Source::new(SourceKind::Script, "main", METHODS)]);
    let at = |line, col| Range::new(Pos::new(line, col), Pos::new(line, col + 4));
    let def =
        |ws: &mut Workspace, line, col| ws.definition("main", Pos::new(line, col)).map(|l| l.range);
    assert_eq!(def(&mut ws, 7, 18), Some(at(9, 6)));
    assert_eq!(def(&mut ws, 22, 16), Some(at(12, 6)));
    assert_eq!(def(&mut ws, 23, 6), Some(at(15, 6)));
    assert_eq!(def(&mut ws, 24, 25), Some(at(12, 6)));
    assert_eq!(ws.references("main", Pos::new(12, 6), false).len(), 2);
    let edits = ws.rename("main", Pos::new(12, 6), "look").expect("renamed");
    assert_eq!(edits.len(), 3);
}

const BAG: &str = "\
label start {
  let mut bag = [\"herb\"]
  bag.push(\"key\")
  bag.
  end
}
";

// @spec: reference-use.builtin-methods
#[test]
fn hover_on_a_builtin_method_shows_its_signature() {
    let mut ws = workspace(BAG);
    let text = ws.hover("main", Pos::new(3, 8)).expect("a method");
    assert!(text.starts_with("```yomi\nlist.push(x: T)\n```"), "{text}");
}

#[cfg(feature = "reference")]
// @spec: reference-use.builtin-methods
#[test]
fn builtin_methods_are_described_in_the_display_language() {
    let mut reg = Registry::new();
    reg.set_reference(Some(crate::reference::Reference::new(
        crate::messages::Lang::Ja,
    )));
    let mut ws = Workspace::new(reg);
    ws.set_sources(&[Source::new(SourceKind::Core, "main", BAG)]);
    let text = ws.hover("main", Pos::new(3, 8)).expect("a method");
    assert!(text.contains("末尾に `x` を足す"), "{text}");
    assert!(text.contains("bag.push(\"key\")"), "{text}");
    let items = ws.completion("main", Pos::new(4, 7));
    let push = items.iter().find(|i| i.label == "push").expect("listed");
    assert!(
        push.documentation
            .as_deref()
            .is_some_and(|d| d.contains("末尾")),
        "{push:?}"
    );
}

struct Shelf;
impl crate::Package for Shelf {
    const NAME: &'static str = "shelf";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut crate::PackageReg<'_, Self>) {
        let t = || crate::Ty::Param("T".into());
        let u = || crate::Ty::Param("U".into());
        reg.stop_generic(
            "shelf::get",
            Some(crate::Constraint::Serializable),
            (vec![crate::Ty::Str], crate::Ty::Option(Shared::new(t()))),
        )
        .param_names(&["name"]);
        reg.stop_generic(
            "shelf::sum",
            Some(crate::Constraint::Ord),
            (vec![crate::Ty::List(Shared::new(u())), crate::Ty::Str], t()),
        )
        .param_names(&["rows", "field"]);
    }
}

#[test]
fn hover_on_a_generic_command_shows_its_type_parameters() {
    let mut reg = Registry::new();
    reg.package::<Shelf>().unwrap();
    let mut ws = Workspace::new(reg);
    let src = "use shelf\n\nlabel start {\n    let a: Option<int> = @shelf::get(\"x\")\n    let b: int = @shelf::sum([1], \"n\")\n}\n";
    ws.set_sources(&[Source::new(SourceKind::Core, "main", src)]);
    let get = ws.hover("main", Pos::new(4, 32)).unwrap();
    assert!(
        get.contains("@shelf::get<T: Serializable>(name: str) -> Option<T>"),
        "{get}"
    );
    let sum = ws.hover("main", Pos::new(5, 24)).unwrap();
    assert!(
        sum.contains("@shelf::sum<T: Ord, U>(rows: list<U>, field: str) -> T"),
        "{sum}"
    );
}

#[test]
fn hover_shows_the_ranges_of_parameters_return_values_and_fields() {
    let mut reg = Registry::new();
    reg.stop::<(i64,), i64>("judge::score").unwrap();
    reg.param_names("judge::score", &["strictness"]).unwrap();
    reg.param_range("judge::score", "strictness", 1..=5)
        .unwrap();
    reg.returns_range("judge::score", 0..=100).unwrap();
    let fields = vec![("confidence".into(), crate::Ty::Int)];
    let decl = crate::TypeDecl {
        name: "judge::Triage".to_string().into(),
        params: Vec::new(),
        kind: crate::TypeKind::Struct { fields },
        evolution: Default::default(),
        projections: Vec::new(),
    };
    reg.add_type(None, decl).unwrap();
    reg.field_range("judge::Triage", "confidence", 0..=100)
        .unwrap();
    let mut ws = Workspace::new(reg);
    let src = "label start {\n    let s = @judge::score(3)\n    let t: judge::Triage = judge::Triage { confidence: s }\n}\n";
    ws.set_sources(&[Source::new(SourceKind::Core, "main", src)]);
    let score = ws.hover("main", Pos::new(2, 20)).unwrap();
    assert!(
        score.contains("@judge::score(strictness: int in 1..=5) -> int in 0..=100"),
        "{score}"
    );
    let triage = ws.hover("main", Pos::new(3, 17)).unwrap();
    assert!(triage.contains("`confidence: int in 0..=100`"), "{triage}");
}

#[test]
fn a_field_with_allowed_values_completes_and_describes_them() {
    let mut reg = Registry::new();
    let fields = vec![("name".into(), crate::Ty::Str)];
    let decl = crate::TypeDecl {
        name: "game::Table".to_string().into(),
        params: Vec::new(),
        kind: crate::TypeKind::Struct { fields },
        evolution: Default::default(),
        projections: Vec::new(),
    };
    reg.add_type(None, decl).unwrap();
    reg.allowed_field_values("game::Table", "name").unwrap();
    reg.allow_field_values("game::Table", "name", &["hero", "item"])
        .unwrap();
    reg.field_value_doc("game::Table", "name", "hero", "The heroes.")
        .unwrap();
    let mut ws = Workspace::new(reg);
    let src = "use game\n\nconst T: game::Table = game::Table { name: \"he\" }\n";
    ws.set_sources(&[Source::new(SourceKind::Core, "main", src)]);
    let labels: Vec<String> = ws
        .completion("main", Pos::new(3, 47))
        .into_iter()
        .map(|i| i.label)
        .collect();
    assert_eq!(labels, ["hero", "item"]);
    let src = src.replace("\"he\"", "\"hero\"");
    ws.set_sources(&[Source::new(SourceKind::Core, "main", &src)]);
    let hover = ws.hover("main", Pos::new(3, 46)).unwrap();
    assert!(hover.contains("The heroes."), "{hover}");
}

#[test]
fn a_variant_written_alone_reaches_its_enum_in_another_module() {
    let flows =
        "pub enum Dir { LR, TB }\n\npub fn chart(name: str, dir: Dir) -> int {\n  return 1\n}\n";
    let main = "use flows\n\nfn a() -> int {\n  return flows::chart(\"x\", dir: LR)\n}\n\nfn b() -> flows::Dir {\n  return TB\n}\n\nfn c(d: flows::Dir) -> int {\n  match d {\n    LR => { return 1 }\n    TB => { return 2 }\n  }\n}\n";
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[
        Source::new(SourceKind::Core, "flows", flows),
        Source::new(SourceKind::Core, "main", main),
    ]);
    assert_eq!(
        ws.hover("main", Pos::new(4, 33)).as_deref(),
        Some("```yomi\nDir::LR\n```")
    );
    let lr = Location {
        source: "flows".into(),
        range: Range::new(Pos::new(1, 16), Pos::new(1, 18)),
    };
    assert_eq!(ws.definition("main", Pos::new(4, 33)), Some(lr));
    assert_eq!(
        ws.definition("main", Pos::new(8, 10))
            .map(|l| l.range.start),
        Some(Pos::new(1, 20))
    );
    // In a pattern too
    assert_eq!(
        ws.definition("main", Pos::new(13, 5))
            .map(|l| l.range.start),
        Some(Pos::new(1, 16))
    );
    // Renaming the variant also rewrites where it is written alone
    let edits = ws.rename("flows", Pos::new(1, 16), "Across").unwrap();
    assert!(
        edits
            .iter()
            .any(|e| e.source == "main" && e.range.start == Pos::new(4, 33) && e.text == "Across")
    );
}

#[test]
fn completion_and_hover_show_what_a_reexported_name_is() {
    let mut ws = Workspace::new(Registry::new());
    let main = "use facade\n\nfn h() -> int {\n  return facade::f()\n}\n";
    ws.set_sources(&[
        Source::new(
            SourceKind::Core,
            "inner",
            "/// One.\npub fn f() -> int {\n  return 1\n}\n",
        ),
        Source::new(SourceKind::Core, "facade", "pub use inner::f\n"),
        Source::new(SourceKind::Core, "main", main),
    ]);
    let items = ws.completion("main", Pos::new(4, 18));
    let f = items.iter().find(|i| i.label == "f").expect("f");
    assert_eq!(f.kind, CompletionKind::Fn);
    assert_eq!(
        f.documentation.as_deref(),
        Some("`facade::f` re-exports `inner::f`.")
    );
    let hover = ws.hover("main", Pos::new(4, 18)).expect("hover");
    assert!(
        hover.contains("`facade::f` re-exports `inner::f`.") && hover.contains("One."),
        "{hover}"
    );
}

#[test]
fn completion_lists_the_names_that_use_brought_in() {
    let mut ws = Workspace::new(Registry::new());
    ws.set_sources(&[
        Source::new(
            SourceKind::Core,
            "inner",
            "pub fn f() -> int {\n  return 1\n}\n\npub fn g() -> int {\n  return 2\n}\n\nfn secret() -> int {\n  return 3\n}\n",
        ),
        Source::new(SourceKind::Core, "colors", "pub enum Color { Red, Blue }\n"),
        Source::new(SourceKind::Core, "facade", "pub use inner::g as gg\n"),
        Source::new(SourceKind::Core, "hub", "pub use facade::*\n"),
        Source::new(
            SourceKind::Core,
            "main",
            "use inner::f\nuse hub::*\nuse colors::Color::*\nuse inner::*\n\nfn h() -> int {\n  return \n}\n",
        ),
    ]);
    let items = ws.completion("main", Pos::new(7, 10));
    let find = |name: &str| items.iter().find(|i| i.label == name);
    let f = find("f").expect("f");
    assert_eq!(f.kind, CompletionKind::Fn);
    assert_eq!(
        f.documentation.as_deref(),
        Some("Brought in by `use inner::f`.")
    );
    assert_eq!(
        find("gg").and_then(|i| i.documentation.as_deref()),
        Some("Brought in by `use hub::*` (`inner::g`).")
    );
    assert_eq!(
        find("g").and_then(|i| i.documentation.as_deref()),
        Some("Brought in by `use inner::*`.")
    );
    assert_eq!(find("Red").map(|i| i.kind), Some(CompletionKind::Variant));
    assert!(find("Blue").is_some(), "{items:?}");
    assert!(
        find("secret").is_none(),
        "a private fn is not brought in: {items:?}"
    );
    assert_eq!(
        items.iter().filter(|i| i.label == "f").count(),
        1,
        "{items:?}"
    );
}

#[test]
fn hover_and_definition_reach_items_through_deep_module_paths() {
    let mut ws = Workspace::new(Registry::new());
    let main = "use story\nuse facade\n\nfn h() -> int {\n  return story::ch1::f() + facade::inner::f() + story::ch1::K\n}\n";
    ws.set_sources(&[
        Source::new(SourceKind::Core, "story", "pub use ch1\n"),
        Source::new(
            SourceKind::Core,
            "ch1",
            "/// One.\npub fn f() -> int {\n  return 1\n}\npub const K: int = 2\n",
        ),
        Source::new(
            SourceKind::Core,
            "inner",
            "/// Inner.\npub fn f() -> int {\n  return 1\n}\n",
        ),
        Source::new(SourceKind::Core, "facade", "pub use inner\n"),
        Source::new(SourceKind::Core, "main", main),
    ]);
    assert!(ws.diagnostics().is_empty());
    let hover = ws.hover("main", Pos::new(5, 22)).unwrap();
    assert!(hover.contains("One."), "{hover}");
    assert_eq!(
        ws.definition("main", Pos::new(5, 22)).unwrap().source,
        "ch1"
    );
    let hover = ws.hover("main", Pos::new(5, 43)).unwrap();
    assert!(hover.contains("Inner."), "{hover}");
    assert_eq!(
        ws.definition("main", Pos::new(5, 43)).unwrap().source,
        "inner"
    );
    assert!(
        ws.hover("main", Pos::new(5, 61))
            .unwrap()
            .contains("pub const K: int")
    );
    assert_eq!(
        ws.definition("main", Pos::new(5, 61)).unwrap().source,
        "ch1"
    );
    // A module on the path: its description, and the top of its file
    assert!(
        ws.hover("main", Pos::new(5, 17))
            .unwrap()
            .contains("mod ch1")
    );
    assert_eq!(
        ws.definition("main", Pos::new(5, 17)).unwrap().source,
        "ch1"
    );
    assert_eq!(
        ws.definition("main", Pos::new(5, 38)).unwrap().source,
        "inner"
    );
}

#[test]
fn hover_and_definition_of_a_method_go_through_a_delegating_impl() {
    let mut ws = Workspace::new(Registry::new());
    let main = "trait Describe {\n  fn describe(self) -> str\n  fn size(self) -> int\n}\n\nstruct Inner {}\n\nimpl Describe for Inner {\n  /// Says it.\n  fn describe(self) -> str {\n    return \"in\"\n  }\n  fn size(self) -> int {\n    return 1\n  }\n}\n\nstruct W {\n  inner: Inner,\n}\n\nimpl Describe for W by self.inner {}\n\nfn h(w: W) -> str {\n  return w.describe()\n}\n\nfn g(i: Inner) -> str {\n  return i.describe()\n}\n";
    ws.set_sources(&[Source::new(SourceKind::Core, "main", main)]);
    assert!(ws.diagnostics().is_empty());
    let hover = ws.hover("main", Pos::new(25, 13)).unwrap();
    assert!(
        hover.contains("Passed on by `impl Describe for W by self.inner`"),
        "{hover}"
    );
    assert!(hover.contains("Says it."), "{hover}");
    // Goes to the method that runs: the one of the field's type
    let def = ws.definition("main", Pos::new(25, 13)).unwrap();
    assert_eq!(def.range.start, Pos::new(10, 6));
    let hover = ws.hover("main", Pos::new(29, 13)).unwrap();
    assert!(!hover.contains("Passed on"), "{hover}");
    assert_eq!(
        ws.definition("main", Pos::new(29, 13)).unwrap().range.start,
        Pos::new(10, 6)
    );
}

// @spec: editor-action.fix
#[test]
fn private_item_fix_adds_pub_in_the_declaring_file() {
    let mut ws = Workspace::new(Registry::new());
    let main = "use util\n\nlabel start {\n  let n = util::twice(2)\n}\n";
    let util = "fn twice(x: int) -> int {\n  return x * 2\n}\n";
    ws.set_sources(&[
        Source::new(SourceKind::Core, "main", main),
        Source::new(SourceKind::Core, "util", util),
    ]);
    let diags = ws.diagnostics();
    let d = diags
        .iter()
        .position(|d| d.code == crate::DiagCode::PrivateItem)
        .expect("private_item");
    let actions = ws.code_actions("main", &diags);
    let fix = actions
        .iter()
        .find(|a| a.diagnostic == Some(d))
        .expect("a fix");
    assert_eq!(
        fix.kind,
        CodeActionKind::Fix {
            code: crate::DiagCode::PrivateItem,
            insert: "pub ".into()
        }
    );
    assert_eq!(fix.edits[0].source, "util");
    assert_eq!(
        fix.edits[0].range,
        Range::new(Pos::new(1, 1), Pos::new(1, 1))
    );
}

// @spec: editor-action.fix
#[test]
fn private_item_fix_leaves_restricted_pub_as_written() {
    // `pub(…)` written on purpose is kept
    assert!(!crate::tooling::fix::pub_target_open(
        "pub(super) fn f() {\n}\n",
        1,
        1
    ));
    assert!(crate::tooling::fix::pub_target_open("fn f() {\n}\n", 1, 1));
}

#[cfg(all(feature = "messages", feature = "dev"))]
// @spec: editor-action.title
#[test]
fn every_fixable_code_has_a_fix_title() {
    for lang in [crate::messages::Lang::En, crate::messages::Lang::Ja] {
        let m = crate::messages::Messages::new(lang);
        for &code in crate::tooling::fix::FIXABLE_CODES {
            let kind = CodeActionKind::Fix {
                code,
                insert: "use x\n".into(),
            };
            let title = m.code_action(&kind);
            assert!(!title.starts_with("editor-"), "{lang:?} {code:?}: 題がない");
            assert!(!title.contains("{$"), "{title}");
        }
    }
}

struct Kit;
impl crate::Package for Kit {
    const NAME: &'static str = "kit";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut crate::PackageReg<'_, Self>) {
        reg.source("pub fn open() -> int {\n    return 1\n}\n\npub(crate) fn inner() -> int {\n    return 2\n}\n\nfn hidden() -> int {\n    return 3\n}\n");
    }
}

#[test]
fn scoped_items_of_a_package_source_do_not_complete_in_a_script() {
    let mut reg = Registry::new();
    reg.package::<Kit>().unwrap();
    let mut ws = Workspace::new(reg);
    ws.set_sources(&[Source::new(
        SourceKind::Core,
        "main",
        "use kit\n\nfn f() {\n  kit::\n}\n",
    )]);
    let items = ws.completion("main", Pos::new(4, 8));
    let all: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert!(all.contains(&"open"), "{all:?}");
    assert!(
        !all.contains(&"inner") && !all.contains(&"hidden"),
        "{all:?}"
    );
}

/// A package with a namespace.
struct Art;

impl crate::Package for Art {
    const NAME: &'static str = "art";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut crate::PackageReg<'_, Self>) {
        reg.source("pub struct Dot { n: int }\n\npub fn dot(n: int) -> Dot {\n    Dot { n }\n}\n\npub fn sum(items: list<Dot>) -> int {\n    items.len()\n}\n");
    }
}

#[test]
fn a_collecting_block_completes_the_names_of_a_package_in_a_module_sharing_its_name() {
    let mut reg = Registry::new();
    reg.package::<Art>().unwrap();
    let mut ws = Workspace::new(reg);
    for module in ["main", "art"] {
        ws.set_sources(&[Source::new(
            SourceKind::Core,
            module,
            "use kit::art\n\nfn f() -> int {\n  art::sum() {\n    dot(1)\n    do\n  }\n}\n",
        )]);
        let items = ws.completion(module, Pos::new(6, 7));
        assert!(
            items.iter().any(|i| i.label == "dot"),
            "{module}: {items:?}"
        );
    }
}

/// A module with the name of the package and a type of the package's name.
const OWN_ART: &str = "pub struct Dot { pub size: int }\n\nimpl Dot {\n    pub fn grow(self) -> int { self.size }\n}\n\npub enum Kind { Big, Small }\n\npub fn make() -> Dot {\n    Dot { size: 1 }\n}\n\npub fn all(items: list<Dot>) -> int {\n    items.len()\n}\n";

#[test]
fn a_module_and_a_package_of_one_name_are_told_apart_in_completion() {
    let mut reg = Registry::new();
    reg.package::<Art>().unwrap();
    let mut ws = Workspace::new(reg);
    let mut labels = |main: &str, line: u32, col: u32| -> Vec<String> {
        ws.set_sources(&[
            Source::new(SourceKind::Core, "main", main),
            Source::new(SourceKind::Core, "art", OWN_ART),
        ]);
        let items = ws.completion("main", Pos::new(line, col));
        items.into_iter().map(|i| i.label).collect()
    };
    let both = "use kit::art\nuse art as mine\n\n";
    // Without `module.` in a block: the names of the module or of the package that the type is from
    let own = labels(
        &format!("{both}fn f() -> int {{\n  mine::all() {{\n    mine::make()\n    m\n  }}\n}}\n"),
        7,
        6,
    );
    assert!(
        own.contains(&"make".to_string()) && !own.contains(&"dot".to_string()),
        "{own:?}"
    );
    let package = labels(
        &format!("{both}fn f() -> int {{\n  art::sum() {{\n    art::dot(1)\n    d\n  }}\n}}\n"),
        7,
        6,
    );
    assert!(
        package.contains(&"dot".to_string()) && !package.contains(&"make".to_string()),
        "{package:?}"
    );
    // The members of a value
    for (uses, name) in [("use art\n\n\n", "art"), (both, "mine")] {
        let main = format!("{uses}fn f(d: {name}::Dot) -> int {{\n  d.\n}}\n");
        let got = labels(&main, 5, 5);
        assert!(got.contains(&"size".to_string()), "{name}: {got:?}");
        assert!(got.contains(&"grow".to_string()), "{name}: {got:?}");
    }
    let got = labels(
        &format!("{both}fn f(d: art::Dot) -> int {{\n  d.\n}}\n"),
        5,
        5,
    );
    assert!(!got.contains(&"size".to_string()), "{got:?}");
    // The variants where the module's `enum` is expected
    let main = format!("{both}fn f(k: mine::Kind) -> bool {{\n  k == \n}}\n");
    let got = labels(&main, 5, 8);
    assert!(got.iter().any(|l| l.ends_with("Big")), "{got:?}");
}

const RECEIVER: &str = "\
struct Pen {
  x: int,
}

impl Pen {
  fn line_to(&mut self, x: int) {
    self.x = x
  }
}

fn path(draw: fn(&mut Pen)) -> int {
  let mut p = Pen { x: 0 }
  draw(&mut p)
  return p.x
}

fn go() -> int {
  return path {
    line_to(1)
    li
  }
}
";

#[test]
fn completion_in_a_receiver_block_lists_the_receivers_methods() {
    let mut ws = workspace(RECEIVER);
    let items = ws.completion("main", Pos::new(20, 7));
    assert!(
        items
            .iter()
            .any(|i| i.label == "line_to" && i.kind == CompletionKind::Method),
        "{items:?}"
    );
    let outside = ws.completion("main", Pos::new(14, 3));
    assert!(!outside.iter().any(|i| i.label == "line_to"), "{outside:?}");
}

#[test]
fn definition_of_a_method_called_without_the_receiver() {
    let mut ws = workspace(RECEIVER);
    let def = ws.definition("main", Pos::new(19, 7)).expect("the method");
    assert_eq!(def.range.start.line, 6);
}

// @spec: editor-completion.deprecated attr.editor
#[test]
fn deprecated_items_are_marked_in_completion_and_explained_in_hover() {
    let src = "#[deprecated(since = \"0.2.0\", note = \"use power\")]\nfn old_power() -> int {\n    1\n}\n\nfn power() -> int {\n    2\n}\n\nlabel start {\n    let _a = self::\n    let _b = old_power()\n}\n";
    let mut ws = workspace(src);
    let items = ws.completion("main", Pos::new(11, 20));
    let marked = |n: &str| items.iter().find(|i| i.label == n).map(|i| i.deprecated);
    assert_eq!(
        (marked("old_power"), marked("power")),
        (Some(true), Some(false)),
        "{items:?}"
    );
    let hover = ws.hover("main", Pos::new(12, 15)).unwrap_or_default();
    assert!(
        hover.contains("**Deprecated** (since 0.2.0): use power"),
        "{hover}"
    );
}

// @spec: contract.editor
#[test]
fn contract_conditions_are_shown_in_hover_and_completed() {
    let src = "save var gold: int = 10\n\n/// Buys.\n#[requires(price > 0)]\n#[ensures(|_| gold == old(gold) - price)]\nlabel buy(price: int) {\n    gold -= price\n}\n\nlabel start {\n    call buy(3)\n    end\n}\n";
    let mut ws = workspace(src);
    let hover = ws.hover("main", Pos::new(11, 10)).unwrap_or_default();
    assert!(
        hover.contains("**Contract**\n\n```yomi\n#[requires(price > 0)]\n#[ensures(|_| gold == old(gold) - price)]\n```"),
        "{hover}"
    );
    let ensures = ws.completion("main", Pos::new(5, 15));
    let has = |items: &[CompletionItem], n: &str| items.iter().any(|i| i.label == n);
    assert!(
        has(&ensures, "old") && has(&ensures, "price"),
        "{ensures:?}"
    );
    let requires = ws.completion("main", Pos::new(4, 11));
    assert!(
        has(&requires, "price") && !has(&requires, "old"),
        "{requires:?}"
    );
}

// @spec: editor.unknown-source editor.derives editor.workspace-send
#[test]
fn an_unknown_source_or_a_position_outside_gives_nothing() {
    fn is_send<T: Send>() {}
    fn is_value<T: Clone + core::fmt::Debug + Eq>() {}
    fn is_copy<T: Copy>() {}
    is_send::<Workspace>();
    is_value::<Location>();
    is_value::<Range>();
    is_copy::<Pos>();
    is_copy::<Range>();

    let mut ws = workspace(MAIN);
    for (source, pos) in [("nowhere", Pos::new(14, 8)), ("main", Pos::new(900, 1))] {
        assert_eq!(ws.definition(source, pos), None);
        assert_eq!(ws.hover(source, pos), None);
        assert!(ws.references(source, pos, true).is_empty());
    }
    assert!(ws.completion("nowhere", Pos::new(14, 8)).is_empty());
    assert!(ws.outline("nowhere").is_empty());
}

// @spec: editor-completion.kinds editor-completion.detail editor-completion.replace
#[test]
fn completion_items_say_what_they_are_and_what_they_replace() {
    let mut reg = Registry::new();
    reg.var::<i64>("game::speed", crate::Kind::Save, 1).unwrap();
    reg.stop::<(String,), ()>("game::show").unwrap();
    reg.param_names("game::show", &["who"]).unwrap();
    reg.allowed_values("game::show", "who").unwrap();
    reg.allow_values("game::show", "who", &["hero", "item"])
        .unwrap();
    let mut ws = Workspace::new(reg);
    let src = "use game\n\nfn add(a: int, b: int) -> int {\n  return a + b\n}\n\nlabel start {\n  let near = 1\n  @game::show(\"he\")\n  let n = \n}\n";
    ws.set_sources(&[
        Source::new(SourceKind::Core, "main", src),
        Source::new(
            SourceKind::Core,
            "util",
            "pub fn one() -> int {\n  return 1\n}\n",
        ),
    ]);
    let items = ws.completion("main", Pos::new(10, 11));
    let kind_of = |name: &str| items.iter().find(|i| i.label == name).map(|i| i.kind);
    assert_eq!(kind_of("add"), Some(CompletionKind::Fn));
    assert_eq!(kind_of("near"), Some(CompletionKind::Var));
    let add = items.iter().find(|i| i.label == "add").unwrap();
    assert_eq!(add.detail.as_deref(), Some("fn add(a: int, b: int) -> int"));
    assert_eq!(add.replace, None);

    let modules = ws.completion("main", Pos::new(1, 5));
    let util = modules.iter().find(|i| i.label == "util").map(|i| i.kind);
    assert_eq!(util, Some(CompletionKind::Module));

    // Inside a string literal: the allowed values, which replace what is written between the quotes
    let items = ws.completion("main", Pos::new(9, 18));
    let hero = items.iter().find(|i| i.label == "hero").expect("hero");
    assert_eq!(hero.kind, CompletionKind::Value);
    assert_eq!(
        hero.replace,
        Some(Range::new(Pos::new(9, 16), Pos::new(9, 18)))
    );
}

// @spec: editor-signature.label editor-outline.symbol-kind editor-outline.detail editor-rename.errors
#[test]
fn signatures_and_outline_items_show_the_declaration_in_one_line() {
    let src = "save var gold: int = 0\nconst MAX: int = 9\nenum Mood { Calm, Angry }\n\nfn add(a: int, b: int) -> int {\n  return a + b\n}\n\nlabel start(n: int) {\n  let m = add(1, \n  end\n}\n";
    let mut ws = workspace(src);
    let sig = ws.signature_help("main", Pos::new(10, 17)).expect("call");
    assert_eq!(sig.label, "fn add(a: int, b: int) -> int");
    assert!(sig.params.iter().all(|p| sig.label.contains(p.as_str())));
    assert_eq!(sig.active, 1);

    let mut ws = workspace(&src.replace("add(1, ", "add(1, 2)"));
    let outline = ws.outline("main");
    let kind = |name: &str| outline.iter().find(|o| o.name == name).expect(name).kind;
    assert_eq!(kind("gold"), SymbolKind::Var);
    assert_eq!(kind("MAX"), SymbolKind::Var);
    assert_eq!(kind("add"), SymbolKind::Fn);
    let mood = outline.iter().find(|o| o.name == "Mood").expect("enum");
    assert_eq!(mood.kind, SymbolKind::Enum);
    assert!(mood.children.iter().all(|c| c.kind == SymbolKind::Variant));
    let start = outline.iter().find(|o| o.name == "start").expect("label");
    assert_eq!(start.kind, SymbolKind::Label);
    assert_eq!(start.detail, "label start(n: int)");
    assert_eq!(
        ws.rename("main", Pos::new(9, 8), "1x"),
        Err(RenameError::InvalidName)
    );
}
