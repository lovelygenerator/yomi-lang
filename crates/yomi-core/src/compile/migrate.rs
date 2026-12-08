//! Structural checks of the inputs of save migration (`migrations` and frozen schema files; `spec/language/07-migrate.md`).

mod block;
mod structure;

pub(super) use structure::check_structure;
pub(crate) use structure::schema_module;
use structure::{error, version_arg};

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::program::{FrozenSchema, MigrateBlock, MigrateCode, MigrateOp};
use crate::syntax::ast::{Expr, Module, TyName, TypeDeclAst, TypeDeclKind};
use crate::syntax::parser::schema::{
    FileDsl, MigrateAst, MigrateStmt, MigrationsAst, MigrationsDsl, SchemaDsl, SchemaFileAst,
    VarRef,
};

/// Checks the blocks one by one and collects their operations and the labels of their `convert`s.
struct BlockPlanner<'c, 'r, 'f> {
    c: &'c mut Compiler<'r>,
    migrate_idx: usize,
    base_label: usize,
    /// The number of the next `convert` label (counted across the blocks).
    label_no: usize,
    out: Planned,
    found: &'f mut Vec<Diagnostic>,
}

/// The module name shown in diagnostics for the `migrations` module.
pub(crate) const MIGRATIONS_MODULE: &str = "migrations";

/// The result of the structural checks.
#[derive(Default)]
pub(super) struct MigrateInfo {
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
    if t.args.is_empty() {
        t.name.clone()
    } else {
        let args: Vec<String> = t.args.iter().map(ty_string).collect();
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
    fn from_frozen(c: &mut Compiler<'_>, version: u32, ast: &SchemaFileAst) -> Model {
        let keep = c.diags.len();
        let mut vars = BTreeMap::new();
        for m in &ast.modules {
            let idx = c
                .module_index
                .get(&format!("v{version}::{}", m.path))
                .copied();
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
            (Some(a), Some(b)) => self.same_in(a, b, None, &mut HashSet::new()),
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
                        .zip(a2)
                        .all(|(x, y)| self.same_in(x, y, params, seen))
            }
            (Ty::Struct(n1, a1), Ty::Struct(n2, a2)) | (Ty::Enum(n1, a1), Ty::Enum(n2, a2)) => {
                a1.len() == a2.len()
                    && a1
                        .iter()
                        .zip(a2)
                        .all(|(x, y)| self.same_in(x, y, params, seen))
                    && (n1 == n2
                        || !seen.insert((n1.clone(), n2.clone()))
                        || self.same_decl(n1, n2, seen))
            }
            (Ty::Fn(p1, r1), Ty::Fn(p2, r2)) => {
                p1.len() == p2.len()
                    && p1
                        .iter()
                        .zip(p2)
                        .all(|(x, y)| self.same_in(x, y, params, seen))
                    && self.same_in(r1, r2, params, seen)
            }
            (Ty::Param(p), Ty::Param(q)) => match params {
                Some((pa, pb)) => {
                    pa.iter().position(|t| t.name == *p) == pb.iter().position(|t| t.name == *q)
                }
                None => p == q,
            },
            _ => a == b,
        }
    }

    fn same_decl(&self, n1: &str, n2: &str, seen: &mut HashSet<(String, String)>) -> bool {
        let find = |n: &str| self.types.iter().find(|t| t.name == n);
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
            Some(t) => self.render(t, &mut HashSet::new()),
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
                let mut out = n.clone();
                if !args.is_empty() {
                    out.push_str(&format!("<{}>", list(args, seen)));
                }
                let decl = self.types.iter().find(|d| d.name == *n);
                if let Some(d) = decl
                    && seen.insert(n.clone())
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
                                        v.name.clone()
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
            format!("{name}<{}>", args.join(", "))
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
        global_map: HashMap::new(),
        consts: HashMap::new(),
        label_map: HashMap::new(),
        fn_map: HashMap::new(),
        identities: HashMap::new(),
        early_identities: HashMap::new(),
        poisoned: HashSet::new(),
        private: HashSet::new(),
        imports: HashMap::new(),
        pkg_imports: HashSet::new(),
        bad_imports: HashSet::new(),
        type_map: HashMap::new(),
        trait_map: HashMap::new(),
    }
}

impl Model {
    fn from_compiler(c: &Compiler<'_>) -> Model {
        Model {
            vars: c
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
                .collect(),
        }
    }
}

