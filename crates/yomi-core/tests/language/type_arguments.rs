//! Types with type parameters their fields do not use: their type arguments are checked where the type is written and decided.

use yomi_core::{
    Constraint, Package, PackageReg, Program, Registry, Source, Ty, TypeArgProblem, TypeDecl,
    YomiType,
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

// @spec: generic-type.args-written host-type.type-params host-type.check-type-args
#[test]
fn type_arguments_are_checked_where_the_type_is_written_and_decided() {
    let src = "use shelf\n\nstruct Plain { name: str }\n\nconst BAD: shelf::Slot<Plain> = shelf::Slot { name: \"p\" }\nconst ALSO: shelf::Slot<int> = shelf::Slot { name: \"i\" }\n";
    assert_eq!(
        compile(src).unwrap_err(),
        [
            (5, "invalid_type_arg".to_string()),
            (6, "invalid_type_arg".to_string())
        ]
    );
    let src = format!(
        "{HEAD}label start {{\n    let n: int = @shelf::field(ITEMS, \"count\")\n    let s: str = @shelf::field(ITEMS, \"name\")\n}}\n"
    );
    assert!(compile(&src).is_ok());
}

#[test]
fn a_type_argument_without_the_field_is_told_which_field_it_needs() {
    let mut reg = Registry::new();
    reg.package::<Shelf>().unwrap();
    let src = "use shelf\n\nstruct Plain { name: str }\n\nconst BAD: shelf::Slot<Plain> = shelf::Slot { name: \"p\" }\nconst ALSO: shelf::Slot<int> = shelf::Slot { name: \"i\" }\n";
    let d = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .map(|_| ())
        .unwrap_err();
    let told: Vec<_> = (d.iter())
        .map(|d| (d.arg_str("reason"), d.arg_str("field")))
        .collect();
    assert_eq!(
        told,
        [
            (Some("missing_field"), Some("count: int")),
            (Some("not_struct"), Some("")),
        ]
    );
}
