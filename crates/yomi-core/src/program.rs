//! A compiled program (bytecode).

use crate::prelude::*;
use crate::value::OptionValue;

mod bytes;
pub(crate) mod reach;
mod regop;
pub(crate) mod typed;
mod verify;
pub(crate) use verify::{names_register, verify};

pub(crate) use regop::{
    AssertSite, ChanOp, ContractInfo, ContractKind, DeferRange, FreeAt, InlineSite, NEXT_INDEX,
    Reg, RegCode, RegOp,
};

use alloc::sync::Arc;

pub(crate) use crate::base::ops::{
    Action, ArithOp, BodyMap, ChoiceInfo, ChoiceOptInfo, PartMap, PathStep, PlaceRef, StopInfo,
    TextArg, TextPart,
};
pub use crate::base::ops::{IdLine, StopKind};
use crate::base::pool::{Idx, Pool};
use crate::value::{Ty, TypeDecl, Value};

/// The reference to the program that a `Vm` holds. Either a `Program` borrowed from the host, or an extended program
/// built (and owned) by the REPL (section 7.8 of `spec/host/07-repl/`).
#[derive(Debug, Clone)]
pub(crate) enum ProgRef<'a> {
    /// Borrows the `Program` given by the host.
    Borrowed(&'a Program),
    /// A program shared through an `Arc` (`Vm::new_shared`), or an extended one built by the REPL. A VM holds it in an `Arc`
    /// of its own: the instruction loop copies the reference, and VMs on different threads would otherwise count in the
    /// same place at each call.
    #[expect(clippy::redundant_allocation)]
    Shared(Arc<Arc<Program>>),
}

impl ProgRef<'_> {
    pub(crate) fn shared(program: Arc<Program>) -> Self {
        ProgRef::Shared(Arc::new(program))
    }

    /// The reference for another VM, which may run on another thread.
    pub(crate) fn for_other_vm(&self) -> Self {
        match self {
            ProgRef::Borrowed(p) => ProgRef::Borrowed(p),
            ProgRef::Shared(p) => ProgRef::shared((**p).clone()),
        }
    }
}

impl core::ops::Deref for ProgRef<'_> {
    type Target = Program;

    fn deref(&self) -> &Program {
        match self {
            ProgRef::Borrowed(p) => p,
            ProgRef::Shared(p) => p,
        }
    }
}

/// One identity declaration (the display name can be translated by a text table; section 5.2a of
/// `spec/host/05-texts.md`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct IdentityInfo {
    /// The declaring module (an index into `Program::modules`).
    pub module: u32,
    /// The declared name (`案内人`).
    pub name: String,
    /// The display name (original text).
    pub display: String,
    /// The display name as parts of the original text of a body (has no `${expr}`).
    pub parts: Vec<TextPart>,
    /// Where the name and the display name are in the source.
    pub name_at: crate::base::source_pos::SourcePos,
    pub map: alloc::sync::Arc<BodyMap>,
}

/// A local variable.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LocalInfo {
    pub name: String,
    pub ty: Ty,
}

/// Information about where a `call` was placed (used on load to find the position of the caller).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CallSite {
    /// The position of the `Call` instruction. Execution returns to the one after it.
    pub pc: u32,
    /// The content hash (`call` + how the called label is written + original text of the arguments).
    pub hash: u64,
    /// The stable ID written on a `call` (found first on load; not part of `hash`).
    pub id: Option<String>,
    /// The called label (a sequential number across the whole program). [`YIELD_SITE`] for a `yield` line.
    pub target: u32,
    /// Line.
    pub line: u32,
    /// Whether local variables holding iterators are read after the call returns (a stop point inside the called
    /// label then cannot be restored from the save's variables alone; see `StopInfo::fn_live`).
    pub fn_live: bool,
    /// The number given by the liveness check while compiling (only used to fill in `fn_live`).
    #[serde(skip)]
    pub fn_seq: u32,
    /// The local variables after the call returns (and in its block, which can run before that).
    pub locals: crate::base::ops::SiteLocals,
    /// The type of the label value called ([`VALUE_SITE`]).
    pub value: Option<Box<Ty>>,
}

/// Whether a hidden local variable is one of those of the conditions (`#[ensures]`).
pub(crate) fn for_contract(name: &str) -> bool {
    name.starts_with("$old:") || name.starts_with("$oldv:") || name == "$ret"
}

/// The [`CallSite::target`] of a `yield` line.
pub(crate) const YIELD_SITE: u32 = u32::MAX;

/// The [`CallSite::target`] of a `join` (the waiting fiber resumes after it).
pub(crate) const JOIN_SITE: u32 = u32::MAX - 1;

/// The [`CallSite::target`] of a call of a label value.
pub(crate) const VALUE_SITE: u32 = u32::MAX - 2;

/// Between the name of a label and the rest of the name of the hidden label that a stop command arm of a `select` in it runs
/// as.
pub(crate) const ARM_LABEL: &str = "$arm";

/// The label that holds the code of the label `name`, as written: the one around the `select` for an arm of it.
pub(crate) fn written_label(name: &str) -> &str {
    name.split_once(ARM_LABEL).map_or(name, |(label, _)| label)
}

/// The code of a label.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LabelCode {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    pub name: String,
    pub reg: Box<RegCode>,
    /// The line number of each instruction.
    pub lines: Vec<u32>,
    /// Local variables. The first `params` are the parameters.
    pub locals: Vec<LocalInfo>,
    /// The number of parameters.
    pub params: u32,
    /// The return type.
    pub ret: Option<Ty>,
    pub stops: Vec<StopInfo>,
    pub calls: Vec<CallSite>,
    /// `#[history(local)]`: the records of the stop points passed inside leave the history with the label.
    pub local_history: bool,
    /// `#[explore(skip)]`: the exploration answers with a return value instead of running the body.
    pub explore_skip: bool,
}

impl LabelCode {
    /// Whether the label can only be called with `call` (it has parameters or a return type).
    pub fn callable(&self) -> bool {
        self.params > 0 || self.ret.is_some()
    }
}

/// The code of a `fn`. Unlike a label, it has neither stop points nor `call` positions (it does not go into saves).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FnCode {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    pub name: String,
    pub reg: Box<RegCode>,
    pub lines: Vec<u32>,
    /// Local variables. The first `params` are the parameters, followed by `captures` captured values.
    pub locals: Vec<LocalInfo>,
    /// The number of parameters.
    pub params: u32,
    /// The number of captured values (only for lambdas; copied from the function value).
    pub captures: u32,
    /// The parameters that rewrite the caller's place (`&mut`), in order (the `k`-th is `PlaceRef::Ref(k)`).
    pub refs: Vec<u32>,
    /// The parameters the body never rewrites (neither `mut` nor `&mut`), as bits (bit `i` is parameter `i`; only the first
    /// 64). Their values stay as the caller passed them, so they are not counted in the total size of variables.
    pub fixed: u64,
    /// The return type.
    pub ret: Option<Ty>,
    /// The name a save gives function values of this `fn`: `module::name` for a `fn` of the scripts, and for a lambda where
    /// it is written (`module::label#hash:n`: the label or `fn` around it, the hash of its text, and how many lambdas with
    /// the same text came before it there). `None` for `fn`s the compiler makes and for lambdas capturing iterators (their
    /// values are restored by replaying).
    pub site: Option<String>,
}

impl FnCode {
    /// Gives a `fn` that the compiler makes the types of its locals and of its value, which only its typed form
    /// ([`typed`]) depends on. Nothing if `types` is empty.
    pub(crate) fn set_types(&mut self, types: &[Ty], ret: Option<&Ty>) {
        if types.is_empty() {
            return;
        }
        for (l, t) in self.locals.iter_mut().zip(types) {
            l.ty = t.clone();
        }
        self.ret = ret.cloned();
    }

    /// Whether local variable `i` is a parameter in [`FnCode::fixed`].
    #[inline(always)]
    pub(crate) fn is_fixed(fixed: u64, i: usize) -> bool {
        i < 64 && fixed & (1 << i) != 0
    }

    /// Marks the moves out of the parameters in [`FnCode::fixed`] as not counted (their sizes were never counted).
    pub(crate) fn uncount_fixed_takes(&mut self) {
        let fixed = self.fixed;
        for op in &mut self.reg.ops {
            if let RegOp::Take { src, counted, .. } = op
                && FnCode::is_fixed(fixed, *src as usize)
            {
                *counted = false;
            }
        }
    }
}

/// A module variable.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct GlobalInfo {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    /// Whether it is a `persistent var` (false means `save var`). It goes into persistent data, not into saves.
    pub persistent: bool,
    pub name: String,
    pub ty: Ty,
    #[serde(with = "bytes::const_value")]
    pub init: Value,
}

