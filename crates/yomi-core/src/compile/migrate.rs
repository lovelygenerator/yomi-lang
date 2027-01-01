//! Structural checks of the inputs of save migration (`migrations` and frozen schema files; `spec/language/14-migrate.md`).

mod block;
mod structure;

pub(super) use structure::check_structure;
#[cfg(feature = "editor")]
pub(crate) use structure::schema_module;
use structure::{error, version_arg};

use alloc::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::program::{
    CodeRenames, FrozenSchema, MigrateBlock, MigrateCode, MigrateOp, TypeConvert, TypeStatements,
};
use crate::syntax::ast::{Expr, Module, TyName, TypeDeclAst, TypeDeclKind};
use crate::syntax::parser::schema::{
    FileDsl, MigrateAst, MigrateStmt, MigrationsAst, MigrationsDsl, SchemaDsl, SchemaFileAst,
    SchemaModuleAst, VarRef,
};
use crate::value::{TypeKind, VariantDecl};
use crate::vm::save::adapt::Fitting;

/// Checks the blocks one by one and collects their operations and the labels of their `convert`s.
struct BlockPlanner<'c, 'r, 'f> {
    c: &'c mut Compiler<'r>,
    migrate_idx: usize,
    base_label: usize,
    /// The number of the next `convert` label (counted across the blocks).
    label_no: usize,
    out: Planned,
    found: &'f mut Vec<Diagnostic>,
    /// The new names of `rename fn` and `rename label`, to look up in the scripts once every block is read.
    new_codes: Vec<NewCode>,
}

/// The new name of a `rename fn` or `rename label`.
struct NewCode {
    label: bool,
    version: u32,
    name: String,
    pos: Pos,
}

/// The full names of the `fn`s (as scripts write them) and the labels of the scripts.
#[derive(Default)]
pub(super) struct CodeNames {
    pub fns: BTreeSet<String>,
    pub labels: BTreeSet<String>,
}

impl MigrateInfo {
    /// Whether a name of the root package is part of its schema: every name, or the names under a library's own name.
    fn owns(&self, name: &str) -> bool {
        self.library
            .as_deref()
            .is_none_or(|lib| crate::base::ident::under_package(name, lib))
    }

    /// Whether a block has a `rename fn` or a `rename label`.
    pub(super) fn renames_code(&self) -> bool {
        self.migrations
            .blocks
            .iter()
            .flat_map(|b| &b.stmts)
            .any(|(_, st)| matches!(st, MigrateStmt::RenameCode { .. }))
    }
}

/// The module name shown in diagnostics for the `migrations` module.
pub(crate) const MIGRATIONS_MODULE: &str = "migrations";

/// The module name of the `migrations` module of a package (`""` for the root package; `ui_kit::migrations`).
pub(crate) fn migrations_module(package: &str) -> String {
    if package.is_empty() {
        MIGRATIONS_MODULE.to_string()
    } else {
        format!("{package}::{MIGRATIONS_MODULE}")
    }
}

/// Whether `name` is the module name of a package's `migrations` module.
pub(crate) fn is_migrations_module(name: &str) -> bool {
    name == MIGRATIONS_MODULE
        || name
            .strip_suffix(MIGRATIONS_MODULE)
            .is_some_and(|h| h.ends_with("::"))
}

pub(crate) use crate::base::ident::split_package;

/// The result of the structural checks.
#[derive(Default)]
pub(super) struct MigrateInfo {
    /// The package (`""` for the root package).
    pub package: String,
    /// The packages with schema versions of their own (the names that are not the root package's).
    pub packages: Vec<String>,
    /// The root package's name when it is a library: its schema is the names under it only, as it is when another
    /// program depends on it.
    pub library: Option<String>,
    pub schema_version: u32,
    pub min_save_version: u32,
    migrations: MigrationsAst,
    /// The frozen schemas read without errors, by version.
    frozen: BTreeMap<u32, SchemaFileAst>,
}

impl MigrateInfo {
    /// For compiling without `migrations` (the REPL).
    pub(super) fn none() -> Self {
        MigrateInfo {
            schema_version: 1,
            min_save_version: 1,
            ..MigrateInfo::default()
        }
    }
}

/// The variables of one version of the schema, with their types as the compiler resolved them (a frozen schema is lowered
/// to the modules `vN::path`).
struct Model {
    /// `module.variable` to the variable.
    vars: BTreeMap<String, SchemaVar>,
}

