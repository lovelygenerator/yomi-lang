//! The inputs of save migration: the declarations of frozen schemas and the names used in the save migration file.

use super::*;
use crate::syntax::parser::schema::{
    FileDsl, MigrateStmt, MigrationsDsl, SchemaDsl, SchemaFileAst, VarRef,
};

/// Adds to `out` the declarations of the frozen schemas and the references of the save migration file to them and to the
/// scripts' variables and types (`vN::game::hp` to the frozen schema `vN`, `game::hp` to the module `game`). `schemas` and
/// `migrations` are `(module, source)`, with the names the editor gives the files (`schema::v2`); the symbols of a frozen
/// schema have that module, with the schema's module path (`game`) as their container. Called after the modules are
/// analyzed.
pub(super) fn analyze_migrations(
    out: &mut Analysis,
    migrations: Option<(&str, &str)>,
    schemas: &[(&str, &str)],
) {
    let mut versions: HashMap<u32, String> = HashMap::default();
    for (name, source) in schemas {
        let (ast, _) = SchemaDsl.read(source, name, name);
        if let Some(v) = ast.version {
            versions.insert(v, (*name).to_string());
        }
        declare_schema(out, name, &ast);
    }
    let Some((name, source)) = migrations else {
        return;
    };
    let (ast, _) = MigrationsDsl.read(source, name, name);
    let r = Resolver {
        versions: &versions,
    };
    for block in &ast.blocks {
        for (_, stmt) in &block.stmts {
            let (refs, types): (Vec<&VarRef>, Vec<&TyName>) = match stmt {
                MigrateStmt::Rename { old, new, .. } => (vec![old, new], Vec::new()),
                MigrateStmt::RenameCode { label, new, .. } => {
                    r.code(out, name, *label, new);
                    continue;
                }
                MigrateStmt::ConvertType { old, new, .. } => (Vec::new(), vec![old, new]),
                MigrateStmt::Convert {
                    old,
                    old_ty,
                    new,
                    new_ty,
                    ..
                } => (
                    core::iter::once(old).chain(new.as_ref()).collect(),
                    vec![old_ty, new_ty],
                ),
                MigrateStmt::Drop { old, .. } => (vec![old], Vec::new()),
            };
            for v in refs {
                r.var(out, name, v);
            }
            for t in types {
                r.ty(out, name, t);
            }
        }
    }
}

fn declare_schema(out: &mut Analysis, file: &str, ast: &SchemaFileAst) {
    let first = out.symbols.len();
    for m in &ast.modules {
        let container = Some(m.path.clone());
        for t in &m.types {
            match &t.kind {
                TypeDeclKind::Struct(fields) => {
                    add(
                        out,
                        SymbolKind::Struct,
                        &t.name,
                        t.pos,
                        format!("struct {}", t.name),
                        container.clone(),
                    );
                    for (fname, fpos, fty) in fields {
                        add(
                            out,
                            SymbolKind::Field,
                            fname,
                            *fpos,
                            format!("{fname}: {}", ty_text(fty)),
                            Some(t.name.clone()),
                        );
                    }
                }
                TypeDeclKind::Enum(variants) => {
                    add(
                        out,
                        SymbolKind::Enum,
                        &t.name,
                        t.pos,
                        format!("enum {}", t.name),
                        container.clone(),
                    );
                    for v in variants {
                        add(
                            out,
                            SymbolKind::Variant,
                            &v.name,
                            v.pos,
                            v.name.clone(),
                            Some(t.name.clone()),
                        );
                    }
                }
            }
        }
        for v in &m.vars {
            let kind = if v.persistent { "persistent" } else { "save" };
            add(
                out,
                SymbolKind::Var,
                &v.name,
                v.pos,
                format!("{kind} var {}: {}", v.name, ty_text(&v.ty)),
                container.clone(),
            );
        }
    }
    for s in &mut out.symbols[first..] {
        s.module = file.to_string();
    }
}