/// The compiled `migrate` blocks and the frozen schemas they use (`spec/language/14-migrate.md`).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct MigrateCode {
    /// In version order.
    pub blocks: Vec<MigrateBlock>,
    /// The frozen schemas, by version.
    pub schemas: alloc::collections::BTreeMap<u32, FrozenSchema>,
}

/// The schema versions and the migrations of a package that the program was compiled with (`CompileOptions::package`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct PackageMigrate {
    pub name: String,
    pub schema_version: u32,
    pub min_save_version: u32,
    pub code: MigrateCode,
}

/// One `migrate N { … }` block.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct MigrateBlock {
    pub version: u32,
    pub ops: Vec<MigrateOp>,
    /// The statements about types, applied when values are fitted to the block's version.
    pub types: TypeStatements,
    /// `convert type`, applied before the values are fitted.
    pub converts: Vec<TypeConvert>,
    pub codes: CodeRenames,
}

/// `rename fn` and `rename label` of a `migrate` block: the old and the new name, without the version (`game::Pen::hit` for
/// a method).
#[derive(Default, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CodeRenames {
    pub fns: Vec<(String, String)>,
    pub labels: Vec<(String, String)>,
}

/// The name of a `fn` in saves ([`FnCode::site`]) as scripts write it: `game::Pen.hit` and `game::Pen.Tool.hit` (a method of
/// a trait) are `game::Pen::hit`.
pub(crate) fn written_fn(site: &str) -> String {
    match (site.find('.'), site.rfind('.')) {
        (Some(ty), Some(method)) => format!("{}::{}", &site[..ty], &site[method + 1..]),
        _ => site.to_string(),
    }
}

/// The statements of a `migrate` block about types, by their names without the version (old names for the older side).
#[derive(Default, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct TypeStatements {
    /// `convert type`: the old type and the new type its values become.
    pub converted: Vec<(String, String)>,
    /// `rename T.a -> U.b`: the old type, the old field and the new field.
    pub field_renames: Vec<(String, String, String)>,
    /// `drop T.a`: the old type and the field.
    pub field_drops: Vec<(String, String)>,
    /// `rename T::A -> U::B`: the old type, the old variant and the new variant.
    pub variant_renames: Vec<(String, String, String)>,
}

/// One `convert type`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct TypeConvert {
    /// The old type as written, without the version (with its type arguments, such as `store::Table<int>`).
    pub old: String,
    /// The old type's name without the version and the type arguments.
    pub old_name: String,
    /// The hidden label that converts a value (parameter 0 is the old value; the result is left on the stack).
    pub label: usize,
    /// Whether the new side is a frozen schema (otherwise the current scripts).
    pub new_frozen: bool,
}

/// One statement of a `migrate` block. Variable names are `module.variable`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum MigrateOp {
    Rename {
        old: String,
        new: String,
        persistent: bool,
    },
    Convert {
        old: String,
        new: String,
        persistent: bool,
        /// The types as written, without version prefixes.
        old_ty: String,
        new_ty: String,
        /// The hidden label that evaluates the expression (parameter 0 is the old value; the result is left on the stack).
        label: usize,
        /// Whether the new side is a frozen schema (otherwise the current scripts).
        new_frozen: bool,
    },
    Drop {
        old: String,
        persistent: bool,
    },
}

/// A frozen schema as the program keeps it: the shapes of the declarations (as in `TypeDecl::signature`), for expanding the
/// types of variables, and the names of the types that have a versioned copy (`v2::game::Item`) for running `convert`.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct FrozenSchema {
    pub decls: Vec<(String, String)>,
    pub versioned: Vec<String>,
    /// The declarations with their default values (names without the version), for fitting values to this version.
    pub types: Vec<TypeDecl>,
}

/// A test of a program: a `fn` or a label with `#[test]` ([`Program::tests`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TestInfo {
    pub(crate) name: String,
    pub(crate) label: bool,
    pub(crate) seed: u64,
}

impl TestInfo {
    /// The path (`module::name`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether it is a label (it can stop) and not a `fn`.
    pub fn is_label(&self) -> bool {
        self.label
    }

    /// The seed of the random numbers it runs with (`#[test(seed = 7)]`, or 0).
    pub fn seed(&self) -> u64 {
        self.seed
    }
}

/// A compiled program (one or more modules).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Program {
    /// The names of the modules (in the order given).
    pub(crate) modules: Vec<String>,
    /// The variables of all modules (in module order, then declaration order).
    pub(crate) globals: Vec<GlobalInfo>,
    /// The labels of all modules (in module order, then declaration order).
    pub(crate) labels: Vec<Arc<LabelCode>>,
    /// The `fn`s of all modules (in module order, then declaration order).
    pub(crate) fns: Vec<Arc<FnCode>>,
    /// The names of the stop commands used.
    pub(crate) commands: Vec<String>,
    /// The names of the effect and query commands used.
    pub(crate) natives: Vec<String>,
    /// The names of the host-declared variables used.
    pub(crate) host_vars: Vec<String>,
    /// The `struct`s and `enum`s declared by users (in module order, then declaration order).
    pub(crate) types: Vec<TypeDecl>,
    /// The versioned copies of the types of the frozen schemas (`v2::game::Item`), for the values that `convert` expressions
    /// make. Instructions number them after `types` ([`Program::decl`]).
    pub(crate) old_types: Vec<TypeDecl>,
    /// The lines that can have stable IDs (in script order; used by `assign-ids`).
    pub(crate) id_sites: Vec<IdSite>,
    /// The calls of host commands (in module order, then source order).
    #[serde(with = "bytes::with_consts")]
    pub(crate) command_calls: Vec<crate::tooling::source_map::CommandCall>,
    /// The calls of labels and `fn`s (in module order, then source order).
    #[serde(with = "bytes::with_consts")]
    pub(crate) unit_calls: Vec<crate::tooling::source_map::UnitCall>,
    /// The string literals of the scripts (in module order, then source order).
    pub(crate) strings: Vec<crate::tooling::source_map::StringLiteral>,
    /// The labels and `fn`s declared in scripts (in module order, then declaration order).
    #[serde(with = "bytes::with_consts")]
    pub(crate) units: Vec<crate::tooling::source_map::UnitDecl>,
    /// Transitions, calls and spawns of named labels (in module order, then source order).
    #[serde(skip)]
    pub(crate) label_transitions: Vec<crate::tooling::source_map::LabelTransition>,
    /// Identity declarations (in module order, then declaration order).
    pub(crate) identities: Vec<IdentityInfo>,
    /// The compiled sources (in the same order, from the start of `modules`). Kept so that the REPL can build an extended
    /// program with added declarations. In the REPL's extended program, the `<repl>` module is not included (shorter than
    /// `modules`).
    #[serde(skip)]
    pub(crate) sources: Arc<[String]>,
    /// Whether it was compiled here (it has `sources`), not read from bytes.
    #[serde(skip)]
    pub(crate) has_sources: bool,
    /// The file kinds given at compile time (`CompileOptions::source_kinds`). Kept for the REPL's extended programs.
    #[serde(skip)]
    pub(crate) source_kinds: Vec<(String, crate::base::ops::SourceKind)>,
    pub(crate) schema_version: u32,
    pub(crate) min_save_version: u32,
    pub(crate) migrate: MigrateCode,
    /// The packages, in the order they are migrated (a package after the packages it depends on).
    pub(crate) package_migrate: Vec<PackageMigrate>,
    /// The root package's name when it is a library (`CompileOptions::root_package`). Kept for `frozen_schema`.
    #[serde(skip)]
    pub(crate) library: Option<String>,
    pub(crate) shared_fns: SharedFns,
    /// For each trait method, the `fn` to call for each kind of value ([`dispatch_key`]).
    #[serde(with = "bytes::sorted_maps")]
    pub(crate) trait_dispatch: Vec<crate::base::hash::HashMap<String, u32>>,
    /// (operator, kind of the left operand) → (kind of the right operand, implementation), for [`RegOp::CallOp`]. A right
    /// kind of `None` takes any value.
    #[serde(with = "bytes::sorted_map")]
    pub(crate) op_dispatch: OpDispatch,
    /// (trait, kind of values) → the type parameters of the `impl` with the traits they must implement.
    #[serde(with = "bytes::sorted_map")]
    pub(crate) dyn_impls: DynImpls,
    /// The `eq` of each kind of value that implements `Eq` (used by `==` and `contains`).
    #[serde(with = "bytes::sorted_map")]
    pub(crate) eq_impls: crate::base::hash::HashMap<String, u32>,
    /// The `cmp` of each kind of value that implements `Ord` (used to order sort keys).
    #[serde(with = "bytes::sorted_map")]
    pub(crate) ord_impls: crate::base::hash::HashMap<String, u32>,
    /// The `fmt` of each kind of value that implements `Display` (used by `${}` and `to_string`).
    #[serde(with = "bytes::sorted_map")]
    pub(crate) display_impls: crate::base::hash::HashMap<String, u32>,
    /// The signatures of the labels, by label index, for the host to start them (`Vm::start_label`). Hidden labels added
    /// after the declared ones have none.
    pub(crate) label_entries: Vec<EntrySig>,
    /// The signatures of the declared `fn`s, by `fn` index, for the host to call them (`Vm::call_fn`). Lambdas and hidden
    /// `fn`s have none.
    pub(crate) fn_entries: Vec<EntrySig>,
    /// The names of `types` that values carry, made once so that building a value shares them instead of allocating.
    #[serde(skip)]
    pub(crate) value_names: Vec<crate::value::ValueNames>,
    /// The conditions of the `impl`s in `eq_impls` and `display_impls` that have some (made once instead of at each use).
    #[serde(skip)]
    pub(crate) impl_bounds: ImplBounds,
    /// For each `fn`, the default values of its local variables after the parameters (made once instead of at each call).
    #[serde(skip)]
    pub(crate) fn_defaults: Vec<Box<[Value]>>,
    /// For each `fn`, its typed form if it has one.
    #[serde(skip)]
    pub(crate) typed: Vec<Option<Box<typed::TypedCode>>>,
    /// For each label, the typed form of its loops if it has one.
    #[serde(skip)]
    pub(crate) typed_labels: typed::LabelForms,
    /// For each type of a local variable of a label or `fn`, whether its values can hold function values and iterators
    /// (found once instead of each time the variables are saved or listed; see [`Program::holds_fn`]).
    #[serde(skip)]
    pub(crate) local_holds: crate::base::hash::HashMap<Ty, Holds>,
    /// For each module variable, whether its values can hold function values and handles (found once, like `local_holds`).
    #[serde(skip)]
    pub(crate) global_holds: Vec<GlobalHolds>,
    /// The indices of the modules that are package sources (`spec/host/03-packages.md` 3.1a), in ascending order.
    pub(crate) package_modules: Vec<u32>,
    /// The `#[test]` `fn`s and labels of the scripts, in the order they run (see [`Program::tests`]).
    pub(crate) tests: Vec<TestInfo>,
    /// The private fields of `struct`s, by type name (left out of `${}`; `spec/language/03-items/04-structs-enums.md` 3.4).
    #[serde(with = "bytes::sorted_map")]
    pub(crate) private_fields: crate::base::hash::HashMap<String, Vec<String>>,
    /// The schema tables of saves and persistent data (made from the types and variables, with the host-declared variables
    /// of the registry it was compiled with or read with).
    #[serde(skip)]
    pub(crate) schemas: Arc<crate::value::schema::Schemas>,
}