struct SchemaVar {
    persistent: bool,
    /// `None` when the type could not be resolved.
    ty: Option<Ty>,
}

fn ty_string(t: &TyName) -> String {
    let args: Vec<String> = t.args.iter().map(ty_string).collect();
    if t.args.is_empty() {
        t.name.clone()
    } else if t.name.is_empty() {
        // A tuple, as `Ty::name` writes it
        let last = if args.len() == 1 { "," } else { "" };
        format!("({}{last})", args.join(", "))
    } else {
        format!("{}<{}>", t.name, args.join(", "))
    }
}

/// The shape of a declaration in a frozen schema, in the form of [`TypeDecl::signature`].
pub(crate) fn signature(d: &TypeDeclAst) -> String {
    let shape = shape(&d.kind);
    if d.type_params.is_empty() {
        return shape;
    }
    let (kw, rest) = shape.split_once(' ').unwrap_or((&shape, ""));
    format!(
        "{kw}{} {rest}",
        crate::syntax::canon::type_params(&d.type_params)
    )
}

fn shape(kind: &TypeDeclKind) -> String {
    match kind {
        TypeDeclKind::Struct(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(n, _, t)| format!("{n}: {}", ty_string(t)))
                .collect();
            if parts.is_empty() {
                "struct {}".to_string()
            } else {
                format!("struct {{ {} }}", parts.join(", "))
            }
        }
        TypeDeclKind::Enum(variants) => {
            let parts: Vec<String> = variants
                .iter()
                .map(|v| {
                    if v.args.is_empty() {
                        v.name.clone()
                    } else {
                        let a: Vec<String> = v.args.iter().map(ty_string).collect();
                        format!("{}({})", v.name, a.join(", "))
                    }
                })
                .collect();
            format!("enum {{ {} }}", parts.join(", "))
        }
    }
}

/// The `(name, signature)` of the declarations of a frozen schema, as in `TypeDecl::signature` (kept in the program for
/// loading).
fn frozen_decls(ast: &SchemaFileAst) -> Vec<(String, String)> {
    ast.modules
        .iter()
        .flat_map(|m| {
            m.types
                .iter()
                .map(|t| (format!("{}::{}", m.path, t.name), signature(t)))
        })
        .collect()
}

impl Model {
    /// The variables of a frozen schema whose types were registered as `vN::path` (their types resolved in those modules).
    fn from_frozen(
        c: &mut Compiler<'_>,
        version: u32,
        ast: &SchemaFileAst,
        migrate_idx: usize,
    ) -> Model {
        let keep = c.diags.len();
        let mut vars = BTreeMap::new();
        for m in &ast.modules {
            // The variables of a package's module have the package's types, which the hidden module can name
            let copy = c.module_index.get(&format!("v{version}::{}", m.path));
            let idx = match copy {
                None if c.registry.has_namespace(&m.path) => {
                    Some(migrate_idx).filter(|i| *i < c.modules.len())
                }
                copy => copy.copied(),
            };
            for v in &m.vars {
                let ty = idx.and_then(|i| {
                    c.cur_mod = i;
                    c.unit = None;
                    c.ty_from_name(&v.ty)
                });
                vars.insert(
                    format!("{}::{}", m.path, v.name),
                    SchemaVar {
                        persistent: v.persistent,
                        ty,
                    },
                );
            }
        }
        // A frozen schema that does not resolve is reported by its hash, not here
        c.diags.truncate(keep);
        Model { vars }
    }
}

/// Compares types by what they contain: declarations with different names (`v2::game::Item` and `game::Item`) are the same
/// when their fields or variants are.
struct Shapes<'a> {
    types: &'a [TypeDecl],
}

