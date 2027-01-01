//! Internal types of the compiler (built-in functions, signatures, tables of module declarations, compiler state).

use super::*;
use crate::value::saved::Code;

/// The type of an expression (`None` if it cannot be decided; a diagnostic was emitted) and the IR expression.
pub(super) type Typed = (Option<Ty>, ExprId);

/// One row of a type's method table (name, parameter types, instruction, return type).
pub(super) type MethodSig<'a> = (&'a str, Vec<Ty>, Method, Ty);

/// Whether `name` is the name of a built-in function.
pub(crate) fn is_builtin_fn(name: &str) -> bool {
    BUILTIN_NAMES.contains(&name)
}

/// The names of built-in functions in the spec (section 12.8 of `spec/language/12-builtins/08-functions.md`). Declaring a variable
/// with the same name gives a warning.
pub(super) const BUILTIN_NAMES: &[&str] = &[
    "random",
    "random_float",
    "seen",
    "visited",
    "to_int",
    "to_float",
    "to_fixed",
    "range",
    "collect",
    "channel",
    "broadcast",
    "todo",
    "assert",
    "assert_eq",
    "assert_ne",
    "variant_name",
    "Ok",
    "Err",
];

impl Builtin {
    /// Looks up the kind from the name of a built-in function. `None` if it is not a built-in function.
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "to_int" => Some(Builtin::ToInt),
            "to_float" => Some(Builtin::ToFloat),
            "to_fixed" => Some(Builtin::ToFixed),
            "seen" => Some(Builtin::Seen),
            "visited" => Some(Builtin::Visited),
            "random" => Some(Builtin::Random),
            "random_float" => Some(Builtin::RandomFloat),
            "range" => Some(Builtin::Range),
            _ => None,
        }
    }

    /// Parameter types.
    pub(super) fn params(self) -> &'static [Ty] {
        match self {
            Builtin::ToInt => &[Ty::Float],
            Builtin::ToFloat | Builtin::ToFixed => &[Ty::Int],
            Builtin::Seen | Builtin::Visited => &[Ty::Str],
            Builtin::Random | Builtin::Range => &[Ty::Int, Ty::Int],
            Builtin::RandomFloat => &[],
        }
    }

    /// The other parameter types a conversion accepts (`to_int(fixed)`, `to_float(fixed)`, `to_fixed(float)`).
    pub(super) fn also_accepts(self) -> Option<Ty> {
        match self {
            Builtin::ToInt | Builtin::ToFloat => Some(Ty::Fixed),
            Builtin::ToFixed => Some(Ty::Float),
            _ => None,
        }
    }

    /// The return type of a built-in function.
    pub(super) fn ret(self) -> Ty {
        match self {
            Builtin::Range => Ty::list(Ty::Int),
            Builtin::ToInt | Builtin::Random => Ty::Int,
            Builtin::ToFloat | Builtin::RandomFloat => Ty::Float,
            Builtin::ToFixed => Ty::Fixed,
            Builtin::Seen | Builtin::Visited => Ty::Bool,
        }
    }
}

/// What the first half of `name.` refers to.
pub(super) enum Target {
    /// A module (index).
    Module(usize),
    /// An `use`d package.
    Package,
}

/// References within a label recorded by the front end (used for diagnostics; independent of the shape of the code).
#[derive(Debug, Default)]
pub(super) struct LabelRefs {
    /// The stable ID of a stop point (including stable IDs of options).
    pub(super) stop_ids: Vec<String>,
    /// The target label of `call` / `jump` (a sequential number across the whole program).
    pub(super) targets: Vec<u32>,
}

/// A constraint left to check after the type declarations (see `Compiler::pending_bounds`).
pub(super) type PendingBound = (usize, Pos, String, Ty, Constraint, Vec<TypeParam>);
pub(super) type SpawnLabel = (LabelCode, bool, LabelRefs, usize, Pos);

/// The return type of a label.
#[derive(Debug, Clone, Default)]
pub(super) enum RetTy {
    /// There is no return type.
    #[default]
    None,
    Ty(Ty),
    /// `!`: the label or `fn` does not return (`spec/language/03-items/01-functions.md` 3.1). A call has the type its
    /// place expects (`()` where none is expected), like `todo()`.
    Never,
    /// The type name is invalid (a diagnostic was emitted).
    Bad,
}

/// The parameters and return value of a label (as seen from the caller).
#[derive(Debug, Clone, Default)]
pub(super) struct Sig {
    /// Parameter types. Those whose type names were invalid (a diagnostic was emitted) are `None`.
    pub(super) params: Vec<Option<Ty>>,
    /// Parameter names.
    pub(super) names: Vec<String>,
    /// Default values of parameters (constants; `None` for those without defaults or with invalid ones).
    pub(super) defaults: Vec<Option<Value>>,
    pub(super) ret: RetTy,
    /// The type parameters of a `fn`, with their constraints.
    pub(super) type_params: Vec<TypeParam>,
    /// The default types of the type parameters (`<T = float>`), by index. Empty when none has one.
    pub(super) type_defaults: Vec<Option<Ty>>,
    /// For a parameter whose type is a type parameter: the number literal of its default, read where the call is (its
    /// value is in `defaults` too). Empty when none has one.
    pub(super) literal_defaults: Vec<Option<Expr>>,
    /// For a label that takes a block (`yields`): the types of the values `yield` passes.
    pub(super) yields: Option<Vec<Option<Ty>>>,
    /// Which parameters rewrite the caller's place (`&mut`). Empty when none does.
    pub(super) muts: Vec<bool>,
}

impl Sig {
    /// Whether parameter `i` rewrites the caller's place.
    pub(super) fn is_mut(&self, i: usize) -> bool {
        self.muts.get(i).copied().unwrap_or(false)
    }

    /// Whether some parameter rewrites the caller's place.
    pub(super) fn has_mut(&self) -> bool {
        self.muts.iter().any(|m| *m)
    }
}

/// The parameter names and default values of the callee (for arranging the arguments of a call;
/// [`Compiler::arrange_args`]).
#[derive(Debug, Clone, Default)]
pub(super) struct ParamSpec {
    pub(super) name: Option<String>,
    pub(super) default: Option<Value>,
    /// The number literal of a default whose type is a type parameter.
    pub(super) literal: Option<Expr>,
}