/// Kind of values → the type parameters of its `impl` with the traits they must implement.
pub(crate) type KindBounds = crate::base::hash::HashMap<String, Vec<(String, Vec<String>)>>;

/// The `impl`s of built-in traits that hold only for some type arguments (`impl<T: Show> Display for B<T>`).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ImplBounds {
    eq: KindBounds,
    display: KindBounds,
}

/// Whether values of a type can hold function values ([`Ty::holds_fn`]) and iterators ([`Ty::holds_iter`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Holds {
    pub fns: bool,
    pub iters: bool,
}

/// What the values of a module variable can hold (`dyn` values can hold either).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GlobalHolds {
    pub fns: bool,
    pub handles: bool,
}

impl Holds {
    fn of(ty: &Ty, types: &[TypeDecl]) -> Holds {
        Holds {
            fns: ty.holds_fn(types),
            iters: ty.holds_iter(types),
        }
    }
}

impl Program {
    /// The type that an instruction names by number: one of `types`, then one of `old_types`.
    pub(crate) fn decl(&self, ty: u32) -> Option<&TypeDecl> {
        let i = ty as usize;
        let old = || self.old_types.get(i - self.types.len());
        self.types.get(i).or_else(old)
    }

    /// [`Ty::holds_fn`] with the program's types, read from what was found when the program was made for the types of
    /// local variables.
    pub(crate) fn holds_fn(&self, ty: &Ty) -> bool {
        self.holds(ty).fns
    }

    /// [`Ty::holds_iter`] with the program's types, like [`Program::holds_fn`].
    pub(crate) fn holds_iter(&self, ty: &Ty) -> bool {
        self.holds(ty).iters
    }

    fn holds(&self, ty: &Ty) -> Holds {
        match self.local_holds.get(ty) {
            Some(h) => *h,
            None => self.holds_of(ty),
        }
    }

    fn holds_of(&self, ty: &Ty) -> Holds {
        let mut h = Holds::of(ty, &self.types);
        // A `dyn` value with a table holds the function values of the table
        h.fns |= self.has_dyn_table(ty);
        h
    }

    /// Whether values of the type can hold `dyn` values with a table (also in the fields of `struct`s and `enum`s).
    pub(crate) fn has_dyn_table(&self, ty: &Ty) -> bool {
        let table = |t: &Ty| match t {
            Ty::Dyn(t) => self
                .dyn_impls
                .contains_key(&(t.to_string(), crate::value::DYN_TABLE_TYPE.to_string())),
            _ => false,
        };
        crate::value::HoldsWalk::run_with(&self.types, &table, false, ty)
    }

    /// Whether the value holds a lambda (which a module variable cannot keep: its name in saves changes with its text).
    pub(crate) fn holds_lambda(&self, v: &Value) -> bool {
        let mut todo = vec![v];
        while let Some(v) = todo.pop() {
            match v {
                Value::Fn(fv) => {
                    if self
                        .fns
                        .get(fv.f as usize)
                        .is_none_or(|c| c.name == LAMBDA_NAME)
                    {
                        return true;
                    }
                    todo.extend(fv.captures.iter());
                }
                Value::List(items) => todo.extend(items.as_slice().iter()),
                Value::Map(entries) => todo.extend(entries.entries().map(|(_, v)| v)),
                Value::Option(OptionValue(Some(inner))) => todo.push(inner),
                Value::Result(r) => todo.push(r.get().unwrap_or_else(|e| e)),
                Value::Struct(st) | Value::Tuple(st) => todo.extend(st.values().iter()),
                Value::Enum(e) => todo.extend(e.args().iter()),
                _ => {}
            }
        }
        false
    }

    /// Finds [`GlobalHolds`] for each module variable.
    pub(crate) fn make_global_holds(&self) -> Vec<GlobalHolds> {
        self.globals
            .iter()
            .map(|g| {
                let dynamic = g.ty.holds_dyn(&self.types);
                GlobalHolds {
                    fns: dynamic || g.ty.holds_fn(&self.types),
                    handles: dynamic || g.ty.holds_handle(&self.types),
                }
            })
            .collect()
    }

    /// Finds [`Holds`] for the types of the local variables of the labels and `fn`s, once each.
    pub(crate) fn make_local_holds(&self) -> crate::base::hash::HashMap<Ty, Holds> {
        let mut out = crate::base::hash::HashMap::default();
        let locals = self.labels.iter().flat_map(|l| l.locals.iter());
        for l in locals.chain(self.fns.iter().flat_map(|f| f.locals.iter())) {
            if !out.contains_key(&l.ty) {
                out.insert(l.ty.clone(), self.holds_of(&l.ty));
            }
        }
        out
    }
}

/// What the host needs to start a label or call a `fn`: the parameter types and defaults.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct EntrySig {
    pub params: Vec<crate::value::Ty>,
    #[serde(with = "bytes::const_opt_values")]
    pub defaults: Vec<Option<Value>>,
    /// Why the host cannot use it (`yields`, `generic`), if so.
    pub blocked: Option<Blocked>,
}

/// Why the host cannot start a label or call a `fn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Blocked {
    Yields,
    Generic,
    MutRef,
}

impl Blocked {
    /// The reason as `VmErrorKind::EntryNotCallable` gives it.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Blocked::Yields => "yields",
            Blocked::Generic => "generic",
            Blocked::MutRef => "mut_ref",
        }
    }
}