impl Shapes<'_> {
    fn same(&self, a: Option<&Ty>, b: Option<&Ty>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => self.same_in(a, b, None, &mut HashSet::default()),
            _ => false,
        }
    }

    fn same_in(
        &self,
        a: &Ty,
        b: &Ty,
        params: Option<(&[TypeParam], &[TypeParam])>,
        seen: &mut HashSet<(String, String)>,
    ) -> bool {
        match (a, b) {
            (Ty::List(x), Ty::List(y)) | (Ty::Option(x), Ty::Option(y)) => {
                self.same_in(x, y, params, seen)
            }
            (Ty::Map(k1, v1), Ty::Map(k2, v2)) | (Ty::Result(k1, v1), Ty::Result(k2, v2)) => {
                self.same_in(k1, k2, params, seen) && self.same_in(v1, v2, params, seen)
            }
            (Ty::Tuple(a1), Ty::Tuple(a2)) => {
                a1.len() == a2.len()
                    && a1
                        .iter()
                        .zip(a2.iter())
                        .all(|(x, y)| self.same_in(x, y, params, seen))
            }
            (Ty::Struct(n1, a1), Ty::Struct(n2, a2)) | (Ty::Enum(n1, a1), Ty::Enum(n2, a2)) => {
                a1.len() == a2.len()
                    && a1
                        .iter()
                        .zip(a2.iter())
                        .all(|(x, y)| self.same_in(x, y, params, seen))
                    && (n1 == n2
                        || !seen.insert((n1.to_string(), n2.to_string()))
                        || self.same_decl(n1, n2, seen))
            }
            (Ty::Fn(p1, r1), Ty::Fn(p2, r2)) | (Ty::Label(p1, r1), Ty::Label(p2, r2)) => {
                p1.len() == p2.len()
                    && p1
                        .iter()
                        .zip(p2.iter())
                        .all(|(x, y)| self.same_in(x, y, params, seen))
                    && self.same_in(r1, r2, params, seen)
            }
            (Ty::MutRef(x), Ty::MutRef(y)) => self.same_in(x, y, params, seen),
            (Ty::Param(p), Ty::Param(q)) => match params {
                Some((pa, pb)) => {
                    pa.iter().position(|t| *t.name == p[..])
                        == pb.iter().position(|t| *t.name == q[..])
                }
                None => p == q,
            },
            _ => a == b,
        }
    }

    fn same_decl(&self, n1: &str, n2: &str, seen: &mut HashSet<(String, String)>) -> bool {
        let find = |n: &str| crate::value::find_type(self.types, n);
        let (Some(d1), Some(d2)) = (find(n1), find(n2)) else {
            return false;
        };
        if d1.params.len() != d2.params.len() {
            return false;
        }
        let params = Some((&d1.params[..], &d2.params[..]));
        match (&d1.kind, &d2.kind) {
            (TypeKind::Struct { fields: f1 }, TypeKind::Struct { fields: f2 }) => {
                f1.len() == f2.len()
                    && f1
                        .iter()
                        .zip(f2)
                        .all(|((a, x), (b, y))| a == b && self.same_in(x, y, params, seen))
            }
            (TypeKind::Enum { variants: v1 }, TypeKind::Enum { variants: v2 }) => {
                v1.len() == v2.len()
                    && v1.iter().zip(v2).all(|(a, b)| {
                        a.name == b.name
                            && a.args.len() == b.args.len()
                            && a.args
                                .iter()
                                .zip(&b.args)
                                .all(|(x, y)| self.same_in(x, y, params, seen))
                    })
            }
            _ => false,
        }
    }
}

impl Shapes<'_> {
    /// The type with its declarations expanded (what it contains), for diagnostics about types with different names.
    fn text(&self, t: Option<&Ty>) -> String {
        match t {
            Some(t) => self.render(t, &mut HashSet::default()),
            None => ty_text(None),
        }
    }

    /// Each declaration is expanded the first time it appears.
    fn render(&self, t: &Ty, seen: &mut HashSet<String>) -> String {
        let list = |items: &[Ty], seen: &mut HashSet<String>| {
            items
                .iter()
                .map(|x| self.render(x, seen))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match t {
            Ty::List(x) => format!("list<{}>", self.render(x, seen)),
            Ty::Option(x) => format!("Option<{}>", self.render(x, seen)),
            Ty::Map(k, v) => format!("map<{}, {}>", self.render(k, seen), self.render(v, seen)),
            Ty::Result(k, v) => {
                format!("Result<{}, {}>", self.render(k, seen), self.render(v, seen))
            }
            Ty::Tuple(ts) => format!("({})", list(ts, seen)),
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                let mut out = n.to_string();
                if !args.is_empty() {
                    out.push_str(&format!("<{}>", list(args, seen)));
                }
                let decl = crate::value::find_type(self.types, &n[..]);
                if let Some(d) = decl
                    && seen.insert(n.to_string())
                {
                    let body = match &d.kind {
                        TypeKind::Struct { fields } => {
                            let fs: Vec<String> = fields
                                .iter()
                                .map(|(f, ft)| format!("{f}: {}", self.render(ft, seen)))
                                .collect();
                            format!("struct {{ {} }}", fs.join(", "))
                        }
                        TypeKind::Enum { variants } => {
                            let vs: Vec<String> = variants
                                .iter()
                                .map(|v| {
                                    if v.args.is_empty() {
                                        v.name.to_string()
                                    } else {
                                        format!("{}({})", v.name, list(&v.args, seen))
                                    }
                                })
                                .collect();
                            format!("enum {{ {} }}", vs.join(", "))
                        }
                    };
                    out.push(' ');
                    out.push_str(&body);
                }
                out
            }
            other => other.name(),
        }
    }
}

