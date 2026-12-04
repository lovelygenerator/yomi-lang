//! Internal types of the compiler (built-in functions, signatures, tables of module declarations, compiler state).

use super::*;

/// The type of an expression (`None` if it cannot be decided; a diagnostic was emitted) and the IR expression.
pub(super) type Typed = (Option<Ty>, ExprId);

/// One row of a type's method table (name, parameter types, instruction, return type).
pub(super) type MethodSig<'a> = (&'a str, Vec<Ty>, Method, Ty);

/// The names of built-in functions in the spec (section 3.8 of `spec/language/03-statements.md`). Declaring a variable
/// with the same name gives a warning.
pub(super) const BUILTIN_NAMES: &[&str] = &[
    "random",
    "random_float",
    "seen",
    "visited",
    "to_int",
    "to_float",
    "range",
    "Ok",
    "Err",
];

impl Builtin {
    /// Looks up the kind from the name of a built-in function. `None` if it is not a built-in function.
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "to_int" => Some(Builtin::ToInt),
            "to_float" => Some(Builtin::ToFloat),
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
            Builtin::ToFloat => &[Ty::Int],
            Builtin::Seen | Builtin::Visited => &[Ty::Str],
            Builtin::Random | Builtin::Range => &[Ty::Int, Ty::Int],
            Builtin::RandomFloat => &[],
        }
    }

    /// The return type of a built-in function.
    pub(super) fn ret(self) -> Ty {
        match self {
            Builtin::Range => Ty::List(Box::new(Ty::Int)),
            Builtin::ToInt | Builtin::Random => Ty::Int,
            Builtin::ToFloat | Builtin::RandomFloat => Ty::Float,
            Builtin::Seen | Builtin::Visited => Ty::Bool,
        }
    }
}

/// What the first half of `name.` refers to.
pub(super) enum Target {
    /// A module (index).
    Module(usize),
    /// An `import`ed package.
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

/// The return type of a label.
#[derive(Debug, Clone, Default)]
pub(super) enum RetTy {
    /// There is no return type.
    #[default]
    None,
    Ty(Ty),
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
}

/// The parameter names and default values of the callee (for arranging the arguments of a call;
/// [`Compiler::arrange_args`]).
#[derive(Debug, Clone, Default)]
pub(super) struct ParamSpec {
    pub(super) name: Option<String>,
    pub(super) default: Option<Value>,
}

impl Sig {
    /// Turns parameter names and default values into the form for arranging the arguments of a call.
    pub(super) fn specs(&self) -> Vec<ParamSpec> {
        self.names
            .iter()
            .zip(&self.defaults)
            .map(|(n, d)| ParamSpec {
                name: Some(n.clone()),
                default: d.clone(),
            })
            .collect()
    }
}

impl Sig {
    /// Whether it can only be called with `call` (it has parameters or a return type).
    pub(super) fn callable(&self) -> bool {
        !self.params.is_empty() || !matches!(self.ret, RetTy::None)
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
    /// Names whose declaration failed. Even if used, "undeclared" is not reported (no cascading).
    pub(super) poisoned: HashSet<String>,
    /// Names declared with `private` (other modules cannot use them).
    pub(super) private: HashSet<String>,
    /// `import`ed modules (name → module index).
    pub(super) imports: HashMap<String, usize>,
    /// `import`ed packages (and namespaces in which the host declared variables).
    pub(super) pkg_imports: HashSet<String>,
    /// Names of `import`s that did not exist (even if used, diagnostics are not repeated).
    pub(super) bad_imports: HashSet<String>,
    /// `struct`s and `enum`s declared in this module (name → index into `Compiler::types`).
    pub(super) type_map: HashMap<String, u32>,
    /// Traits declared in this module (name → index into `Compiler::traits`).
    pub(super) trait_map: HashMap<String, usize>,
    /// `const`s declared in this module.
    pub(super) consts: HashMap<String, super::consts::ConstEntry>,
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
    pub(super) refs: LabelRefs,
    /// The number of loops currently entered (whether `break` and `continue` can be written).
    pub(super) loop_depth: u32,
    /// The name of this label and its return type.
    pub(super) name: String,
    pub(super) ret: RetTy,
    /// Whether this is the body of a `fn` (quote lines, `jump` and commands with side effects cannot be written, and module
    /// variables cannot be written to).
    pub(super) in_fn: bool,
    /// The record for the liveness check of local variables of function types.
    pub(super) live: lambda::FnLive,
    /// The record for the warning `unused_variable`.
    pub(super) lets: LetUse,
}

impl LabelCtx {
    /// The state for compiling the body of a label or `fn` called `name`.
    pub(super) fn new(name: String, ret: RetTy, in_fn: bool) -> Self {
        Self {
            ir: Ir::default(),
            locals: Vec::new(),
            scopes: vec![HashMap::new()],
            ids: HashSet::new(),
            refs: LabelRefs::default(),
            loop_depth: 0,
            name,
            ret,
            in_fn,
            live: Default::default(),
            lets: Default::default(),
        }
    }