/// Registers the types of a frozen schema as versioned copies (`v2::game::Item`) so that the expressions of `migrate` blocks
/// can name them. Returns the names (`game::Item`) of the types that got a copy. Modules of registered packages are not copied
/// (their types are shared with the current scripts).
fn register_old_types(c: &mut Compiler<'_>, version: u32, ast: &SchemaFileAst) -> Vec<String> {
    let mut made: Vec<(usize, &crate::syntax::parser::schema::SchemaModuleAst)> = Vec::new();
    for m in ast
        .modules
        .iter()
        .filter(|m| !c.registry.has_namespace(&m.path))
    {
        let name = format!("v{version}::{}", m.path);
        let idx = c.modules.len();
        c.modules.push(mod_decl(&name));
        c.module_index.insert(name, idx);
        made.push((idx, m));
    }
    let same_version: HashMap<String, usize> =
        made.iter().map(|(i, m)| (m.path.clone(), *i)).collect();
    let packages: HashSet<String> = ast
        .modules
        .iter()
        .filter(|m| c.registry.has_namespace(&m.path))
        .map(|m| m.path.clone())
        .collect();
    for (idx, _) in &made {
        c.modules[*idx].imports = same_version.clone();
        c.modules[*idx].pkg_imports = packages.clone();
    }
    let asts: Vec<Module> = made
        .iter()
        .map(|(_, m)| Module {
            types: m.types.clone(),
            ..Module::default()
        })
        .collect();
    let mut slots = Vec::new();
    for ((idx, _), ast) in made.iter().zip(&asts) {
        c.cur_mod = *idx;
        slots.push(c.declare_type_names(ast));
    }
    for (((idx, _), ast), slot) in made.iter().zip(&asts).zip(&slots) {
        c.cur_mod = *idx;
        c.resolve_type_decls(ast, slot);
    }
    made.iter()
        .flat_map(|(_, m)| m.types.iter().map(|t| format!("{}::{}", m.path, t.name)))
        .collect()
}

/// Checks the `migrate` blocks against the frozen schemas and the current scripts, and warns about changes that no block
/// handles (`spec/language/07-migrate.md`, 7.4 and 7.5). Compiles the `convert` expressions. Runs after the scripts' labels
/// and `fn`s are compiled. `base_label` is the number of labels of the scripts.
pub(super) fn plan(
    info: &MigrateInfo,
    c: &mut Compiler<'_>,
    base_label: usize,
    found: &mut Vec<Diagnostic>,
) -> Planned {
    let current = info.schema_version;
    let script = Model::from_compiler(c);
    let mut out = Planned::default();
    for (v, ast) in &info.frozen {
        out.code.schemas.insert(
            *v,
            FrozenSchema {
                decls: frozen_decls(ast),
                versioned: Vec::new(),
            },
        );
    }
    let usable = usable_blocks(&info.migrations, &info.frozen);
    let prev_mod = c.cur_mod;
    let migrate_idx = c.modules.len();
    let needed = needed_versions(&usable, &info.frozen);
    if !info.frozen.is_empty() {
        set_up_migrations_module(c, info, &needed, &mut out);
    }
    let frozen: BTreeMap<u32, Model> = info
        .frozen
        .iter()
        .map(|(v, ast)| (*v, Model::from_frozen(c, *v, ast)))
        .collect();
    let mut planner = BlockPlanner {
        c,
        migrate_idx,
        base_label,
        label_no: 0,
        out,
        found,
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
    let BlockPlanner { c, out, found, .. } = planner;
    c.cur_mod = prev_mod;
    // The latest frozen schema differs from the current scripts, with no newer `migrate`
    if let Some((&latest, model)) = frozen.iter().next_back()
        && latest == current
        && schema_differs(&Shapes { types: &c.types }, model, &script)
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
    out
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
        if b.stmts
            .iter()
            .any(|(_, st)| matches!(st, MigrateStmt::Convert { .. }))
        {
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
    c.modules.push(mod_decl(MIGRATIONS_MODULE));
    let mut imports: HashMap<String, usize> = c
        .module_index
        .iter()
        .filter(|(_, i)| **i < migrate_idx)
        .map(|(p, i)| (p.clone(), *i))
        .collect();
    for (k, ast) in &info.frozen {
        let versioned = register_old_types(c, *k, ast);
        if needed.contains(k)
            && let Some(f) = out.code.schemas.get_mut(k)
        {
            f.versioned = versioned;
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
fn schema_differs(shapes: &Shapes<'_>, a: &Model, b: &Model) -> bool {
    a.vars.len() != b.vars.len()
        || a.vars.iter().any(|(k, va)| {
            b.vars.get(k).is_none_or(|vb| {
                va.persistent != vb.persistent || !shapes.same(va.ty.as_ref(), vb.ty.as_ref())
            })
        })
}