fn ty_text(t: Option<&Ty>) -> String {
    t.map_or_else(|| "?".to_string(), Ty::name)
}

/// The name as written in a `migrate` block (`v2::game::hp`).
fn written(r: &VarRef) -> String {
    let mut out = String::new();
    if let Some(v) = r.version {
        out.push_str(&format!("v{v}::"));
    }
    if !r.module.is_empty() {
        out.push_str(&r.module);
        out.push_str("::");
    }
    out.push_str(&r.name);
    out
}

/// One side of a `migrate` block: the schema and the version prefix names on that side must have (`None`: no prefix, for the
/// current scripts).
struct Side<'a> {
    model: &'a Model,
    prefix: Option<u32>,
}

impl<'a> Side<'a> {
    /// Looks up a variable named in the block. Returns the key (`module.variable`) and the variable.
    fn find(&self, r: &VarRef) -> Option<(String, &'a SchemaVar)> {
        if r.version != self.prefix || r.module.is_empty() {
            return None;
        }
        let key = format!("{}::{}", r.module, r.name);
        self.model.vars.get(&key).map(|v| (key, v))
    }

    /// The type named by `r` (`v2::game::Item`), without the version prefix, if `r` has this side's prefix.
    fn type_name(&self, r: &VarRef) -> Option<String> {
        if r.version != self.prefix || r.module.is_empty() {
            return None;
        }
        Some(format!("{}::{}", r.module, r.name))
    }

    /// A type written in the block, without the version prefix. The flag is false when a user-defined type has a wrong or
    /// a missing prefix (the type can then never be equal to the schema's).
    fn ty(&self, t: &TyName) -> (String, bool) {
        let mut ok = true;
        let text = self.ty_into(t, &mut ok);
        (text, ok)
    }

    fn ty_into(&self, t: &TyName, ok: &mut bool) -> String {
        let mut name = t.name.as_str();
        let versioned = name
            .split_once("::")
            .filter(|(v, _)| crate::syntax::expr::is_version_name(v));
        match (versioned, self.prefix) {
            (Some((v, rest)), Some(p)) if v[1..].parse::<u32>().ok() == Some(p) => name = rest,
            (Some(_), _) => *ok = false,
            (None, Some(_)) if name.contains("::") => *ok = false,
            _ => {}
        }
        if t.args.is_empty() {
            name.to_string()
        } else {
            let args: Vec<String> = t.args.iter().map(|a| self.ty_into(a, ok)).collect();
            if name.is_empty() {
                // A tuple type
                format!("({})", args.join(", "))
            } else {
                format!("{name}<{}>", args.join(", "))
            }
        }
    }
}

fn unknown_name(module: &str, r: &VarRef, side: &Side<'_>, version: u32, pos: Pos) -> Diagnostic {
    let mut args = vec![
        ("name", DiagArg::Str(written(r))),
        ("version", DiagArg::Int(i64::from(version))),
    ];
    let key = format!("{}::{}", r.module, r.name);
    let found = crate::diag::suggest::suggest(&key, side.model.vars.keys().map(String::as_str));
    if !found.is_empty() {
        args.push(("suggestions", DiagArg::List(found)));
    }
    error(module, pos.line, pos.col, DiagCode::UnknownSchemaName, args)
}

/// The compiled result of the `migrations` module.
#[derive(Default)]
pub(super) struct Planned {
    pub code: MigrateCode,
    /// The hidden labels that evaluate the `convert` expressions (to be put after the scripts' labels).
    pub labels: Vec<LabelCode>,
}