impl Sig {
    /// The form kept in the program for the host (`Vm::start_label`, `Vm::call_fn`).
    pub(super) fn entry(&self) -> crate::program::EntrySig {
        let blocked = if self.yields.is_some() {
            Some(crate::program::Blocked::Yields)
        } else if !self.type_params.is_empty() {
            Some(crate::program::Blocked::Generic)
        } else if self.has_mut() {
            Some(crate::program::Blocked::MutRef)
        } else {
            None
        };
        crate::program::EntrySig {
            params: self
                .params
                .iter()
                .map(|t| t.clone().unwrap_or(Ty::Unit))
                .collect(),
            defaults: self.defaults.clone(),
            blocked,
        }
    }

    /// Turns parameter names and default values into the form for arranging the arguments of a call.
    pub(super) fn specs(&self) -> Vec<ParamSpec> {
        self.names
            .iter()
            .zip(&self.defaults)
            .enumerate()
            .map(|(i, (n, d))| ParamSpec {
                name: Some(n.clone()),
                default: d.clone(),
                literal: self.literal_defaults.get(i).cloned().flatten(),
            })
            .collect()
    }
}

impl Sig {
    /// Whether it can only be called with `call` (it has parameters or a return type).
    pub(super) fn callable(&self) -> bool {
        !self.params.is_empty() || !matches!(self.ret, RetTy::None) || self.yields.is_some()
    }
}

/// The state while compiling a `choice` (what is decided before reading the bodies).
pub(super) struct ChoiceState {
    /// The sugar is ignored (no code is made).
    pub(super) ignored: bool,
    pub(super) cmd: u32,
    /// Options (bodies are added later).
    pub(super) options: Vec<IrChoiceOpt>,
    pub(super) info: StopInfo,
    /// The length of the reference record before the `choice` (for an ignored sugar, go back to this).
    pub(super) refs_before: (usize, usize),
}

/// The table of declarations of one module.
#[derive(Clone)]
pub(super) struct ModDecl {
    pub(super) name: String,
    /// Variable name → (sequential number across the whole program, type).
    pub(super) global_map: HashMap<String, (u32, Ty)>,
    /// Label name → sequential number across the whole program.
    pub(super) label_map: HashMap<String, u32>,
    /// `fn` name → the sequential number of the `fn` across the whole program (an index into `Program::fns`).
    pub(super) fn_map: HashMap<String, u32>,
    /// The identities declared in this module (name → display name).
    pub(super) identities: HashMap<String, String>,
    /// All identity declarations of this module, picked up first (for the same name, the first one). A table for resolving
    /// `Identity` constants in the initial values of `save var`s regardless of declaration order.
    pub(super) early_identities: HashMap<String, String>,
    /// The `fn`s of this module (as `fn_map`), known before the constant expressions are computed.
    pub(super) early_fns: HashMap<String, u32>,
    /// The labels of this module, like `early_fns`.
    pub(super) early_labels: HashMap<String, u32>,
    /// Names whose declaration failed. Even if used, "undeclared" is not reported (no cascading).
    pub(super) poisoned: HashSet<String>,
    /// The private declarations (written without `pub`; other modules cannot use them), with where `pub` would go.
    pub(super) private: HashMap<String, Pos>,
    /// Where the private declarations written with `pub(…)` can be used (by name; the `fn`s and associated constants of
    /// inherent `impl`s by `Type::name`). The others can be used in this module and the modules under it.
    pub(super) scopes: HashMap<String, VisArea>,
    /// `use`d modules (name → module index).
    pub(super) imports: HashMap<String, usize>,
    /// `use`d packages (and namespaces in which the host declared variables).
    pub(super) pkg_imports: HashSet<String>,
    /// Names of `use`s that did not exist (even if used, diagnostics are not repeated).
    pub(super) bad_imports: HashSet<String>,
    /// `use`s of `std::f64::consts` (`None`) and of its constants (the constant's name).
    pub(super) std_consts: HashMap<String, Option<String>>,
    /// The constants of `std::f64::consts` the module passes on with `pub use` (`pub use std::f64::consts::PI`,
    /// `pub use std::f64::consts::*`): the name in the module, the visibility and where the `use` starts. Declared as
    /// constants of the module, so that `facade::PI` and `use facade::PI` reach them.
    pub(super) std_reexports: Vec<(String, Option<Option<VisArea>>, Pos)>,
    /// The constants of `std::f64::consts` brought in without `pub` at the top of the module, with where the `use`
    /// starts (`facade::E` from another module is `private_item`, with where `pub` would go).
    pub(super) std_const_uses: HashMap<String, Pos>,
    /// Commands of packages brought in one by one (`use std::text::len`, `use facade::len as size`): the name in the
    /// module → the package and the command.
    pub(super) command_uses: HashMap<String, (String, String)>,
    /// `struct`s and `enum`s declared in this module (name → index into `Compiler::types`).
    pub(super) type_map: HashMap<String, u32>,
    /// Traits declared in this module (name → index into `Compiler::traits`).
    pub(super) trait_map: HashMap<String, usize>,
    /// Type aliases declared in this module.
    pub(super) aliases: HashMap<String, crate::compile::decl::aliases::Alias>,
    /// `const`s declared in this module.
    pub(super) consts: HashMap<String, crate::compile::decl::consts::ConstEntry>,
    /// What the `use path::*` of this module bring in.
    pub(super) globs: crate::compile::decl::globs::Globs,
}

impl ModDecl {
    /// The `fn` or label of this name, before the declarations are read (`early_fns`, `early_labels`).
    pub(super) fn early_code(&self, name: &str) -> Option<Code<u32>> {
        let f = self.early_fns.get(name).map(|&f| Code::Fn(f));
        f.or_else(|| self.early_labels.get(name).map(|&l| Code::Label(l)))
    }
}

/// The state of one label (or `fn`) being compiled: instructions, line numbers, local variables, scopes, loops, return
/// type, and so on.
/// The variables of one scope: name → (slot, type). The type is `None` when it could not be decided (a diagnostic was
/// emitted).
pub(super) type Scope = HashMap<String, (u32, Option<Ty>)>;