/// The hidden `fn`s the compiler made once and shares between the places that need them (indices into `Program::fns`).
/// A method of `Option` or `Result` without a function argument has one for the types it is used with. Kept so that code compiled on top of the program (an expression the debugger evaluates) reuses them.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct SharedFns {
    #[serde(with = "bytes::sorted_map")]
    pub hofs: crate::base::hash::HashMap<crate::base::ops::Hof, u32>,
    #[serde(with = "bytes::sorted_map")]
    pub options: crate::base::hash::HashMap<(crate::base::ops::OptMethod, Vec<Ty>), u32>,
    #[serde(with = "bytes::sorted_map")]
    pub results: crate::base::hash::HashMap<(crate::base::ops::ResMethod, Vec<Ty>), u32>,
}

/// One line that can have a stable ID (a plain line, quote line, option text, stop command line or `call`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct IdSite {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    /// The name of the label it belongs to.
    pub label: String,
    /// The kind (option texts are `Choice`).
    pub kind: IdLine,
    /// The stable ID written.
    pub id: Option<String>,
    /// When there is no ID, the position to append `#id` (line and column; columns are 1-based in characters).
    pub line: u32,
    pub col: u32,
}

/// The name of the hidden function that passes `T::name` to a `fn` whose type parameter has an associated function. Its
/// position is not shown: errors and `ctx.caller()` go out to the code that called it.
/// The name of the `fn`s made from lambdas.
pub(crate) const LAMBDA_NAME: &str = "<lambda>";

pub(crate) const HIDDEN_ASSOC_NAME: &str = "<assoc>";

/// How the hidden function value of the method `method` of the trait `full` is named after the type it is for.
pub(crate) fn table_method_name(full: &str, method: &str) -> String {
    format!("{full}/{method}")
}

impl Program {
    /// Whether the module is the source of a package (`spec/host/03-packages.md` 3.1a).
    pub(crate) fn is_package_module(&self, module: u32) -> bool {
        self.package_modules.binary_search(&module).is_ok()
    }

    /// Whether positions in this code are replaced by the nearest call from outside: a package's source, or a function
    /// the compiler makes (that of `T::name`, `<map>`, …), which has no lines of its own.
    pub(crate) fn is_hidden_code(&self, f: Option<usize>, module: u32) -> bool {
        self.is_package_module(module)
            || f.is_some_and(|f| {
                let name = self.fns[f].name.as_str();
                name.starts_with('<') && name != LAMBDA_NAME
            })
    }

    /// The number of modules that are not package sources.
    pub(crate) fn script_module_count(&self) -> usize {
        self.modules.len() - self.package_modules.len()
    }
}

impl Program {
    #[cfg(feature = "repl")]
    /// The file kind a module was compiled with.
    pub(crate) fn source_kind_of(&self, module: &str) -> crate::base::ops::SourceKind {
        self.source_kinds
            .iter()
            .find(|(m, _)| crate::base::ident::normalize_name(m) == module)
            .map_or(crate::base::ops::SourceKind::Core, |(_, k)| *k)
    }
    /// The hash of the schema table of this program's saves (compare it with the header's
    /// [`SaveHeader::schema_hash`](crate::SaveHeader::schema_hash) of a save: equal hashes mean the save's types and
    /// variables are the program's).
    pub fn save_schema_hash(&self) -> u64 {
        self.schemas.save.as_ref().map_or(0, |s| s.hash)
    }

    /// The hash of the schema table of this program's persistent data (compare it with the header's
    /// [`SaveHeader::schema_hash`](crate::SaveHeader::schema_hash) of persistent data).
    pub fn persistent_schema_hash(&self) -> u64 {
        self.schemas.persistent.as_ref().map_or(0, |s| s.hash)
    }

    /// The schema version of the scripts (the largest `N` of the `migrate N` blocks; 1 when there are none).
    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// The oldest save schema version that can still be loaded (`min_save_version`; 1 when not written).
    pub fn min_save_version(&self) -> u32 {
        self.min_save_version
    }

    /// The schema version of each package the program was compiled with (`CompileOptions::package`), in the order they
    /// are migrated: the largest `N` of the package's `migrate N` blocks, 1 when there are none. The root package's is
    /// [`Program::schema_version`].
    pub fn package_schema_versions(&self) -> Vec<(String, u32)> {
        self.package_migrate
            .iter()
            .map(|p| (p.name.clone(), p.schema_version))
            .collect()
    }

    /// Declarations of `struct`s and `enum`s declared by users (in module order, then declaration order).
    pub fn types(&self) -> &[TypeDecl] {
        &self.types
    }