fn mod_decl(name: &str) -> ModDecl {
    ModDecl {
        name: name.to_string(),
        global_map: HashMap::default(),
        consts: HashMap::default(),
        label_map: HashMap::default(),
        fn_map: HashMap::default(),
        identities: HashMap::default(),
        early_identities: HashMap::default(),
        early_fns: HashMap::default(),
        early_labels: HashMap::default(),
        poisoned: HashSet::default(),
        private: HashMap::default(),
        scopes: HashMap::default(),
        imports: HashMap::default(),
        pkg_imports: HashSet::default(),
        bad_imports: HashSet::default(),
        std_consts: HashMap::default(),
        std_reexports: Vec::new(),
        std_const_uses: HashMap::default(),
        command_uses: HashMap::default(),
        type_map: HashMap::default(),
        trait_map: HashMap::default(),
        aliases: HashMap::default(),
        globs: Default::default(),
    }
}

impl Model {
    fn from_compiler(c: &Compiler<'_>) -> Model {
        let mut vars: BTreeMap<String, SchemaVar> = c
            .globals
            .iter()
            .map(|g| {
                (
                    format!("{}::{}", c.modules[g.module as usize].name, g.name),
                    SchemaVar {
                        persistent: g.persistent,
                        ty: Some(g.ty.clone()),
                    },
                )
            })
            .collect();
        for d in c.registry.vars() {
            let persistent = d.kind == crate::host::registry::Kind::Persistent;
            vars.insert(
                d.name.clone(),
                SchemaVar {
                    persistent,
                    ty: Some(d.ty.clone()),
                },
            );
        }
        Model { vars }
    }
}

/// Registers the types of a frozen schema as versioned copies (`v2::game::Item`) so that the expressions of `migrate` blocks
/// can name them. Returns the names (`game::Item`) of the types that got a copy. Modules of registered packages are not copied
/// (their types are shared with the current scripts).
fn register_old_types(c: &mut Compiler<'_>, version: u32, ast: &SchemaFileAst) -> Vec<String> {
    let mut made: Vec<(usize, &str, Vec<TypeDeclAst>)> = Vec::new();
    for m in &ast.modules {
        let own = m.types.iter().filter(|t| !of_package(c, ast, &m.path, t));
        let own: Vec<TypeDeclAst> = own.cloned().collect();
        if own.is_empty() && c.registry.has_namespace(&m.path) {
            continue;
        }
        let name = format!("v{version}::{}", m.path);
        let idx = c.modules.len();
        c.modules.push(mod_decl(&name));
        c.module_index.insert(name, idx);
        made.push((idx, &m.path, own));
    }
    let same_version: HashMap<String, usize> =
        made.iter().map(|(i, p, _)| (p.to_string(), *i)).collect();
    // A library's file has its own modules only, so the packages' types are named without a module of theirs in it
    let packages: HashSet<String> = c.types[..c.registry_types]
        .iter()
        .filter_map(|t| t.name.rsplit_once("::").map(|(ns, _)| ns.to_string()))
        .collect();
    for (idx, ..) in &made {
        c.modules[*idx].imports = same_version.clone();
        c.modules[*idx].pkg_imports = packages.clone();
    }
    let asts: Vec<Module> = made
        .iter()
        .map(|(_, _, types)| Module {
            types: types.clone(),
            ..Module::default()
        })
        .collect();
    let mut slots = Vec::new();
    let first = c.types.len();
    for ((idx, ..), ast) in made.iter().zip(&asts) {
        c.cur_mod = *idx;
        slots.push(c.declare_type_names(ast));
    }
    for (idx, path, _) in &made {
        c.add_package_types(*idx, path);
    }
    for (((idx, ..), ast), slot) in made.iter().zip(&asts).zip(&slots) {
        c.cur_mod = *idx;
        c.resolve_type_decls(ast, slot);
    }
    for ((idx, ..), ast) in made.iter().zip(&asts) {
        c.cur_mod = *idx;
        c.declare_consts(ast);
    }
    for (((idx, ..), ast), slot) in made.iter().zip(&asts).zip(&slots) {
        c.cur_mod = *idx;
        c.decide_discriminants(ast, slot);
    }
    c.keep_field_defaults_of(first..c.types.len());
    made.iter()
        .flat_map(|(_, p, types)| types.iter().map(move |t| format!("{p}::{}", t.name)))
        .collect()
}