pub(super) struct LabelCtx {
    pub(super) ir: Ir,
    pub(super) locals: Vec<LocalInfo>,
    /// Name → (slot, type) for each scope. `None` when the type could not be decided (a diagnostic was emitted).
    pub(super) scopes: Vec<Scope>,
    pub(super) ids: HashSet<String>,
    /// The number of `select` arms that wait at a stop command without an ID.
    pub(super) arms: u32,
    pub(super) refs: LabelRefs,
    /// The number of loops currently entered (whether `break` and `continue` can be written).
    pub(super) loop_depth: u32,
    /// The label of each loop entered (`'outer:`), outermost first; `None` for loops without one.
    pub(super) loop_labels: Vec<Option<String>>,
    /// The kind of each loop entered, outermost first (whether `break value` can leave it).
    pub(super) loop_kinds: Vec<LoopKind>,
    /// The kind of the loop whose body is compiled next (taken when the body is entered; `While` when not set).
    pub(super) next_loop: Option<LoopKind>,
    /// The `loop` expressions being compiled, innermost last.
    pub(super) value_loops: Vec<ValueLoop>,
    /// The name of this label and its return type.
    pub(super) name: String,
    pub(super) ret: RetTy,
    /// The types of the `return`s of a lambda whose return type is decided by its body (checked against it afterwards).
    pub(super) lambda_returns: Option<Vec<(Pos, Option<Ty>)>>,
    /// The `?`s of a lambda whose return type is decided by its body, with the types they were applied to (checked
    /// against it afterwards).
    pub(super) lambda_tries: Vec<(Pos, Ty)>,
    /// Whether this is the body of a `fn` (quote lines, `jump` and commands with side effects cannot be written, and module
    /// variables cannot be written to).
    pub(super) in_fn: bool,
    /// The record for the liveness check of local variables of function types.
    pub(super) live: crate::compile::expr::lambda::FnLive,
    /// The record for the warning `unused_variable`.
    pub(super) lets: LetUse,
    /// The collecting block arguments being compiled, innermost last (`None` for a value block, whose lines are not
    /// collected).
    pub(super) collect: Vec<Option<Collecting>>,
    /// The `{` of the collecting block whose call is being hoisted into statements (it contains stop points).
    pub(super) hoist: Option<Pos>,
    /// The statements made while hoisting, to run before the statement being compiled.
    pub(super) pre: Vec<StmtId>,
    /// For a label that takes a block: the types of the values `yield` passes.
    pub(super) yields: Option<Vec<Option<Ty>>>,
    /// The loop depth where each block of a label call being compiled starts, innermost last (`break` and `continue`
    /// cannot leave the block).
    pub(super) label_blocks: Vec<u32>,
    /// The number of `.N` written directly on each variable (local or not, slot), for the warning `repeated_tuple_index`.
    pub(super) tuple_uses: HashMap<(bool, u32), u32>,
    /// The `defer`s of each statement list being compiled, innermost last.
    pub(super) defers: Vec<DeferBlock>,
    /// While a `defer` body is compiled: the loop depth and the value-block depth inside it (what may leave it).
    pub(super) defer_at: Option<(u32, u32)>,
    /// Local variables read in `defer` bodies: their reads never move the value out (the bodies run again at each way out).
    pub(super) pinned: HashSet<u32>,
    /// Local variables that can be rewritten: slot → where `mut` is (`None` for `&mut` parameters, which have no `mut` to
    /// remove).
    pub(super) muts: HashMap<u32, Option<Pos>>,
    /// The `mut` of the pattern binding being declared next (taken by [`Compiler::declare_local`]).
    pub(super) bind_mut: Option<Pos>,
    /// The `mut`s of the names of the `for` being compiled (key or index, element).
    pub(super) loop_muts: [Option<Pos>; 2],
    /// The names that stand for places (`for x in &mut xs`), and the copies whose changes are followed.
    pub(super) places: crate::compile::heads::Places,
    /// Local variables rewritten somewhere (for the warning `unused_mut`).
    pub(super) written: HashSet<u32>,
    /// Where each named local variable is declared (for the fix of `assign_to_immutable`).
    pub(super) decl_at: HashMap<u32, Pos>,
    /// The `#[ensures]` checked where the body returns.
    pub(super) contract: Option<Box<crate::compile::contracts::ExitContract>>,
}

/// The `defer`s written so far in one statement list.
pub(super) struct DeferBlock {
    /// The loop depth where the list starts (`break` and `continue` to a loop outside leave it).
    pub(super) loop_depth: u32,
    /// The compiled bodies, in the order written.
    pub(super) bodies: Vec<Vec<StmtId>>,
}

/// What a loop is, for `break value`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoopKind {
    While,
    For,
    /// A `loop` statement.
    Stmt,
    /// A `loop` expression (index into `LabelCtx::value_loops`).
    Value(usize),
}

/// A `loop` expression being compiled: the hidden local variable that `break value` stores into, and the type of the values
/// (from the `break value`s so far, or the type the position requires).
pub(super) struct ValueLoop {
    pub(super) slot: u32,
    pub(super) ty: Option<Ty>,
    pub(super) hint: Option<Ty>,
    /// Whether a `break value` leaves it.
    pub(super) any: bool,
    /// The values so far, with the statements that store them, while all are literals whose type the value of a later
    /// `break` can decide (`None`, `1`).
    pub(super) literals: Vec<(Expr, StmtId)>,
    /// Whether a value that is not such a literal decided `ty`.
    pub(super) decided: bool,
}

/// A collecting block argument being compiled: its hidden `list` and the element type (decided by the first item when the
/// parameter's type parameter is still open).
#[derive(Clone)]
pub(super) struct Collecting {
    pub(super) slot: u32,
    pub(super) elem: Option<Ty>,
}

impl LabelCtx {
    /// A name for a hidden local variable: `prefix` and how many have it. Loading matches the variables by name, so the
    /// number does not count the others (such as those of the conditions of `#[ensures]`, which edits add and take out).
    pub(super) fn hidden_name(&self, prefix: &str) -> String {
        let same = self.locals.iter().filter(|l| l.name.starts_with(prefix));
        format!("{prefix}{}", same.count())
    }