    /// The bodies that a text table can replace, in script order: display names of identities (`identity:module.name`, in
    /// declaration order), followed by, in the order of modules, labels, stop points and options as written, plain lines,
    /// quote lines and options, and stop command lines whose translatable arguments (such as input prompts) are written as
    /// string literals. Each has the explicit key (when it has a stable ID) and the derived key.
    pub(crate) fn text_items(&self) -> Vec<TextItem<'_>> {
        let mut out = Vec::new();
        for d in &self.identities {
            out.push(TextItem {
                keys: vec![identity_key(&self.modules[d.module as usize], &d.name)],
                parts: d.parts.as_slice(),
            });
        }
        for l in &self.labels {
            let path = crate::base::ident::join(&self.modules[l.module as usize], &l.name);
            let mut seen: crate::base::hash::HashMap<u64, u32> =
                crate::base::hash::HashMap::default();
            for st in &l.stops {
                let n = item_count(st);
                for oi in 0..n {
                    // Options written as expressions are not bodies
                    let Some(h) = item_hash(st, oi) else {
                        continue;
                    };
                    let c = seen.entry(h).or_insert(0);
                    *c += 1;
                    let mut keys = Vec::new();
                    let (id, parts) = match &st.choice {
                        Some(ch) => (ch.options[oi].id.as_ref(), ch.options[oi].text.as_slice()),
                        None => (st.id.as_ref(), st.text.as_slice()),
                    };
                    if let Some(id) = id {
                        keys.push(format!("{}#{id}", written_label(&path)));
                    }
                    keys.push(derived_key_text(&path, h, *c));
                    out.push(TextItem { keys, parts });
                }
            }
        }
        out
    }

    /// The derived text key (`module.label@hash`, with `~n` for the second and later with the same hash in the label) of the
    /// `opt`-th body (an option for a choice, `0` otherwise) of the stop point `stop` of the label `label`.
    pub(crate) fn derived_key(&self, label: usize, stop: usize, opt: usize) -> Option<String> {
        let l = self.labels.get(label)?;
        let h = item_hash(l.stops.get(stop)?, opt)?;
        let mut count = 1;
        for (i, st) in l.stops[..=stop].iter().enumerate() {
            let upto = if i == stop { opt } else { item_count(st) };
            count += (0..upto).filter(|&o| item_hash(st, o) == Some(h)).count() as u32;
        }
        let path = crate::base::ident::join(&self.modules[l.module as usize], &l.name);
        Some(derived_key_text(&path, h, count))
    }

    /// The text table key for the `Identity` of a quote line (the declared name and the original display name). `module` is
    /// the name of the module containing the quote line. When multiple modules have declarations with the same name and
    /// display name, the one in `module` comes first.
    pub(crate) fn identity_key_of(&self, module: &str, id: &str, display: &str) -> Option<String> {
        let mut found = self
            .identities
            .iter()
            .filter(|d| d.name == id && d.display == display)
            .map(|d| self.modules[d.module as usize].as_str());
        let first = found.next()?;
        let m = if first == module || found.any(|m| m == module) {
            module
        } else {
            first
        };
        Some(identity_key(m, id))
    }

    /// The bodies that a text table can replace and that are inside labels (plain lines, quote lines, options and
    /// translatable arguments of stop commands), with where they are in the source, in the order of the text table template
    /// (`spec/host/13-source-map.md` 13.2). Display names of identities are not included.
    pub fn bodies(&self) -> Vec<crate::tooling::source_map::Body> {
        use crate::tooling::source_map::{Body, BodyKind};
        let mut out = Vec::new();
        for l in &self.labels {
            let module = &self.modules[l.module as usize];
            let path = crate::base::ident::join(module, &l.name);
            let mut seen: crate::base::hash::HashMap<u64, u32> =
                crate::base::hash::HashMap::default();
            for st in &l.stops {
                let n = item_count(st);
                for oi in 0..n {
                    // Options written as expressions are not bodies
                    let Some(h) = item_hash(st, oi) else {
                        continue;
                    };
                    let c = seen.entry(h).or_insert(0);
                    *c += 1;
                    let (kind, id, parts, map, option) = match &st.choice {
                        Some(ch) => {
                            let o = &ch.options[oi];
                            (
                                BodyKind::ChoiceOption,
                                o.id.as_ref(),
                                &o.text,
                                o.map.as_deref(),
                                Some(oi as u32),
                            )
                        }
                        None => {
                            let kind = match st.kind {
                                StopKind::Plain => BodyKind::Plain,
                                StopKind::Quote => BodyKind::Quote,
                                _ => BodyKind::CommandArg,
                            };
                            (kind, st.id.as_ref(), &st.text, st.map.as_deref(), None)
                        }
                    };
                    let Some(map) = map else {
                        continue;
                    };
                    out.push(Body {
                        module: module.clone(),
                        label: written_label(&l.name).to_string(),
                        kind,
                        id: id.cloned(),
                        key: derived_key_text(&path, h, *c),
                        identity: map.identity.clone(),
                        stop: crate::tooling::source_map::SourcePos::new(st.line, st.col),
                        option,
                        range: map.range,
                        parts: body_parts(parts, &map.parts),
                    });
                }
            }
        }
        out
    }

    /// The `identity` declarations of the scripts with where their names and display names are, in the order of the text
    /// table template (module order, then declaration order; `spec/host/13-source-map.md` 13.5).
    pub fn identities(&self) -> Vec<crate::tooling::source_map::IdentityDecl> {
        use crate::tooling::source_map::IdentityDecl;
        self.identities
            .iter()
            .map(|d| {
                let module = self.modules[d.module as usize].clone();
                let spans = d
                    .map
                    .parts
                    .iter()
                    .flat_map(|p| match p {
                        PartMap::Text(s) => s.as_slice(),
                        PartMap::Interp(..) => &[],
                    })
                    .copied()
                    .collect();
                IdentityDecl {
                    key: identity_key(&module, &d.name),
                    module,
                    name: d.name.clone(),
                    display: d.display.clone(),
                    name_at: d.name_at,
                    range: d.map.range,
                    spans,
                }
            })
            .collect()
    }

    /// The calls of host commands written in the scripts, in module order, then source order: `@` calls of effect and stop
    /// commands, and query commands called in expressions (`spec/host/13-source-map.md` 13.4). Calls of `fn`s, built-in
    /// functions and methods, calls made from sugar, and the `migrations` module are not included.
    pub fn command_calls(&self) -> Vec<crate::tooling::source_map::CommandCall> {
        self.command_calls.clone()
    }

    /// The calls of labels and `fn`s written in the scripts, in module order, then source order: `call` of labels and
    /// calls of `fn`s by name (`spec/host/13-source-map.md` 13.6). Calls of `fn` values, methods, associated functions,
    /// the infix form, `jump`, calls inside package sources and the `migrations` module are not included.
    pub fn unit_calls(&self) -> Vec<crate::tooling::source_map::UnitCall> {
        self.unit_calls.clone()
    }

    /// The string literals written in the scripts, with where each character is, in module order, then source order
    /// (`spec/host/13-source-map.md` 13.8). Package sources and the `migrations` module are not included.
    pub fn string_literals(&self) -> Vec<crate::tooling::source_map::StringLiteral> {
        self.strings.clone()
    }

    /// The labels and `fn`s declared in the scripts with their parameters, in module order, then declaration order
    /// (`spec/host/13-source-map.md` 13.7). Package sources, methods, lambdas and functions the compiler makes are not
    /// included.
    pub fn units(&self) -> Vec<crate::tooling::source_map::UnitDecl> {
        self.units.clone()
    }

    /// Transitions, calls and spawns of named labels written in the scripts, in module order, then source order
    /// (`spec/host/13-source-map.md` 13.9). Inline `spawn { ... }`, package sources and the `migrations` module are
    /// not included.
    pub fn label_transitions(&self) -> Vec<crate::tooling::source_map::LabelTransition> {
        self.label_transitions.clone()
    }

    /// Whether the scripts have contract attributes (`#[requires]`, `#[ensures]`, `#![invariant]`) that the program
    /// checks (`spec/language/03-items/10-contracts.md`). Package sources are not counted.
    pub fn has_contracts(&self) -> bool {
        let labels = self.labels.iter().map(|c| (c.module, &c.reg));
        let fns = self.fns.iter().map(|c| (c.module, &c.reg));
        labels.chain(fns).any(|(module, reg)| {
            !self.is_package_module(module)
                && reg
                    .ops
                    .iter()
                    .any(|op| matches!(op, RegOp::ContractFail { .. }))
        })
    }

    /// The writes of module variables (`save var` and `persistent var`) in the code of the labels of the scripts, in module
    /// order, then label order, then line order (`spec/host/13-source-map.md` 13.10). Writes in an inline `spawn { ... }`
    /// or a block passed to a label belong to the label written around it. Package sources and the `migrations` module are
    /// not included. A write is listed once per label, variable and line.
    pub fn variable_writes(&self) -> Vec<crate::tooling::source_map::VariableWrite> {
        self.variable_accesses(true)
    }

    /// The reads of module variables (`save var` and `persistent var`) in the code of the labels of the scripts, in the
    /// same order and form as [`Program::variable_writes`] (`spec/host/13-source-map.md` 13.11). A compound assignment
    /// (`x += 1`) is both a read and a write; a `&mut` argument and a method that changes the value in place
    /// (`list.push(v)`) are writes only.
    pub fn variable_reads(&self) -> Vec<crate::tooling::source_map::VariableWrite> {
        self.variable_accesses(false)
    }

    fn variable_accesses(&self, writes: bool) -> Vec<crate::tooling::source_map::VariableWrite> {
        use crate::base::ops::PlaceRef;
        use crate::tooling::source_map::VariableWrite;
        let mut out: Vec<((u32, usize, u32), VariableWrite)> = Vec::new();
        let mut seen = alloc::collections::BTreeSet::new();
        for code in &self.labels {
            if self.is_package_module(code.module) || code.name.starts_with('<') {
                continue;
            }
            let label = code.name.split('$').next().unwrap_or(&code.name);
            let order = self
                .labels
                .iter()
                .position(|l| l.module == code.module && l.name == label)
                .unwrap_or(usize::MAX);
            let mut found: Vec<(u32, usize)> = Vec::new();
            for (pc, op) in code.reg.ops.iter().enumerate() {
                let g = match (writes, op) {
                    (true, RegOp::StoreGlobal { g, .. })
                    | (
                        true,
                        RegOp::Mutate {
                            place: PlaceRef::Global(g),
                            ..
                        }
                        | RegOp::PushRef {
                            place: PlaceRef::Global(g),
                            ..
                        },
                    )
                    | (false, RegOp::LoadGlobal { g, .. })
                    | (
                        false,
                        RegOp::LoadField {
                            place: PlaceRef::Global(g),
                            ..
                        },
                    ) => *g,
                    _ => continue,
                };
                let at = code.reg.inline_at(pc).map_or(pc, |site| site.call as usize);
                found.push((g, at));
            }
            // A `&mut` argument counts as a write at the call, whether or not the callee writes it
            if writes {
                for site in &code.reg.inlines {
                    for place in &site.places {
                        if let PlaceRef::Global(g) = place {
                            found.push((*g, site.call as usize));
                        }
                    }
                }
            }
            for (g, pc) in found {
                let line = code.lines.get(pc).copied().unwrap_or(0);
                if !seen.insert((code.module, label.to_string(), g, line)) {
                    continue;
                }
                let info = &self.globals[g as usize];
                out.push((
                    (code.module, order, line),
                    VariableWrite {
                        module: self.modules[code.module as usize].clone(),
                        label: label.to_string(),
                        var_module: self.modules[info.module as usize].clone(),
                        var: info.name.clone(),
                        persistent: info.persistent,
                        line,
                    },
                ));
            }
        }
        out.sort_by_key(|(key, _)| *key);
        out.into_iter().map(|(_, w)| w).collect()
    }

    /// The module variables (`save var` and `persistent var`) declared in the scripts, in declaration order
    /// (`spec/host/13-source-map.md` 13.13). Variables of package sources and of the host are not included.
    pub fn module_variables(&self) -> Vec<crate::tooling::source_map::ModuleVariable> {
        self.globals
            .iter()
            .filter(|g| !self.is_package_module(g.module))
            .map(|g| crate::tooling::source_map::ModuleVariable {
                module: self.modules[g.module as usize].clone(),
                name: g.name.clone(),
                persistent: g.persistent,
                ty: g.ty.name(),
            })
            .collect()
    }

    /// The stop points of the labels of the scripts, in the order of the compiled labels, then source order
    /// (`spec/host/13-source-map.md` 13.12). Stop points in an inline `spawn { ... }` or a block passed to a label belong
    /// to the label written around it. Package sources and the `migrations` module are not included.
    pub fn stop_points(&self) -> Vec<crate::tooling::source_map::StopPoint> {
        use crate::tooling::source_map::StopPoint;
        let mut out = Vec::new();
        for code in &self.labels {
            if self.is_package_module(code.module) || code.name.starts_with('<') {
                continue;
            }
            // An inline `spawn { ... }` or a block passed to a label belongs to the label written around it
            let label = code.name.split('$').next().unwrap_or(&code.name);
            let module = &self.modules[code.module as usize];
            let base = crate::base::ident::join(module, written_label(&code.name));
            for st in &code.stops {
                let command = (st.kind == crate::base::ops::StopKind::Command)
                    .then(|| {
                        self.command_calls
                            .iter()
                            .find(|c| {
                                c.kind == crate::CommandKind::Stop
                                    && &c.module == module
                                    && c.unit == label
                                    && c.range.start.line == st.line
                            })
                            .map(|c| c.name.clone())
                    })
                    .flatten();
                let name = match &st.id {
                    Some(id) => format!("{base}#{id}"),
                    None => format!("{base}:{}", st.line),
                };
                out.push(StopPoint {
                    module: module.clone(),
                    label: label.to_string(),
                    name,
                    id: st.id.clone(),
                    kind: st.kind.code().to_string(),
                    command,
                    line: st.line,
                });
            }
        }
        out
    }

    /// The name of the first module (for a program with one module, that module).
    pub fn module(&self) -> &str {
        self.modules.first().map_or("", String::as_str)
    }

    /// The list of module names (in the order passed to compilation). The sources of packages are not included.
    pub fn module_names(&self) -> impl Iterator<Item = &str> {
        self.modules
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.is_package_module(*i as u32))
            .map(|(_, m)| m.as_str())
    }

    /// The list of label names of the first module (in declaration order).
    pub fn label_names(&self) -> impl Iterator<Item = &str> {
        self.labels
            .iter()
            .filter(|l| l.module == 0 && written_label(&l.name) == l.name)
            .map(|l| l.name.as_str())
    }

    /// The list of label names of the given module (in declaration order). Empty if the module does not exist.
    pub fn labels_of(&self, module: &str) -> Vec<&str> {
        let Some(idx) = self.modules.iter().position(|m| m == module) else {
            return Vec::new();
        };
        self.labels
            .iter()
            .filter(|l| l.module as usize == idx && written_label(&l.name) == l.name)
            .map(|l| l.name.as_str())
            .collect()
    }
}