impl Compiler<'_> {
    /// Makes the registry's types named `path::Name` reachable through the hidden module `idx`, which stands for the
    /// module and the package of the name `path` together.
    fn add_package_types(&mut self, idx: usize, path: &str) {
        for (i, t) in self.types[..self.registry_types].iter().enumerate() {
            if let Some((p, name)) = crate::base::ident::split_last(&t.name)
                && p == path
            {
                let map = &mut self.modules[idx].type_map;
                map.entry(name.to_string()).or_insert(i as u32);
            }
        }
    }

    /// The modules of the scripts as the `migrations` module names them. For a module with the name of a package,
    /// `gfx::Item` is the type with that full name, of either, and `crate::gfx::Shape` is the module's.
    fn modules_for_migrations(
        &mut self,
        mut imports: HashMap<String, usize>,
    ) -> HashMap<String, usize> {
        let shared: Vec<(String, usize)> = imports
            .iter()
            .filter(|(p, _)| self.registry.has_namespace(p))
            .map(|(p, i)| (p.clone(), *i))
            .collect();
        for (path, module) in shared {
            let mut both = self.modules[module].clone();
            both.type_map
                .retain(|n, i| *self.types[*i as usize].name == crate::base::ident::join(&path, n));
            let idx = self.modules.len();
            self.modules.push(both);
            self.add_package_types(idx, &path);
            imports.insert(
                crate::base::ident::join(crate::base::ident::SCRIPT_CRATE, &path),
                module,
            );
            imports.insert(path, idx);
        }
        imports
    }
}

/// Whether the type `t` in the module `path` of a frozen schema is a registered package's. A module of the scripts can have
/// the name of a package with a namespace (`gfx` and `sketch::gfx`); both have their types in the same `module`, but for the
/// types of the scripts whose names the package has too (`module crate::gfx`).
fn of_package(c: &Compiler<'_>, ast: &SchemaFileAst, path: &str, t: &TypeDeclAst) -> bool {
    if !c.registry.has_namespace(path) {
        return false;
    }
    if c.registry.module_collides(path) {
        return true;
    }
    let name = crate::base::ident::join(path, &t.name);
    let Some(d) = crate::value::find_type(&c.types[..c.registry_types], &name) else {
        return false;
    };
    // A schema frozen before the package had a type of this name has the scripts' type under it
    let own = crate::base::ident::join(crate::base::ident::SCRIPT_CRATE, &name);
    let known = |n: &str| {
        let has = |m: &SchemaModuleAst| {
            let mut types = m.types.iter();
            types.any(|t| crate::base::ident::join(&m.path, &t.name) == n)
        };
        ast.modules.iter().any(has)
    };
    let sig = signature(t);
    known(&own)
        || crate::value::find_type(&c.types, &own)
            .is_none_or(|o| d.signature() == sig && crate::value::plain_signature(o) != sig)
}

/// The declarations of a frozen schema with their default values, by their names without the version (`game::Item`): the
/// versioned copies, and the registry's declarations for the modules of registered packages.
fn frozen_types(c: &Compiler<'_>, version: u32, ast: &SchemaFileAst) -> Vec<TypeDecl> {
    let prefix = format!("v{version}::");
    let strip = |n: &str| n.strip_prefix(&prefix).map(str::to_string);
    let mut out = Vec::new();
    for m in &ast.modules {
        for t in &m.types {
            let name = format!("{}::{}", m.path, t.name);
            if of_package(c, ast, &m.path, t) {
                if let Some(d) = crate::value::find_type(&c.types[..c.registry_types], &name) {
                    out.push(d.clone());
                }
            } else if let Some(d) = crate::value::find_type(&c.types, &format!("{prefix}{name}")) {
                out.push(d.renamed(&strip));
            }
        }
    }
    out
}

