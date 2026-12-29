//! `?` after stop points: in labels with a return type and after `@` calls.

use yomi_core::{
    Constraint, Input, Package, PackageReg, Program, Registry, Source, Ty, TypeArgProblem,
    TypeDecl, Value, Vm, VmConfig, Yield, YomiType,
};

/// A box named by a string, for values of `T` (`T` is not in the fields).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "shelf")]
struct Slot {
    pub name: String,
}

fn slot_of(t: Ty) -> Ty {
    match Slot::ty() {
        Ty::Struct(n, _) => Ty::Struct(n, vec![t].into()),
        other => other,
    }
}

/// `T` of `shelf::Slot<T>` must be a struct with `count: int`.
fn countable(types: &[TypeDecl], args: &[Ty]) -> Option<TypeArgProblem> {
    let Some(Ty::Struct(name, _)) = args.first() else {
        return Some(TypeArgProblem::NotStruct);
    };
    let decl = yomi_core::find_type(types, name)?;
    match &decl.kind() {
        yomi_core::TypeKind::Struct { fields }
            if fields.iter().any(|(f, t)| &**f == "count" && *t == Ty::Int) =>
        {
            None
        }
        _ => Some(TypeArgProblem::MissingField("count: int".into())),
    }
}

struct Shelf;

impl Package for Shelf {
    const NAME: &'static str = "shelf";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        let t = || Ty::Param("T".into());
        let u = || Ty::Param("U".into());
        reg.ty_with_params::<Slot>(&["T"])
            .check_type_args(countable);
        reg.stop_generic(
            "shelf::take",
            Some(Constraint::Serializable),
            (vec![slot_of(t())], Ty::option(t())),
        );
        reg.stop_generic(
            "shelf::put",
            Some(Constraint::Serializable),
            (vec![slot_of(t()), t()], Ty::result(Ty::Int, Ty::Str)),
        );
        reg.stop_generic(
            "shelf::field",
            Some(Constraint::Ord),
            (vec![slot_of(u()), Ty::Str], t()),
        );
    }
}

fn compile(src: &str) -> Result<(Program, Registry), Vec<(u32, String)>> {
    let mut reg = Registry::new();
    reg.package::<Shelf>().unwrap();
    yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .map(|(p, _)| (p, reg))
        .map_err(|e| {
            e.iter()
                .map(|d| (d.line, d.code.as_str().to_string()))
                .collect()
        })
}

const HEAD: &str = "use shelf\n\nstruct Item { name: str, count: int }\n\nconst ITEMS: shelf::Slot<Item> = shelf::Slot { name: \"items\" }\n\n";

/// Runs to the end, answering every stop with `answer(command)`; the value returned by the start label.
fn run(src: &str, answer: &dyn Fn(&str) -> Value) -> Vec<String> {
    let (prog, reg) = compile(src).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut seen = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { command, .. } => {
                let name = reg.command(command).name.clone();
                seen.push(name.clone());
                vm.resume(Input::Return(answer(&name))).unwrap();
            }
            _ => return seen,
        }
    }
}

// @spec: bind.question option.question.in-label option.question.stop-command
#[test]
fn question_after_a_stop_returns_from_a_label_with_a_return_type() {
    let src = format!(
        "{HEAD}label pick() -> Option<int> {{\n    let item = @shelf::take(ITEMS)?\n    return Some(item.count)\n}}\n\nlabel keep(item: Item) -> Result<int, str> {{\n    let id = @shelf::put(ITEMS, item)?\n    @shelf::put(ITEMS, item)?\n    return Ok(id)\n}}\n\nlabel start {{\n    let a = call pick()\n    let b = call keep(Item {{ name: \"x\", count: a.unwrap_or(-1) }})\n}}\n"
    );
    // `take` gives nothing, so `pick` returns `None` at once; the first `put` fails, so `save` returns its `Err`
    let seen = run(&src, &|c| match c {
        "shelf::take" => Value::none(),
        _ => Value::err(Value::Str("full".into())),
    });
    assert_eq!(seen, ["shelf::take", "shelf::put"]);
    let seen = run(&src, &|c| match c {
        "shelf::take" => Value::none(),
        _ => Value::ok(Value::Int(1)),
    });
    assert_eq!(seen, ["shelf::take", "shelf::put", "shelf::put"]);
}

// @spec: option.question.in-label
#[test]
fn question_is_refused_in_labels_without_a_fitting_return_type() {
    let src = format!("{HEAD}label start {{\n    let item = @shelf::take(ITEMS)?\n}}\n");
    assert_eq!(
        compile(&src).unwrap_err(),
        [(8, "question_outside_fn".to_string())]
    );
    let src = format!(
        "{HEAD}label pick() -> Option<int> {{\n    @shelf::put(ITEMS, Item {{ name: \"x\", count: 1 }})?\n    return None\n}}\n"
    );
    assert_eq!(
        compile(&src).unwrap_err(),
        [(8, "question_return_type".to_string())]
    );
}