    /// The state for compiling a lambda or a fused chain (a function the compiler makes) with these locals and first scope.
    pub(super) fn lambda(locals: Vec<LocalInfo>, scope: Scope) -> Self {
        let mut ctx = Self::new(super::lambda::LAMBDA_NAME.to_string(), RetTy::None, true);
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
    pub(super) origins: Vec<crate::source_map::ValueOrigin>,
}

/// What a traced constant computation used (`Program::command_calls`).
#[derive(Default)]
pub(super) struct ConstTrace {
    /// Whether `let`s of the body may be used (not inside lambdas and fused chains, which have their own locals).
    pub(super) follow_lets: bool,
    pub(super) slots: Vec<u32>,
    pub(super) origins: Vec<crate::source_map::ValueOrigin>,
}

impl ConstTrace {
    pub(super) fn add_origin(&mut self, o: crate::source_map::ValueOrigin) {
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
    /// Argument values of recorded calls that used `let`s: (call, argument, slots used). Dropped at the end of the body
    /// if any of the slots was assigned.
    pub(super) pending: Vec<(usize, usize, Vec<u32>)>,
}

/// The state of the whole compiler: the registry, diagnostics, declarations per module, the module and label being looked
/// at.
/// One `import` that could be registered.
pub(super) struct ImportSite {
    pub(super) module: usize,
    pub(super) local: String,
    pub(super) path: String,
    pub(super) pos: Pos,
}

pub(super) struct Compiler<'a> {
    pub(super) registry: &'a Registry,
    pub(super) diags: Vec<Diagnostic>,
    pub(super) modules: Vec<ModDecl>,
    /// Module name (path, `story::ch1`) → index (only the first one with a valid name).
    pub(super) module_index: HashMap<String, usize>,
    /// `import`s used (module index, name used in the script). Used for the warning `unused_import`.
    pub(super) used_imports: std::cell::RefCell<HashSet<(usize, String)>>,
    /// `import`s that could be registered (subject to the warning `unused_import`).
    pub(super) import_sites: Vec<ImportSite>,
    /// The last word of the path → index (if the same word appears more than once, the earlier one). Used for the diagnostic
    /// of using a module that is not `import`ed, and for searching candidates.
    pub(super) module_last: HashMap<String, usize>,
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
    /// Whether type declarations have been read (until then, the nesting depth of types is not checked).
    pub(super) types_ready: bool,
    /// `map` key types met while reading type declarations (whether they can be keys is checked after the type declarations
    /// have been read). Module index, position, key type.
    pub(super) pending_keys: Vec<(usize, Pos, Ty)>,
    /// Constraints met while reading type declarations, checked after them (module index, position, type parameter name,
    /// type, constraint, the type parameters in scope).
    pub(super) pending_bounds: Vec<PendingBound>,
    pub(super) traits: Vec<traits::TraitInfo>,
    pub(super) impls: Vec<traits::ImplInfo>,
    /// (trait, kind of values) → index into `impls`.
    pub(super) impl_index: HashMap<(usize, String), usize>,
    /// The number of trait methods (slots of `Program::trait_dispatch`).
    pub(super) trait_slots: u32,
    /// Whether text lines without a stable ID are errors (`CompileOptions::require_text_ids`).
    pub(super) require_text_ids: bool,
    /// Whether values of local variables are never moved out (`CompileOptions::keep_variables`).
    pub(super) keep_variables: bool,
    /// The lines that can have stable IDs (in script order).
    pub(super) id_sites: Vec<IdSite>,
    /// The types of local variables (module index, position, type).
    pub(super) local_types: Vec<(usize, Pos, String)>,
    /// The state while compiling REPL input (`spec/host/07-repl.md`).
    pub(super) repl: Option<repl::ReplState>,
    /// Bodies whose number of registers exceeded the limit (module index, position). If there are no front-end diagnostics,
    /// they become errors.
    pub(super) reg_overflow: Vec<(usize, Pos)>,
    /// `let` variables never read (module index, position, name). Emitted as warnings only when there are no errors.
    pub(super) unused_vars: Vec<(usize, Pos, String)>,
    /// The number of `fn`s declared in the scripts. The `fn`s of lambdas and higher-order methods come after these.
    pub(super) fn_total: u32,
    /// The `fn`s of lambdas and higher-order methods (from the `fn_total`-th entry of `Program::fns`; `None` until made).
    pub(super) lambdas: Vec<Option<FnCode>>,
    /// The `fn`s made for higher-order methods (indices into `Program::fns`).
    pub(super) hofs: HashMap<lambda::Hof, u32>,
    /// The `fn`s made for the methods of `Option` (indices into `Program::fns`).
    pub(super) opt_fns: HashMap<option::OptMethod, u32>,
    /// The same for the methods of `Result`.
    pub(super) res_fns: HashMap<result::ResMethod, u32>,
    /// Whether the expression being compiled is a `convert` expression of `migrations`, where scripts' `fn`s, variables, host
    /// commands and the random generator cannot be used (`migrate_impure_expr`).
    pub(super) migrate_expr: bool,
    /// The `const`s being computed (to find cycles).
    pub(super) const_stack: Vec<(usize, String)>,
    /// A failed `const` was used while computing a constant (its diagnostic is already out, so `not_constant` is not added).
    pub(super) const_quiet: bool,
    /// While computing the value of a command argument or of a `let` (`Program::command_calls`): what it used so far.
    /// `None` otherwise (constant expressions cannot use variables).
    pub(super) const_trace: Option<ConstTrace>,
    /// The number of value blocks being compiled (stop points cannot be written in them).
    pub(super) value_depth: u32,
    /// The type parameters of the `fn` (or type declaration) whose signature or body is being compiled.
    pub(super) type_params: Vec<TypeParam>,
    /// The label or `fn` whose body is being compiled (lambdas inside it keep it). `None` outside bodies.
    pub(super) unit: Option<(String, crate::source_map::UnitKind)>,
    /// The calls of host commands compiled so far (`Program::command_calls`).
    pub(super) calls: Vec<crate::source_map::CommandCall>,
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
    /// The expressions of the indices and keys of the steps (in step order).
    pub(super) indices: Vec<ExprId>,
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
    pub(super) variant: &'e str,
    pub(super) args: &'e [Expr],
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

/// Whether the return value of a command has a type that can be stored in script variables.
pub(super) fn bindable(t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Str | Ty::Identity => true,
        Ty::Struct(_, args) | Ty::Enum(_, args) => args.iter().all(bindable),
        Ty::List(i) | Ty::Option(i) => bindable(i),
        Ty::Map(k, v) | Ty::Result(k, v) => bindable(k) && bindable(v),
        _ => false,
    }
}

/// Whether the type is numeric (`int` or `float`). With `int_only`, only `int`.
pub(super) fn numeric_ok(t: &Ty, int_only: bool) -> bool {
    match t {
        Ty::Int => true,
        Ty::Float => !int_only,
        _ => false,
    }
}