/// Checks the `migrate` blocks against the frozen schemas and the current scripts, and warns about changes that no block
/// handles (`spec/language/14-migrate.md`, 14.4 and 14.5). Compiles the `convert` expressions. Runs after the scripts' labels
/// and `fn`s are compiled. `base_label` is the number of labels of the scripts.
pub(super) fn plan(
    info: &MigrateInfo,
    c: &mut Compiler<'_>,
    base_label: usize,
    names: &CodeNames,
    found: &mut Vec<Diagnostic>,
) -> Planned {
    let current = info.schema_version;
    let first_diag = found.len();
    let mut script = Model::from_compiler(c);
    script
        .vars
        .retain(|k, _| split_package(k, &info.packages).0 == info.package && info.owns(k));
    let mut out = Planned::default();
    for (v, ast) in &info.frozen {
        out.code.schemas.insert(
            *v,
            FrozenSchema {
                decls: frozen_decls(ast),
                versioned: Vec::new(),
                types: Vec::new(),
            },
        );
    }
    let own = own_blocks(info, &info.packages, found);
    let usable = usable_blocks(&own, &info.frozen);
    let prev_mod = c.cur_mod;
    let migrate_idx = c.modules.len();
    let needed = needed_versions(&usable, &info.frozen);
    if !info.frozen.is_empty() {
        set_up_migrations_module(c, info, &needed, &mut out);
    }

    let frozen: BTreeMap<u32, Model> = info
        .frozen
        .iter()
        .map(|(v, ast)| (*v, Model::from_frozen(c, *v, ast, migrate_idx)))
        .collect();
    let mut planner = BlockPlanner {
        c,
        migrate_idx,
        base_label,
        label_no: 0,
        out,
        found,
        new_codes: Vec::new(),
    };
    for block in usable {
        let n = block.version as u32;
        let new_frozen = frozen.contains_key(&n);
        let old = Side {
            model: &frozen[&(n - 1)],
            prefix: Some(n - 1),
        };
        let new = Side {
            model: frozen.get(&n).unwrap_or(&script),
            prefix: new_frozen.then_some(n),
        };
        planner.block(block, (&old, &new), new_frozen);
    }
    planner.check_new_codes(names);
    let BlockPlanner { c, out, found, .. } = planner;
    c.cur_mod = prev_mod;
    // The latest frozen schema differs from the current scripts, with no newer `migrate`
    if let Some((&latest, model)) = frozen.iter().next_back()
        && latest == current
        && schema_differs(&Shapes { types: &c.types }, model, &script, info)
    {
        let mut d = error(
            &format!("schema/v{latest}"),
            1,
            1,
            DiagCode::SchemaChangedSinceFreeze,
            version_arg(i64::from(latest)),
        );
        d.severity = Severity::Warning;
        found.push(d);
    }
    // The diagnostics of a package's blocks are in its `migrations` module
    if !info.package.is_empty() {
        let module = migrations_module(&info.package);
        for d in &mut found[first_diag..] {
            if d.module == MIGRATIONS_MODULE {
                d.module.clone_from(&module);
            } else if let Some(rest) = d.module.strip_prefix("schema/") {
                d.module = format!("{}::schema/{rest}", info.package);
            }
        }
    }
    out
}

/// The blocks of a package's `migrations`, without the statements that name another package's variables or types
/// (`migrate_foreign_package`), which are reported. A frozen schema's modules of another package are reported too.
fn own_blocks(
    info: &MigrateInfo,
    packages: &[String],
    found: &mut Vec<Diagnostic>,
) -> MigrationsAst {
    let owner = |path: &str| split_package(path, packages).0.to_string();
    let shown = |o: &str| {
        if o.is_empty() {
            "crate".to_string()
        } else {
            o.to_string()
        }
    };
    let module = migrations_module(&info.package);
    let foreign = |name: String, owner: String, pos: Pos| {
        error(
            &module,
            pos.line,
            pos.col,
            DiagCode::MigrateForeignPackage,
            vec![
                ("name", DiagArg::Str(name)),
                ("package", DiagArg::Str(owner)),
            ],
        )
    };
    for (v, ast) in &info.frozen {
        for m in &ast.modules {
            let o = owner(&m.path);
            if o != info.package {
                let mut d = foreign(m.path.clone(), shown(&o), m.pos);
                d.module = if info.package.is_empty() {
                    format!("schema/v{v}")
                } else {
                    format!("{}::schema/v{v}", info.package)
                };
                found.push(d);
            }
        }
    }
    let mut out = info.migrations.clone();
    for b in &mut out.blocks {
        b.stmts.retain(|(_, st)| {
            let mut bad = Vec::new();
            stmt_names(st, &mut |path, pos| {
                let o = owner(path);
                if o != info.package {
                    bad.push((path.to_string(), o, pos));
                }
            });
            for (n, o, p) in &bad {
                found.push(foreign(n.clone(), shown(o), *p));
            }
            bad.is_empty()
        });
    }
    out
}