    /// The state for compiling the body of a label or `fn` called `name`.
    pub(super) fn new(name: String, ret: RetTy, in_fn: bool) -> Self {
        Self {
            ir: Ir::default(),
            locals: Vec::new(),
            scopes: vec![HashMap::default()],
            ids: HashSet::default(),
            arms: 0,
            refs: LabelRefs::default(),
            loop_depth: 0,
            loop_labels: Vec::new(),
            loop_kinds: Vec::new(),
            next_loop: None,
            value_loops: Vec::new(),
            name,
            ret,
            lambda_returns: None,
            lambda_tries: Vec::new(),
            in_fn,
            live: Default::default(),
            lets: Default::default(),
            collect: Vec::new(),
            hoist: None,
            pre: Vec::new(),
            yields: None,
            label_blocks: Vec::new(),
            tuple_uses: HashMap::default(),
            defers: Vec::new(),
            defer_at: None,
            pinned: HashSet::default(),
            muts: HashMap::default(),
            bind_mut: None,
            loop_muts: [None, None],
            places: Default::default(),
            written: HashSet::default(),
            decl_at: HashMap::default(),
            contract: None,
        }
    }

    /// The state for compiling a lambda or a fused chain (a function the compiler makes) with these locals and first scope.
    pub(super) fn lambda(locals: Vec<LocalInfo>, scope: Scope) -> Self {
        let mut ctx = Self::new(
            crate::compile::expr::lambda::LAMBDA_NAME.to_string(),
            RetTy::None,
            true,
        );
        ctx.locals = locals;
        ctx.scopes = vec![scope];
        ctx
    }
}

/// The constant value of a `let`, with the `let` slots it was computed from (to drop values that depend on an assigned
/// `let`) and where it came from.
#[derive(Clone)]
pub(super) struct LetValue {
    pub(super) value: Value,
    /// The position of the name in the `let`.
    pub(super) at: Pos,
    pub(super) slots: Vec<u32>,
    pub(super) origins: Vec<crate::tooling::source_map::ValueOrigin>,
}

/// What a traced constant computation used (`Program::command_calls`).
#[derive(Default)]
pub(super) struct ConstTrace {
    /// Whether `let`s of the body may be used (not inside lambdas and fused chains, which have their own locals).
    pub(super) follow_lets: bool,
    pub(super) slots: Vec<u32>,
    pub(super) origins: Vec<crate::tooling::source_map::ValueOrigin>,
}

impl ConstTrace {
    pub(super) fn add_origin(&mut self, o: crate::tooling::source_map::ValueOrigin) {
        if !self
            .origins
            .iter()
            .any(|x| x.kind == o.kind && x.module == o.module && x.name == o.name)
        {
            self.origins.push(o);
        }
    }
}

/// `let` variables declared in a label or `fn` and the slots read so far.
#[derive(Default)]
pub(super) struct LetUse {
    pub(super) decls: Vec<(u32, String, Pos)>,
    pub(super) read: HashSet<u32>,
    /// `let`s of a scalar type whose initial value is a constant (for `Program::command_calls`).
    pub(super) values: HashMap<u32, LetValue>,
    /// Slots assigned after their `let`.
    pub(super) assigned: HashSet<u32>,
    /// Parts of recorded call arguments that depend on locals not being assigned. Dropped at the end of the body if any
    /// of the slots was assigned.
    pub(super) pending: Vec<PendingArg>,
    /// The number of parameters of the label or `fn` (its first slots).
    pub(super) params: u32,
    /// `let`s whose initial value is only a parameter: slot → (parameter, slots that must not be assigned).
    pub(super) aliases: HashMap<u32, (u32, Vec<u32>)>,
}

/// A part of a recorded call argument ([`LetUse::pending`]).
pub(super) struct PendingArg {
    pub(super) unit_call: bool,
    pub(super) call: usize,
    pub(super) arg: usize,
    pub(super) slots: Vec<u32>,
    /// Whether it is `CallArg::unit_param` (otherwise `CallArg::value` and `origins`).
    pub(super) unit_param: bool,
}

/// The state of the whole compiler: the registry, diagnostics, declarations per module, the module and label being looked
/// at.
/// One `use` that could be registered.
pub(super) struct ImportSite {
    pub(super) module: usize,
    pub(super) local: String,
    pub(super) path: String,
    pub(super) pos: Pos,
    /// An `use module::name` without `pub`: used when the module's source writes the name (see
    /// [`Compiler::mark_item_uses_written`]).
    pub(super) item: bool,
}

/// The module whose names can be written without `module.` in a collecting block.
#[derive(Debug, Clone)]
pub(super) struct Omitted {
    /// Its name in the script.
    pub script: String,
    /// The script name of the `use`d module that has the name of the package (`mine` for `use gfx as mine` beside
    /// `use sketch::gfx`): a name both have is ambiguous.
    pub rival: Option<String>,
}