/// The text table key for the display name of an identity (`identity:module.name`; line keys contain `#`, so they do not
/// collide).
pub(crate) fn identity_key(module: &str, name: &str) -> String {
    format!("identity:{module}::{name}")
}

/// One body that a text table can replace ([`Program::text_items`]).
pub(crate) struct TextItem<'a> {
    /// The keys it is found by, in order of preference: the explicit key (when it has a stable ID), then the derived key.
    /// Identities have only one.
    pub keys: Vec<String>,
    /// The original text.
    pub parts: &'a [TextPart],
}

/// The number of bodies of a stop point that a text table can replace.
fn item_count(st: &StopInfo) -> usize {
    match (&st.choice, st.kind) {
        (Some(c), _) => c.options.len(),
        (None, StopKind::Command) => usize::from(st.text_arg.is_some()),
        (None, _) => 1,
    }
}

/// The hash a derived key is made from: the `hash` of the stop point, or for an option, the hash of its body.
fn item_hash(st: &StopInfo, opt: usize) -> Option<u64> {
    match &st.choice {
        Some(c) => {
            let o = c.options.get(opt)?;
            o.translatable.then(|| source_hash(&source_text(&o.text)))
        }
        None => (opt == 0 && item_count(st) == 1).then_some(st.hash),
    }
}

fn derived_key_text(path: &str, hash: u64, nth: u32) -> String {
    if nth <= 1 {
        format!("{path}@{hash:016x}")
    } else {
        format!("{path}@{hash:016x}~{nth}")
    }
}

/// The body of an item as the fingerprint of a translation sees it: its characters, each `${expr}` as U+0001.
pub(crate) fn source_text(parts: &[TextPart]) -> String {
    let mut out = String::new();
    for p in parts {
        match p {
            TextPart::Lit(t) => out.push_str(t),
            TextPart::Interp => out.push('\u{1}'),
        }
    }
    out
}

/// The fingerprint of the body of an item (`TextTable::source_hash`).
pub(crate) fn source_hash(text: &str) -> u64 {
    fnv1a(&[text.as_bytes()])
}

/// FNV-1a (64 bits). Gives the same value on every platform.
pub(crate) fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in *p {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// (trait, kind of values) → the type parameters of the `impl`, each with the traits it must implement.
pub(crate) type DynImpls = crate::base::hash::HashMap<(String, String), Vec<(String, Vec<String>)>>;

/// See [`Program::op_dispatch`].
pub(crate) type OpDispatch =
    crate::base::hash::HashMap<(u8, String), Vec<(Option<String>, OpEntry)>>;

/// An implementation of an operator chosen at run time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum OpEntry {
    /// A `fn` of a script's `impl`.
    Fn(u32),
    /// A host's query (an index into `Program::natives`).
    Native(u32),
}

/// The operators of [`RegOp::CallOp`], by index (the order of the operator traits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum DynOp {
    Arith(crate::base::ops::ArithOp),
    Bits(crate::base::ops::BinOp),
    Neg,
    Pos,
    Not,
}

impl DynOp {
    pub(crate) fn from_index(i: u8) -> Self {
        use crate::base::ops::{ArithOp, BinOp};
        match i {
            0 => DynOp::Arith(ArithOp::Add),
            1 => DynOp::Arith(ArithOp::Sub),
            2 => DynOp::Arith(ArithOp::Mul),
            3 => DynOp::Arith(ArithOp::Div),
            4 => DynOp::Arith(ArithOp::Rem),
            5 => DynOp::Bits(BinOp::BitAnd),
            6 => DynOp::Bits(BinOp::BitOr),
            7 => DynOp::Bits(BinOp::BitXor),
            8 => DynOp::Bits(BinOp::Shl),
            9 => DynOp::Bits(BinOp::Shr),
            10 => DynOp::Neg,
            11 => DynOp::Pos,
            _ => DynOp::Not,
        }
    }
}

impl Program {
    /// The implementation of the operator `op` of a script or host type for these operands (`None` for built-in types).
    pub(crate) fn op_entry(&self, op: u8, lhs: &Value, rhs: Option<&Value>) -> Option<OpEntry> {
        let key = dispatch_key(lhs)?;
        let rk = rhs.and_then(operand_key);
        let entries = self.op_dispatch.get(&(op, key.to_string()))?;
        entries
            .iter()
            .find(|(r, _)| r.as_deref() == rk)
            .or_else(|| entries.iter().find(|(r, _)| r.is_none()))
            .map(|(_, e)| *e)
    }
}

/// The key of tuples as the right operand: `(n)`, by the number of elements.
pub(crate) const TUPLE_KEYS: [&str; crate::value::MAX_TUPLE] = [
    "(1)", "(2)", "(3)", "(4)", "(5)", "(6)", "(7)", "(8)", "(9)", "(10)", "(11)", "(12)",
];

/// The kind of a right operand that the implementations of an operator are told apart by: [`dispatch_key`], and a key for
/// each other type that can be written there.
fn operand_key(v: &Value) -> Option<&str> {
    match v {
        Value::Tuple(t) => TUPLE_KEYS.get(t.fields().len().checked_sub(1)?).copied(),
        Value::Unit => Some("()"),
        Value::Iter(_) => Some(crate::value::ITER_TYPE),
        _ => dispatch_key(v),
    }
}

/// The slot of the method `lerp` of the built-in trait `Lerp` (the built-in traits `Eq`, `Ord` and `Lerp` take the first
/// slots in that order).
pub(crate) const LERP_SLOT: u32 = 2;

/// Set in the slot of `RegOp::CallTrait` when the first argument only chooses the `fn` and is not passed (`Self::f(…)` in
/// a method that takes `self`).
pub(crate) const BY_SELF: u32 = 1 << 31;

/// The slot of the method `lerp` of the built-in trait `Lerp<fixed>` (declared after `Display` and `Default`).
pub(crate) const LERP_FIXED_SLOT: u32 = 5;