/// The module paths of the variables and the user types a `migrate` statement names (without the version prefix).
fn stmt_names(st: &MigrateStmt, f: &mut dyn FnMut(&str, Pos)) {
    let mut var = |r: &VarRef| {
        if !r.module.is_empty() {
            f(&format!("{}::{}", r.module, r.name), r.pos);
        }
    };
    let mut tys: Vec<&TyName> = Vec::new();
    match st {
        MigrateStmt::Rename { old, new, .. } | MigrateStmt::RenameCode { old, new, .. } => {
            var(old);
            var(new);
        }
        MigrateStmt::Convert {
            old,
            old_ty,
            new,
            new_ty,
            ..
        } => {
            var(old);
            if let Some(n) = new {
                var(n);
            }
            tys.push(old_ty);
            tys.push(new_ty);
        }
        MigrateStmt::ConvertType { old, new, .. } => {
            tys.push(old);
            tys.push(new);
        }
        MigrateStmt::Drop { old, .. } => var(old),
    }
    while let Some(t) = tys.pop() {
        let name = match t.name.split_once("::") {
            Some((v, rest)) if crate::syntax::expr::is_version_name(v) => rest,
            _ => t.name.as_str(),
        };
        if name.contains("::") {
            f(name, t.pos);
        }
        tys.extend(t.args.iter());
    }
}

/// The blocks to check: one per version from 2 (the first of duplicates), whose old schema `v{n-1}` is frozen.
fn usable_blocks<'m>(
    migrations: &'m MigrationsAst,
    frozen: &BTreeMap<u32, SchemaFileAst>,
) -> Vec<&'m MigrateAst> {
    let mut seen: BTreeSet<i64> = BTreeSet::new();
    migrations
        .blocks
        .iter()
        .filter(|b| b.version >= 2 && seen.insert(b.version))
        .filter(|b| frozen.contains_key(&(b.version as u32 - 1)))
        .collect()
}

/// The frozen versions whose types need versioned copies: both sides of the blocks that have a `convert`.
fn needed_versions(usable: &[&MigrateAst], frozen: &BTreeMap<u32, SchemaFileAst>) -> BTreeSet<u32> {
    let mut needed = BTreeSet::new();
    for b in usable {
        let n = b.version as u32;
        if b.stmts.iter().any(|(_, st)| {
            matches!(
                st,
                MigrateStmt::Convert { .. } | MigrateStmt::ConvertType { .. }
            )
        }) {
            needed.insert(n - 1);
            if frozen.contains_key(&n) {
                needed.insert(n);
            }
        }
    }
    needed
}

/// Adds the hidden `migrations` module and lowers every frozen schema to versioned modules (`v2::game` with the type
/// `v2::game::Item`), importing every module and package, so that types are resolved and `convert` expressions compiled in
/// it. The programs keep the names of the copies only for the versions in `needed` (used when running `convert`).
fn set_up_migrations_module(
    c: &mut Compiler<'_>,
    info: &MigrateInfo,
    needed: &BTreeSet<u32>,
    out: &mut Planned,
) {
    let migrate_idx = c.modules.len();
    c.modules.push(mod_decl(&migrations_module(&info.package)));
    let mut imports: HashMap<String, usize> = c
        .module_index
        .iter()
        .filter(|(_, i)| **i < migrate_idx)
        .map(|(p, i)| (p.clone(), *i))
        .collect();
    imports = c.modules_for_migrations(imports);
    for (k, ast) in &info.frozen {
        let versioned = register_old_types(c, *k, ast);
        let types = frozen_types(c, *k, ast);
        if let Some(f) = out.code.schemas.get_mut(k) {
            f.types = types;
            if needed.contains(k) {
                f.versioned = versioned;
            }
        }
    }
    for (name, i) in c.module_index.iter().filter(|(_, i)| **i > migrate_idx) {
        imports.insert(name.clone(), *i);
    }
    let packages: HashSet<String> = c.types[..c.registry_types]
        .iter()
        .filter_map(|t| t.name.rsplit_once("::").map(|(ns, _)| ns.to_string()))
        .collect();
    c.modules[migrate_idx].imports = imports;
    c.modules[migrate_idx].pkg_imports = packages;
}

/// Whether the variables (names, kinds and types by what they contain) of two schemas differ.
fn schema_differs(shapes: &Shapes<'_>, a: &Model, b: &Model, info: &MigrateInfo) -> bool {
    let frozen = || a.vars.iter().filter(|(k, _)| info.owns(k));
    frozen().count() != b.vars.len()
        || frozen().any(|(k, va)| {
            b.vars.get(k).is_none_or(|vb| {
                va.persistent != vb.persistent || !shapes.same(va.ty.as_ref(), vb.ty.as_ref())
            })
        })
}