pub(super) struct Compiler<'a> {
    pub(super) registry: &'a Registry,
    /// The places passed with `&mut` (and updated by methods that rewrite their receiver) in the order compiled, for checking
    /// that one call does not pass overlapping places twice.
    pub(super) ref_log: Vec<crate::compile::expr::mutref::RefDesc>,
    /// Shared with the program, so that constants share names and shapes with the values the VM builds.
    pub(super) names: crate::value::NameCache,
    pub(super) diags: Vec<Diagnostic>,
    pub(super) modules: Vec<ModDecl>,
    /// Module name (path, `story::ch1`) → index (only the first one with a valid name).
    pub(super) module_index: HashMap<String, usize>,
    /// The modules and packages that modules bring in with `use`, by the full path they are reached at (`facade::inner`).
    pub(super) module_reexports: HashMap<String, crate::compile::decl::reexports::ModuleReexport>,
    /// The packages a module passes on with `pub use package::*` (`pub use std::text::*`), or with `pub use module::*` of
    /// a module that passes them on: their commands are written `facade::len(…)` and come with `use facade::*`.
    pub(super) package_glob_reexports: Vec<crate::compile::decl::reexports::ModuleReexport>,
    /// The commands of packages modules bring in one by one at the top (`use std::text::len`, `pub use std::text::len`),
    /// found with the re-exports so that `facade::len(…)` and `use facade::len` reach a passed-on one.
    pub(super) command_reexports: Vec<crate::compile::decl::reexports::CommandReexport>,
    /// While a command is called through the module that passes its package on (`facade::len(…)`), the package: it need
    /// not be `use`d by the current module.
    pub(super) package_through: Option<String>,
    /// The path as written of the command being compiled through modules that pass its package on
    /// (`facade::probe::run`), for messages.
    pub(super) written_through: Option<String>,
    /// `use`s used (module index, name used in the script). Used for the warning `unused_import`.
    pub(super) used_imports: core::cell::RefCell<HashSet<(usize, String)>>,
    /// The places where a module's own name was written as the head of a path (module index, position), reported once
    /// each (`own_module_path`).
    pub(super) own_paths: HashSet<(usize, Pos)>,
    /// The places (module, position) where a path through modules was reported (`private_item` and the like are reported
    /// once, though the path is resolved more than once).
    pub(super) module_path_reports: HashSet<(usize, Pos)>,
    /// Where `by` is in the delegating `impl`s (module, position): the methods passed on share it, so a diagnostic of
    /// theirs is reported there once.
    pub(super) by_sites: HashSet<(usize, Pos)>,
    /// While true, `resolve_target` does not report the module's own name (the caller reported it at the module name).
    pub(super) own_head_quiet: bool,
    /// `use`s that could be registered (subject to the warning `unused_import`).
    pub(super) import_sites: Vec<ImportSite>,
    /// The `use`s and `fn`s of the blocks being compiled, outermost first (`local_names_enter`).
    pub(super) local_chain: Vec<Vec<crate::syntax::ast::Stmt>>,
    /// A `fn` written in a body (module index, its flat name) → the `use`s and `fn`s of the blocks around it, outermost
    /// first. Its body sees them, as in Rust.
    pub(super) local_scopes: HashMap<(usize, String), Vec<Vec<crate::syntax::ast::Stmt>>>,
    /// While true, `local_names_enter` puts the names in the tables again without reporting them (a `fn` written in a
    /// body sees the names of the blocks around it).
    pub(super) local_replay: bool,
    /// The last word of the path → index (if the same word appears more than once, the earlier one). Used for the diagnostic
    /// of using a module that is not `use`d, and for searching candidates.
    pub(super) module_last: HashMap<String, usize>,
    /// Package name → the index of the module of its source (`spec/host/03-packages.md` 3.1a). These modules are not in
    /// `module_index`: scripts reach them through the package.
    pub(super) pkg_modules: HashMap<String, usize>,
    /// The full names of the types and traits of the packages that a module of the scripts can have the name of (the
    /// module `gfx` and the package `sketch::gfx`), whether or not the packages are used.
    pub(super) package_names: HashSet<String>,
    /// The full name of a type declared in a module → the index of the module (types of the registry are not here).
    pub(super) type_modules: HashMap<String, usize>,
    /// The module being read.
    pub(super) cur_mod: usize,
    pub(super) globals: Vec<GlobalInfo>,
    /// The parameters and return values of labels (in order of the sequential number across the whole program).
    pub(super) sigs: Vec<Sig>,
    /// The parameters and return values of `fn`s (in the order of `Program::fns`).
    pub(super) fn_sigs: Vec<Sig>,
    pub(super) commands: Vec<String>,
    /// The names of the effect and query commands used (indices of the `CallEffect` and `CallQuery` instructions).
    pub(super) natives: Vec<String>,
    /// The names of the host-declared variables used (indices of the instructions that read and write host variables).
    pub(super) host_vars: Vec<String>,
    pub(super) cur: Option<LabelCtx>,
    /// String literals passed to `seen` and `visited` (their existence is checked after all labels are compiled).
    pub(super) literals: Vec<LiteralArg>,
    /// The registry's `struct`s and `enum`s (the first `registry_types`), and the `struct`s and `enum`s of all modules (in
    /// module order, then declaration order).
    pub(super) types: Vec<TypeDecl>,
    /// The number of registry types at the start of `types`.
    pub(super) registry_types: usize,
    /// The private fields of `struct`s, by type name (`spec/language/03-items/04-structs-enums.md` 3.4).
    pub(super) private_fields: HashMap<String, Vec<String>>,
    /// For the private fields of the `struct`s of scripts: (type name, field) → the module and where `pub` would go.
    pub(super) field_pub_at: HashMap<(String, String), (usize, Pos)>,
    /// Where the fields written with `pub(…)` can be used (type, field).
    pub(super) field_scopes: HashMap<(String, String), VisArea>,
    /// The packages whose modules are named under them (`CompileOptions::package`).
    pub(super) packages: Vec<String>,
    /// Whether type declarations have been read (until then, the nesting depth of types is not checked).
    pub(super) types_ready: bool,
    /// The answers of [`Ty::holds_iter`] by type, kept once the type declarations have been read (they no longer change).
    pub(super) holds_iter_seen: core::cell::RefCell<HashMap<Ty, bool>>,
    /// The depths of types found by [`Ty::depth_in`] once the type declarations have been read (they no longer change,
    /// so a type used in many places is followed once). Checked against the number of types, to be safe.
    pub(super) depth_seen: (usize, HashMap<Ty, u32>),
    /// `map` key types met while reading type declarations (whether they can be keys is checked after the type declarations
    /// have been read). Module index, position, key type.
    pub(super) pending_keys: Vec<(usize, Pos, Ty)>,
    /// Constraints met while reading type declarations, checked after them (module index, position, type parameter name,
    /// type, constraint, the type parameters in scope).
    pub(super) pending_bounds: Vec<PendingBound>,
    /// The types expected where calls are (by the call's position), for deciding type parameters that only the return
    /// type has (`spec/language/04-types/04-generics.md`).
    pub(super) call_hints: Vec<(Pos, Ty)>,
    /// The types of `let`s that their values do not decide, and what later uses decided ([`crate::compile::expr::open`]).
    pub(super) open: Vec<crate::compile::expr::open::OpenTy>,
    /// The `==` and `!=` on types that were not decided yet, checked at the end of the body.
    pub(super) open_eqs: Vec<(BinOp, Pos, Ty)>,
    /// The call that is the value of the `let` without a type being compiled.
    pub(super) open_call: Option<Pos>,
    /// The type arguments written with `::<…>` for the calls and paths being compiled (innermost last).
    pub(super) explicit: Vec<crate::compile::expr::turbofish::Explicit>,
    pub(super) traits: Vec<crate::compile::decl::traits::TraitInfo>,
    pub(super) impls: Vec<crate::compile::decl::traits::ImplInfo>,
    /// (trait, kind of values) → index into `impls`.
    pub(super) impl_index: HashMap<(usize, String), usize>,
    /// The `fn`s of inherent `impl`s, by the full name of the type.
    pub(super) inherent: HashMap<String, Vec<crate::compile::decl::inherent::InherentFn>>,
    /// The type (full name) of each `fn` of an inherent `impl` (`Self` in its body).
    pub(super) inherent_self: HashMap<u32, String>,
    /// The same for each `fn` of an `impl` of a trait, when the type is a `struct` or an `enum`.
    pub(super) trait_impl_self: HashMap<u32, String>,
    /// The type an `impl` is for, for each of its `fn`s (`Self` in their bodies).
    pub(super) impl_targets: HashMap<u32, Ty>,
    /// The type that `Self` names in the body being compiled, in an `impl`.
    pub(super) body_self: Option<Ty>,
    /// The hidden parameters of `fn`s whose type parameters have traits with associated `fn`s: one function value for
    /// each associated `fn`, after the written parameters (`T::name(…)` calls it).
    pub(super) dicts: HashMap<u32, Vec<crate::compile::expr::assoc::DictSlot>>,
    /// The hidden parameters of the `fn` whose body is being compiled (local name, type).
    pub(super) body_dicts: Vec<(String, Ty)>,
    /// The associated `fn`s that hidden function values call (`$assoc:index` in their bodies): type, (trait, method).
    pub(super) pending_assoc: Vec<(Ty, (usize, usize))>,
    /// The hidden function values already made for types without type parameters (`"{type:?}/trait/method"` → `fn`), and
    /// those being made for the others (whose bodies can need themselves again), with their `fn` and the names it captures.
    pub(super) dict_fns: HashMap<String, u32>,
    pub(super) dicts_making: Vec<(String, u32, Vec<String>)>,
    /// `Self::name(…)` in methods that take `self`: (trait, method) → the slot of `Program::trait_dispatch` that chooses,
    /// by the kind of `self`, a `fn` that takes only the written arguments.
    pub(super) self_slots: HashMap<(usize, usize), u32>,
    /// The associated types fixed by a constraint `T: Trait<Item = int>` (`"T::Item"` → `int`), for the type parameters
    /// entered last with that name.
    pub(super) assoc_alias: HashMap<String, Ty>,
    /// The string literals whose `{name}` are places filled by the call they are written in (`text::fill`, `replace`).
    pub(super) templates: HashSet<(usize, u32, u32)>,
    /// The tables of those slots.
    pub(super) self_dispatch: Vec<(u32, HashMap<String, u32>)>,
    /// Whether the body being compiled uses a hidden parameter, and the `fn`s whose bodies do.
    /// The trait of the `impl` whose method is the body being compiled, when it is [`Compiler::chosen_by_value`].
    pub(super) body_by_value: Option<String>,
    pub(super) table_used: bool,
    pub(super) uses_tables: HashSet<u32>,
    /// Type parameters with an operator constraint given a type whose operator takes tables.
    pub(super) op_table_uses: Vec<crate::compile::expr::operators::OpTableUse>,
    /// Whether the next lambda captures no hidden function values (a hidden function value for a type without type
    /// parameters needs none).
    pub(super) lambda_no_dicts: bool,
    /// Associated constants: (full name of the type, name) → the module that declares it and whether it is `private`. The
    /// value is the hidden `const` [`crate::compile::decl::inherent::assoc_const_name`] of that module.
    pub(super) assoc_consts: HashMap<(String, String), AssocConst>,
    /// The associated constants of traits, by the kind of the type (`type_key`) and the name (see `note_trait_consts`).
    pub(super) trait_consts:
        HashMap<(String, String), Vec<crate::compile::decl::consts::TraitConst>>,
    /// The `fn`s declared with `infix`.
    pub(super) infix_fns: HashSet<u32>,
    /// Operator implementations (scripts' `impl Add for T` and the host's operators).
    pub(super) op_impls: Vec<crate::compile::expr::operators::OpImpl>,
    /// The number of trait methods (slots of `Program::trait_dispatch`).
    pub(super) trait_slots: u32,
    /// Whether text lines without a stable ID are errors (`CompileOptions::require_text_ids`).
    pub(super) require_text_ids: bool,
    /// The modules whose file kind allows script syntax (NFC names).
    pub(super) script_modules: HashSet<String>,
    /// By module index: the lines (from, to: 1-based, `to` excluded) of the `script { }` embeddings of core language
    /// files, where script syntax is allowed.
    pub(super) script_lines: HashMap<usize, Vec<(u32, u32)>>,
    /// The attributes written in each module, by declaration (`#[deprecated]`, `#[non_exhaustive]`).
    pub(super) item_attrs:
        HashMap<(usize, crate::syntax::ast::AttrTarget), crate::syntax::ast::ItemAttrs>,
    /// The deprecated declarations, by what their uses resolve to.
    pub(super) deprecated: HashMap<crate::compile::attrs::DepKey, crate::compile::attrs::DepInfo>,
    /// The lines of each module's declarations that have attributes (uses inside a deprecated one are not reported).
    pub(super) dep_spans: HashMap<usize, Vec<(u32, u32)>>,
    /// The uses already reported as deprecated (module, position).
    pub(super) dep_reported: HashSet<(usize, Pos)>,
    /// The `#[non_exhaustive]` types (index into `types`) and the module that declares each.
    pub(super) non_exhaustive: HashMap<u32, usize>,
    /// The `#[test]` `fn`s and labels.
    pub(super) tests: Vec<crate::compile::attrs::TestDecl>,
    /// The source of each module (the text of the checks of `assert` is taken from it).
    pub(super) sources: Vec<Arc<str>>,
    /// The conditions of each module's `#![invariant]`.
    pub(super) module_invariants: HashMap<usize, Vec<crate::syntax::ast::CondAttr>>,
    /// The modules whose `#![invariant]` were compiled once (their diagnostics are reported only then).
    pub(super) invariants_compiled: HashSet<usize>,
    /// The declaration whose attributes a method's `fn` (by index) has: an inherent method's or a trait's default.
    pub(super) contract_targets: HashMap<u32, (usize, crate::syntax::ast::AttrTarget)>,
    /// The methods of `impl Trait for Type` (by `fn` index): the trait and the method.
    pub(super) trait_impl_methods: HashMap<u32, (usize, String)>,
    /// The contracts of the traits' methods, by trait and method.
    pub(super) trait_contracts: HashMap<(usize, String), crate::compile::contracts::UnitContract>,
    /// Whether the condition of a contract is being compiled (`contract_side_effect`).
    pub(super) in_contract: bool,
    /// Whether a condition compiled since this was last cleared may run the code of a `fn` (which may use random numbers).
    pub(super) contract_calls: bool,
    /// The contract of the body about to be compiled.
    pub(super) next_contract: Option<crate::compile::contracts::UnitContract>,
    /// Whether values of local variables are never moved out (`CompileOptions::keep_variables`).
    pub(super) keep_variables: bool,
    /// Whether what was written for an earlier meaning is reported (`CompileOptions::migrate`).
    pub(super) migrate: bool,
    /// The lines that can have stable IDs (in script order).
    pub(super) id_sites: Vec<IdSite>,
    /// The types of local variables (module index, position, type).
    pub(super) local_types: Vec<(usize, Pos, String)>,
    /// Method calls resolved to an inherent `fn` (for editors): module index of the call, position of the name, module
    /// index of the `impl`, type name without module, `fn` name.
    pub(super) inherent_calls: Vec<(usize, Pos, usize, String, String)>,
    /// Where a bare name could be a variant of the `enum` (for editors; see `Inference::variant_hints`).
    pub(super) variant_hints: Vec<(usize, Pos, String, Option<String>)>,
    /// The discriminants of the variants of an `enum` that wrote one (by index into `types`).
    pub(super) discriminants: HashMap<u32, Vec<i64>>,
    /// The literals read as `fixed`: the value and whether the written decimal is exactly it (for editors).
    pub(super) fixed_literals: Vec<(usize, Pos, crate::value::Fixed, bool)>,
    /// The collecting blocks (module index, position of `{`, the module whose names can be written without `module.`).
    pub(super) block_modules: Vec<(usize, Pos, Option<String>)>,
    /// The receiver blocks (module index, position of `{`, the receiver's type).
    pub(super) receiver_blocks: Vec<(usize, Pos, Ty)>,
    /// The calls of `Result::and_then` being compiled: where the lambda's `Ok(x)` values are, their module, and the error
    /// type of the receiver.
    pub(super) open_results: Vec<(Vec<Pos>, usize, Ty)>,
    /// The state while compiling REPL input (`spec/host/07-repl/`).
    pub(super) repl: Option<repl::ReplState>,
    /// Bodies whose number of registers exceeded the limit (module index, position). If there are no front-end diagnostics,
    /// they become errors.
    pub(super) reg_overflow: Vec<(usize, Pos)>,
    /// `let` variables never read (module index, position, name). Emitted as warnings only when there are no errors.
    pub(super) unused_vars: Vec<(usize, Pos, String)>,
    /// The `jump`s compiled: the label jumped to, the label that jumps (as written), and the variables in scope there.
    pub(super) jump_locals: Vec<(u32, String, Vec<String>)>,
    /// The `unknown_name` errors in labels: the index of the diagnostic, the label and the name.
    pub(super) unknown_in_labels: Vec<(usize, u32, String)>,
    /// The number of `fn`s declared in the scripts. The `fn`s of lambdas and higher-order methods come after these.
    pub(super) fn_total: u32,
    /// The `fn`s of lambdas and higher-order methods (from the `fn_total`-th entry of `Program::fns`; `None` until made).
    pub(super) lambdas: Vec<Option<FnCode>>,
    /// Synthesized labels produced by inline `spawn { ... }` blocks, indexed in allocation order after `total_labels`.
    pub(super) spawn_labels: Vec<Option<SpawnLabel>>,
    pub(super) spawn_seq: u32,
    pub(super) infer_spawn_ret: bool,
    /// How many lambdas with the same text were met in each label or `fn` (`FnCode::site`).
    pub(super) lambda_sites: HashMap<String, u32>,
    /// The copies of the default bodies of traits with type parameters, one for each instance (made among the lambdas).
    pub(super) instance_defaults: Vec<crate::compile::decl::traits::InstanceDefault>,
    /// The traits with an `impl` whose type parameters need hidden function values (`impl<T: Make> Fill for B<T>`):
    /// their methods are called with tables of function values, not chosen by the kind of the value alone.
    pub(super) table_traits: HashSet<usize>,
    /// The constant `dyn` values whose type arguments are not known (reported if they need a table).
    pub(super) untyped_dyns: Vec<crate::compile::decl::const_dyn::UntypedDyn>,
    /// Whether `dicts` is decided (an instance made later gets its own entries then).
    pub(super) dicts_decided: bool,
    /// The type parameters put in while compiling a copy of [`Self::instance_defaults`] (`T` is `int`).
    pub(super) param_subst: Vec<(String, Ty)>,
    /// The `fn`s made for higher-order methods (indices into `Program::fns`).
    pub(super) hofs: HashMap<crate::compile::expr::lambda::Hof, u32>,
    /// The `fn`s made for the methods of `Option` (indices into `Program::fns`).
    pub(super) opt_fns: HashMap<(crate::compile::expr::option::OptMethod, Vec<Ty>), u32>,
    /// The same for the methods of `Result`.
    pub(super) res_fns: HashMap<(crate::compile::expr::result::ResMethod, Vec<Ty>), u32>,
    /// Whether the expression being compiled is a `convert` expression of `migrations`, where scripts' `fn`s, variables, host
    /// commands and the random generator cannot be used (`migrate_impure_expr`).
    pub(super) migrate_expr: bool,
    /// The `const`s being computed (to find cycles).
    pub(super) const_stack: Vec<(usize, String)>,
    /// A failed `const` was used while computing a constant (its diagnostic is already out, so `not_constant` is not added).
    pub(super) const_quiet: bool,
    /// The bytes that constants and initial values may still make ([`super::decl::const_eval::MAX_CONST_BYTES`]).
    pub(super) const_bytes_left: usize,
    /// While computing the value of a command argument or of a `let` (`Program::command_calls`): what it used so far.
    /// `None` otherwise (constant expressions cannot use variables).
    pub(super) const_trace: Option<ConstTrace>,
    /// The number of value blocks being compiled (stop points cannot be written in them).
    pub(super) value_depth: u32,
    /// The position of the method name of the `join` that is the whole right-hand side of `let` or `=`, or a whole
    /// statement (where it can wait).
    pub(super) join_at: Option<Pos>,
    /// For each value block being compiled, whether it is a collecting block argument (for the diagnostic of a stop point).
    pub(super) value_kinds: Vec<bool>,
    /// The `value_depth` of each body being compiled of a statement over a `&mut` place, innermost last.
    pub(super) head_depths: Vec<u32>,
    /// For each collecting block argument being compiled, the script name of the module whose names can be written
    /// without `module.` (lambdas inside keep it).
    pub(super) omit: Vec<Option<Omitted>>,
    /// For each receiver block being compiled, the name of its receiver (a hidden name when it is not named) and the
    /// receiver's type. Only the last is searched for methods called without the receiver (blocks inside keep it).
    pub(super) receivers: Vec<(String, Ty)>,
    /// The type parameters of the `fn` (or type declaration) whose signature or body is being compiled.
    pub(super) type_params: Vec<TypeParam>,
    /// The label or `fn` whose body is being compiled (lambdas inside it keep it). `None` outside bodies.
    pub(super) unit: Option<(String, crate::tooling::source_map::UnitKind)>,
    /// The calls of host commands compiled so far (`Program::command_calls`).
    pub(super) calls: Vec<crate::tooling::source_map::CommandCall>,
    /// The calls of labels and `fn`s compiled so far (`Program::unit_calls`).
    pub(super) unit_calls: Vec<crate::tooling::source_map::UnitCall>,
    /// The string literals compiled so far (`Program::string_literals`).
    pub(super) strings: Vec<crate::tooling::source_map::StringLiteral>,
    /// Transitions, calls and spawns of named labels compiled so far (`Program::label_transitions`).
    pub(super) label_transitions: Vec<crate::tooling::source_map::LabelTransition>,
    /// The calls of label values (without the target, which is every label in `value_labels` of that type).
    pub(super) value_calls: Vec<(crate::tooling::source_map::LabelTransition, Ty)>,
    /// The labels used as values.
    pub(super) value_labels: HashSet<u32>,
    /// The `const fn`s by their flat index: the module and the declaration.
    pub(super) const_fns: HashMap<u32, (usize, LabelDecl)>,
    /// The signatures of `const fn`s decided early, for calls in constant expressions (taken by `declare`).
    pub(super) const_fn_sigs: HashMap<u32, Sig>,
    /// The names of `fn`s used as values in constant expressions, checked against the expected types once every signature
    /// is known.
    pub(super) const_fn_values: Vec<ConstFnValue>,
    /// The `const fn` whose body is being compiled.
    pub(super) const_fn_body: Option<u32>,
    /// What the passes of one compilation share about `const fn` calls.
    pub(super) const_run: Box<crate::compile::decl::const_fn::ConstFnRun>,
    /// A `const fn` call in the constant expression being computed has no value yet (a stand-in was used).
    pub(super) const_stand_in: bool,
    /// The constant expression being computed used a constant query that has only a declaration here
    /// ([`crate::Registry::is_decl_only`]). Its value is made up, so a failure to compute with it is not reported.
    pub(super) const_unknown: bool,
}