/// The kind of a value that trait implementations are chosen by: the name of a `struct` or `enum`, or the name of a scalar
/// type. `None` for values that cannot have implementations.
pub(crate) fn dispatch_key(v: &Value) -> Option<&str> {
    Some(match v {
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Fixed(_) => "fixed",
        Value::Bool(_) => "bool",
        Value::Char(_) => "char",
        Value::Str(_) => "str",
        Value::Identity(_) => "Identity",
        Value::Struct(s) => s.ty(),
        Value::Enum(e) => e.ty(),
        Value::List(_) => "list",
        Value::Map(_) => "map",
        Value::Option(_) => "Option",
        Value::Result(_) => "Result",
        _ => return None,
    })
}

impl Program {
    /// Whether `v` is known, without looking inside, to be a value of `ty` (and within the depth limit): a `struct` or
    /// `enum` that this program's script made with the shape of a type without type parameters (its contents were
    /// checked when they were made, and the VM keeps its values within the depth limit). `false` means "unknown", not
    /// "does not match". (A `list` of such values is not trusted: a list made by the host could add one level of depth.)
    pub(crate) fn made_as(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        use crate::value::Ty;
        let index = |name: &str| {
            self.types
                .iter()
                .position(|d| *d.name == *name && d.params.is_empty())
        };
        match (v, ty) {
            (Value::Struct(st), Ty::Struct(name, args)) if args.is_empty() && st.is_typed() => {
                index(name).is_some_and(|i| {
                    self.value_names[i]
                        .shape
                        .as_ref()
                        .is_some_and(|s| Shared::ptr_eq(s, st.shape()))
                })
            }
            (Value::Enum(e), Ty::Enum(name, args)) if args.is_empty() && e.is_typed() => {
                index(name).is_some_and(|i| Shared::ptr_eq(&self.value_names[i].ty, e.ty_arc()))
            }
            _ => false,
        }
    }

    /// The default value of a type, sharing the names and shapes of the program's types.
    pub(crate) fn default_value(&self, ty: &crate::value::Ty) -> Value {
        ty.default_with(&self.types, Some(&self.value_names))
    }
}

impl Program {
    /// [`Program::fits_with`] without looking into handles.
    #[cfg(any(feature = "dev", feature = "repl"))]
    pub(crate) fn fits(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        self.fits_with(v, ty, &|_, _| true)
    }

    /// Whether the value fits type `ty`: [`Value::matches_in`], and every `dyn` value in it is of a kind that implements
    /// its trait in this program. Also asks `handle` whether each handle of a flow or a channel in the value can be of the type
    /// argument it has there (the handle itself does not know what its flow returns or its channel carries).
    pub(crate) fn fits_with(
        &self,
        v: &Value,
        ty: &crate::value::Ty,
        handle: &dyn Fn(&Value, &crate::value::Ty) -> bool,
    ) -> bool {
        v.matches_in(ty, &self.types) && self.dyn_fits(v, ty, &[], handle)
    }

    fn dyn_fits(
        &self,
        v: &Value,
        ty: &crate::value::Ty,
        params: &[(String, Vec<String>)],
        handle: &dyn Fn(&Value, &crate::value::Ty) -> bool,
    ) -> bool {
        use crate::value::{Ty, TypeKind, find_type};
        match (v, ty) {
            (_, Ty::Dyn(t)) => self.implements_value(v, t),
            (Value::Fn(fv), Ty::Fn(ps, ret)) => self.fn_has_type(fv.f, ps, ret),
            (Value::Label(l), Ty::Label(ps, ret)) => self.label_has_type(l.0, ps, ret),
            (Value::Fiber(_) | Value::Sender(_) | Value::Receiver(_), Ty::Struct(_, args)) => {
                args.first().is_none_or(|t| handle(v, t))
            }
            (_, Ty::Param(p)) => params
                .iter()
                .find(|(n, _)| *n == **p)
                .is_none_or(|(_, ts)| ts.iter().all(|t| self.implements_bound(v, t))),
            (Value::List(xs), Ty::List(t)) => xs
                .as_slice()
                .iter()
                .all(|x| self.dyn_fits(x, t, params, handle)),
            (Value::Map(m), Ty::Map(kt, vt)) => m.iter().all(|(k, x)| {
                self.dyn_fits(k, kt, params, handle) && self.dyn_fits(x, vt, params, handle)
            }),
            (Value::Option(OptionValue(Some(x))), Ty::Option(t)) => {
                self.dyn_fits(x, t, params, handle)
            }
            (Value::Result(r), Ty::Result(a, b)) => match r.get() {
                Ok(x) => self.dyn_fits(x, a, params, handle),
                Err(x) => self.dyn_fits(x, b, params, handle),
            },
            (Value::Tuple(tv), Ty::Tuple(ts)) => tv
                .values()
                .iter()
                .zip(ts.iter())
                .all(|(x, t)| self.dyn_fits(x, t, params, handle)),
            (Value::Struct(sv), Ty::Struct(n, args)) => {
                match find_type(&self.types, n)
                    .map(|d| d.kind_with(args))
                    .as_deref()
                {
                    Some(TypeKind::Struct { fields }) => fields
                        .iter()
                        .zip(sv.values())
                        .all(|((_, t), x)| self.dyn_fits(x, t, params, handle)),
                    _ => true,
                }
            }
            (Value::Enum(ev), Ty::Enum(n, args)) => {
                match find_type(&self.types, n)
                    .map(|d| d.kind_with(args))
                    .as_deref()
                {
                    Some(TypeKind::Enum { variants }) => variants
                        .iter()
                        .find(|var| *var.name == *ev.variant())
                        .is_none_or(|var| {
                            var.args
                                .iter()
                                .zip(ev.args())
                                .all(|(t, x)| self.dyn_fits(x, t, params, handle))
                        }),
                    _ => true,
                }
            }
            _ => true,
        }
    }

    /// Whether the `fn` numbered `f` takes these parameters and returns this type (a script changed since a save can have
    /// changed them).
    pub(crate) fn fn_has_type(
        &self,
        f: u32,
        params: &[crate::value::Ty],
        ret: &crate::value::Ty,
    ) -> bool {
        use crate::value::Ty;
        let Some(code) = self.fns.get(f as usize) else {
            return false;
        };
        code.params as usize == params.len()
            && params.iter().enumerate().all(|(i, want)| {
                let own = &code.locals[i].ty;
                match want {
                    Ty::MutRef(t) => code.refs.contains(&(i as u32)) && **t == *own,
                    t => !code.refs.contains(&(i as u32)) && t == own,
                }
            })
            && code.ret.as_ref().unwrap_or(&Ty::Unit) == ret
    }

    /// Whether the label numbered `label` can be a value of this label type.
    pub(crate) fn label_has_type(
        &self,
        label: u32,
        params: &[crate::value::Ty],
        ret: &crate::value::Ty,
    ) -> bool {
        let Some(code) = self.labels.get(label as usize) else {
            return false;
        };
        let yields = self
            .label_entries
            .get(label as usize)
            .is_some_and(|e| e.blocked == Some(Blocked::Yields));
        !yields
            && code.params as usize == params.len()
            && params
                .iter()
                .zip(&code.locals)
                .all(|(want, l)| *want == l.ty)
            && code.ret.as_ref().unwrap_or(&crate::value::Ty::Unit) == ret
    }

    /// `v`, read from a save as a value of the type `ty`, with the method tables that its `dyn` values have in this program:
    /// a save of a version that kept some of those values without a table has the values alone. One whose methods are not
    /// found is left as it is (it does not fit the type then).
    pub(crate) fn with_tables(&self, v: Value, ty: &crate::value::Ty) -> Value {
        let table = |((_, kind), _): (&(String, String), _)| kind == crate::value::DYN_TABLE_TYPE;
        if !self.dyn_impls.iter().any(table) {
            return v;
        }
        v.map_dyn(ty, &self.types, &mut |v, t| self.with_table(v, t))
    }

    /// The value `v` of `dyn t` with its table, if the values of `dyn t` have one and `v` is without it.
    fn with_table(&self, v: Value, t: &str) -> Value {
        let table = crate::value::DYN_TABLE_TYPE;
        let made = || {
            let entry = self.dyn_impls.get(&(t.to_string(), table.to_string()))?;
            let key = dispatch_key(&v).filter(|k| *k != table)?;
            let fns = entry.first()?.1.iter().map(|name| {
                let site = format!("{HIDDEN_ASSOC_NAME}#{key}:{name}");
                let f = self
                    .fns
                    .iter()
                    .position(|c| c.site.as_deref() == Some(&site))?;
                Some(Value::Fn(Shared::new(crate::value::FnValue {
                    f: f as u32,
                    captures: Box::new([]),
                })))
            });
            let fns = fns.collect::<Option<Vec<_>>>()?;
            let i = crate::value::type_index(&self.types, table)?;
            Some((self.value_names.get(i)?.shape.clone()?, fns))
        };
        match made() {
            Some((shape, fns)) => {
                let fields = vec![v, Value::List(fns.into())];
                Value::Struct(Shared::new(crate::value::StructValue::new_typed(
                    shape, fields,
                )))
            }
            None => v,
        }
    }