fn add(
    out: &mut Analysis,
    kind: SymbolKind,
    name: &str,
    pos: Pos,
    detail: String,
    container: Option<String>,
) {
    out.symbols.push(Symbol {
        kind,
        name: name.to_string(),
        module: String::new(),
        span: span_of(pos, name),
        detail,
        container,
        private: false,
        visible_in: None,
        deprecated: None,
    });
}

/// Where the last name of `v2::game::hp` is.
fn last_name(r: &VarRef) -> Pos {
    let version = r.version.map_or(0, |v| chars(&format!("v{v}::")));
    Pos {
        line: r.pos.line,
        col: r.pos.col + version + chars(&r.module) + 2,
    }
}

/// The type of an `impl` from its name (`Pen` of `impl<T> Tool for Pen<T>`).
fn impl_target(name: &str) -> String {
    let mut depth = 0u32;
    let mut plain = String::new();
    for c in name.replace("->", "").chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain.rsplit(' ').next().unwrap_or_default().to_string()
}

/// Finds what the names of the save migration file refer to.
struct Resolver<'a> {
    /// The version of each frozen schema and the module name of its file.
    versions: &'a HashMap<u32, String>,
}

impl Resolver<'_> {
    /// `(module of the declaration, container)` for a name written with the module path `path` and the version prefix.
    fn place(&self, version: Option<u32>, path: &str) -> Option<(String, Option<String>)> {
        match version {
            Some(v) => Some((self.versions.get(&v)?.clone(), Some(path.to_string()))),
            None => Some((path.to_string(), None)),
        }
    }

    fn var(&self, out: &mut Analysis, file: &str, r: &VarRef) {
        if r.module.is_empty() {
            return;
        }
        let Some((module, container)) = self.place(r.version, &r.module) else {
            return;
        };
        refer(out, file, last_name(r), &r.name, |s| {
            s.kind == SymbolKind::Var && s.module == module && s.container == container
        });
    }

    /// The new name of a `rename fn` or `rename label` (the old one is in no file).
    fn code(&self, out: &mut Analysis, file: &str, label: bool, r: &VarRef) {
        if r.version.is_some() {
            return;
        }
        let method = r.module.rsplit_once("::");
        refer(out, file, last_name(r), &r.name, |s| {
            match (&s.container, s.kind) {
                (None, SymbolKind::Label) => label && s.module == r.module,
                (None, SymbolKind::Fn) => !label && s.module == r.module,
                (Some(c), SymbolKind::Fn | SymbolKind::Method) if !label => {
                    method.is_some_and(|(m, t)| s.module == m && impl_target(c) == t)
                }
                _ => false,
            }
        });
    }

    fn ty(&self, out: &mut Analysis, file: &str, t: &TyName) {
        for a in &t.args {
            self.ty(out, file, a);
        }
        let Some((path, name)) = t.name.rsplit_once("::") else {
            return;
        };
        let (version, path) = match path.split_once("::") {
            Some((v, rest)) if crate::syntax::expr::is_version_name(v) => {
                (v[1..].parse::<u32>().ok(), rest)
            }
            // `crate::gfx::Shape`: the module's type where a package has one of that name
            _ => (None, path.strip_prefix("crate::").unwrap_or(path)),
        };
        let Some((module, container)) = self.place(version, path) else {
            return;
        };
        let at = Pos {
            line: t.pos.line,
            col: t.pos.col + chars(&t.name) - chars(name),
        };
        refer(out, file, at, name, |s| {
            matches!(s.kind, SymbolKind::Struct | SymbolKind::Enum)
                && s.module == module
                && (container.is_none() || s.container == container)
        });
    }
}

fn refer(out: &mut Analysis, file: &str, at: Pos, name: &str, is: impl Fn(&Symbol) -> bool) {
    if let Some(target) = out.symbols.iter().position(|s| s.name == name && is(s)) {
        out.references.push(Reference {
            module: file.to_string(),
            span: span_of(at, name),
            target,
        });
    }
}