impl Compiler<'_> {
    /// In a `convert` expression, reports the use of something that is not allowed and returns true.
    pub(super) fn impure_use(&mut self, pos: Pos, what: &'static str) -> bool {
        if !self.migrate_expr {
            return false;
        }
        self.error(pos, DiagCode::MigrateImpureExpr, vec![("what", s(what))]);
        true
    }
}

/// The target of an assignment or update.
pub(super) struct TargetInfo {
    pub(super) place: PlaceRef,
    /// The type of the target (`None` if it cannot be decided).
    pub(super) ty: Option<Ty>,
    /// The steps that follow fields and indices from the variable.
    pub(super) steps: Vec<PathStep>,
    /// The expressions of the indices and keys of the steps (in step order), and their types.
    pub(super) indices: Vec<ExprId>,
    pub(super) index_tys: Vec<Ty>,
    /// The `struct` and field when the last step is a field of a `struct` (for its allowed values).
    pub(super) field: Option<(String, String)>,
}

/// One step after the name of the target (a field or an index).
pub(super) enum PathItem<'e> {
    Field(&'e str, Pos),
    Index(&'e Expr, Pos),
}

/// How an `enum` variant is written (`TypeName.Variant(expr, ...)`).
pub(super) struct VariantRef<'e> {
    /// The type (an index into `Compiler::types`).
    pub(super) ty: u32,
    /// The variant's own name (a name given with `as` is already resolved).
    pub(super) variant: alloc::borrow::Cow<'e, str>,
    pub(super) args: &'e [Expr],
    /// Whether `( )` is written (also with nothing in it).
    pub(super) called: bool,
    pub(super) pos: Pos,
}