    /// The `fn` that `impl Eq` gives for `==` of `v`: that of its kind, when the constraints of the `impl` are met by what
    /// is inside `v`.
    pub(crate) fn eq_of(&self, v: &Value) -> Option<u32> {
        let key = dispatch_key(v)?;
        let f = *self.eq_impls.get(key)?;
        self.bounds_met(&self.impl_bounds.eq, key, v).then_some(f)
    }

    /// The `fmt` that `impl Display` gives for the text of `v` (see [`Self::eq_of`]).
    pub(crate) fn fmt_of(&self, v: &Value) -> Option<u32> {
        let key = dispatch_key(v)?;
        let f = *self.display_impls.get(key)?;
        self.bounds_met(&self.impl_bounds.display, key, v)
            .then_some(f)
    }

    /// Whether [`Self::fmt_of`] looks inside `v`.
    pub(crate) fn fmt_depends(&self, v: &Value) -> bool {
        let of = &self.impl_bounds.display;
        !of.is_empty() && dispatch_key(v).is_some_and(|key| of.contains_key(key))
    }

    fn bounds_met(&self, of: &KindBounds, key: &str, v: &Value) -> bool {
        of.is_empty()
            || of.get(key).is_none_or(|params| {
                crate::value::find_type(&self.types, key)
                    .is_none_or(|d| self.dyn_fits(v, &d.own_ty(), params, &|_, _| true))
            })
    }

    /// Finds [`ImplBounds`].
    pub(crate) fn make_impl_bounds(&self) -> ImplBounds {
        let of = |name: &str| {
            let impls = self.dyn_impls.iter().filter(|((t, _), _)| t == name);
            impls
                .filter(|(_, params)| params.iter().any(|(_, ts)| !ts.is_empty()))
                .map(|((_, kind), params)| (kind.clone(), params.clone()))
                .collect()
        };
        ImplBounds {
            eq: of("Eq"),
            display: of("Display"),
        }
    }

    /// Whether the value put in for a type parameter implements the trait (or meets the built-in constraint) `t`.
    fn implements_bound(&self, v: &Value, t: &str) -> bool {
        let v = match v {
            Value::Struct(st) if v.has_table() => &st.values()[0],
            _ => v,
        };
        match (t, v) {
            ("Lerp" | "Default" | "Ord", Value::Int(_) | Value::Float(_) | Value::Fixed(_))
            | ("Lerp<fixed>", Value::Int(_) | Value::Fixed(_))
            | ("Default" | "Ord", Value::Bool(_) | Value::Char(_) | Value::Str(_))
            | ("Default", Value::Unit | Value::List(_) | Value::Map(_) | Value::Option(_)) => true,
            ("Ord", Value::Unit) => true,
            ("Default" | "Ord", Value::Tuple(st)) => {
                st.values().iter().all(|x| self.implements_bound(x, t))
            }
            // A `struct` whose fields all have default values
            ("Default", Value::Struct(st))
                if crate::value::find_type(&self.types, st.ty()).is_some_and(|d| {
                    st.shape()
                        .fields()
                        .iter()
                        .all(|f| d.field_default(f).is_some())
                }) =>
            {
                true
            }
            // Its own `eq`, or by what is inside
            ("Eq", _) => self.implements_kind(v, t) || self.meets_inside(v, "=="),
            ("==" | "Key" | "Serializable", _) => self.meets_inside(v, t),
            _ => self.implements_kind(v, t),
        }
    }

    /// Whether the value and all that is inside it meet a constraint that the contents of a type decide: `Key`,
    /// `Serializable`, or `==` (`Eq` without an `impl`). The compiler says which `struct`s and `enum`s do (`dyn_impls`).
    fn meets_inside(&self, v: &Value, t: &str) -> bool {
        let inside = |x: &Value| self.meets_inside(x, t);
        match v {
            Value::Unit
            | Value::Int(_)
            | Value::Fixed(_)
            | Value::Bool(_)
            | Value::Char(_)
            | Value::Str(_) => true,
            Value::Float(_) => t != "Key",
            Value::Identity(_) => t != "Serializable",
            Value::Tuple(st) => st.values().iter().all(inside),
            Value::List(_) | Value::Map(_) | Value::Option(_) | Value::Result(_) if t == "Key" => {
                false
            }
            Value::List(xs) => xs.as_slice().iter().all(inside),
            Value::Map(m) => m.iter().all(|(k, x)| {
                (t != "Serializable" || matches!(k, Value::Int(_) | Value::Str(_)))
                    && inside(k)
                    && inside(x)
            }),
            Value::Option(OptionValue(x)) => x.as_ref().is_none_or(|x| inside(x)),
            Value::Result(r) => match r.get() {
                Ok(x) | Err(x) => inside(x),
            },
            Value::Struct(_) | Value::Enum(_) => self.implements_kind(v, t),
            Value::Fn(_)
            | Value::Label(_)
            | Value::Iter(_)
            | Value::Fiber(_)
            | Value::Sender(_)
            | Value::Receiver(_) => false,
        }
    }

    /// Whether the value's kind implements the trait `t` (with the constraints of the `impl` met by the values inside).
    fn implements_value(&self, v: &Value, t: &str) -> bool {
        // A trait whose methods take tables has its `dyn` values with the table (the entry holds the number of methods)
        let dyn_table = crate::value::DYN_TABLE_TYPE;
        match self.dyn_impls.get(&(t.to_string(), dyn_table.to_string())) {
            None => self.implements_kind(v, t),
            Some(n) => match v {
                Value::Struct(st) if st.ty() == dyn_table => match st.values() {
                    [inner, Value::List(fs)] => {
                        n.first().is_some_and(|(n, _)| *n == fs.len().to_string())
                            && fs.as_slice().iter().all(|f| matches!(f, Value::Fn(_)))
                            && self.implements_kind(inner, t)
                    }
                    _ => false,
                },
                _ => false,
            },
        }
    }

    fn implements_kind(&self, v: &Value, t: &str) -> bool {
        // The built-in types are `Display` without an `impl` (`always_displayed` of the compiler says the same of types)
        let built_in = match v {
            Value::Enum(e) => e.ty() == "Ordering",
            Value::Struct(st) => st.ty() == "Range",
            Value::Unit
            | Value::Int(_)
            | Value::Float(_)
            | Value::Fixed(_)
            | Value::Bool(_)
            | Value::Char(_)
            | Value::Str(_)
            | Value::Identity(_)
            | Value::List(_)
            | Value::Map(_)
            | Value::Option(_)
            | Value::Result(_)
            | Value::Tuple(_) => true,
            _ => false,
        };
        if built_in && t == "Display" {
            return true;
        }
        let Some(key) = dispatch_key(v) else {
            return false;
        };
        let Some(params) = self.dyn_impls.get(&(t.to_string(), key.to_string())) else {
            return false;
        };
        if params.iter().all(|(_, ts)| ts.is_empty()) {
            return true;
        }
        let param = |i: usize| {
            let name = params.get(i).map_or("", |(n, _)| n);
            Shared::new(crate::value::Ty::Param(name.into()))
        };
        let ty = match (v, crate::value::find_type(&self.types, key)) {
            (_, Some(d)) => d.own_ty(),
            (Value::List(_), None) => crate::value::Ty::List(param(0)),
            (Value::Map(_), None) => crate::value::Ty::Map(param(0), param(1)),
            (Value::Option(_), None) => crate::value::Ty::Option(param(0)),
            (Value::Result(_), None) => crate::value::Ty::Result(param(0), param(1)),
            _ => return true,
        };
        self.dyn_fits(v, &ty, params, &|_, _| true)
    }
}

/// The parts of a body with their positions (`Program::bodies`).
pub(crate) fn body_parts(
    parts: &[TextPart],
    maps: &[PartMap],
) -> Vec<crate::tooling::source_map::BodyPart> {
    use crate::tooling::source_map::BodyPart;
    let mut n = 0;
    parts
        .iter()
        .zip(maps)
        .map(|(p, m)| match (p, m) {
            (TextPart::Lit(text), PartMap::Text(spans)) => BodyPart::Text {
                text: text.clone(),
                spans: spans.clone(),
            },
            (_, PartMap::Interp(range)) => {
                n += 1;
                BodyPart::Interp { n, range: *range }
            }
            (TextPart::Interp, PartMap::Text(_)) => {
                unreachable!("parts and maps are made together")
            }
        })
        .collect()
}