/// A string literal passed to `seen` or `visited`.
pub(super) struct LiteralArg {
    pub(super) module: usize,
    pub(super) pos: Pos,
    /// Whether it is `seen` (false means `visited`).
    pub(super) seen: bool,
    pub(super) text: String,
}

/// Makes a string diagnostic argument.
pub(super) fn s(v: &str) -> DiagArg {
    DiagArg::Str(v.to_string())
}

/// The diagnostic arguments of a name. If there are close names, adds `suggestions`.
pub(super) fn name_args(name: &str, suggestions: Vec<String>) -> Vec<(&'static str, DiagArg)> {
    let mut args = vec![("name", s(name))];
    if !suggestions.is_empty() {
        args.push(("suggestions", DiagArg::List(suggestions)));
    }
    args
}

/// Whether the type is numeric (`int` or `float`). With `int_only`, only `int`.
pub(super) fn numeric_ok(t: &Ty, int_only: bool) -> bool {
    match t {
        Ty::Int | Ty::Fixed => true,
        Ty::Float => !int_only,
        _ => false,
    }
}

/// An associated constant: its index, where `pub` would go when it is private, and the scope of its `pub(…)`.
pub(super) type AssocConst = (usize, Option<Pos>, Option<VisArea>);

/// Where a declaration written with `pub(…)` can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum VisArea {
    /// The module at this path and the modules under it.
    Path(String),
    /// Every module of the package whose modules are named under this root (`""`: the program's own modules).
    Crate(String),
}

/// A name of a `fn` or label used as a value in a constant expression (`Compiler::const_fn_values`).
#[derive(Clone)]
pub(super) struct ConstFnValue {
    pub module: usize,
    pub pos: Pos,
    pub code: Code<u32>,
    pub written: String,
    /// The function or label type expected there.
    pub want: Ty,
}
