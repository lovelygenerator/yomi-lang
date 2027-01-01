//! Frozen schema files (`yomi schema freeze`, `yomi schema extract`) and the template of `migrate` blocks
//! (`yomi migrate-init`); sections 7.3 and 6.14 of the spec.

use crate::prelude::*;

use alloc::collections::BTreeMap;

use crate::diag::{Diagnostic, Severity};
use crate::host::registry::{Kind, Registry};
use crate::host::type_expand::Expander;
use crate::program::Program;
use crate::syntax::parser::schema::{fnv1a_bytes, parse_schema_file};
use crate::value::{Ty, TypeDecl, TypeKind, Value};
use crate::vm::save::persistent;
use crate::vm::{LoadError, save};

/// A variable of a schema.
struct Var {
    name: String,
    persistent: bool,
    ty: String,
}

fn split_name(name: &str) -> (&str, &str) {
    crate::base::ident::split_last(name).unwrap_or(("", name))
}

/// `struct { a: int }` of the type `game::Item` becomes `struct Item { a: int }` (`struct<T> { a: T }` becomes
/// `struct Item<T> { a: T }`).
fn declaration(name: &str, signature: &str) -> String {
    let (head, rest) = signature.split_once(" {").unwrap_or((signature, ""));
    let (kind, params) = head.split_at(head.find('<').unwrap_or(head.len()));
    format!("{kind} {}{params} {{{rest}", split_name(name).1)
}

/// The declarations and the variables of one module (`name`, text).
type ModuleItems<'a> = (Vec<(&'a str, String)>, Vec<(&'a str, String)>);

/// Writes a frozen schema file (7.3). `types` are `(module.Type, shape)`.
fn render(version: u32, types: &[(String, String)], vars: &[Var]) -> String {
    let mut modules: BTreeMap<&str, ModuleItems<'_>> = BTreeMap::new();
    for (name, sig) in types {
        let (module, short) = split_name(name);
        modules
            .entry(module)
            .or_default()
            .0
            .push((short, declaration(name, sig)));
    }
    for v in vars {
        let (module, short) = split_name(&v.name);
        let kind = if v.persistent { "persistent" } else { "save" };
        modules
            .entry(module)
            .or_default()
            .1
            .push((short, format!("{kind} var {short}: {}", v.ty)));
    }
    let mut body = String::from("\n");
    for (module, (mut decls, mut vars)) in modules {
        decls.sort();
        vars.sort();
        body.push_str(&format!("module {module} {{\n"));
        for (_, text) in decls.iter().chain(&vars) {
            body.push_str(&format!("    {text}\n"));
        }
        body.push_str("}\n");
    }
    format!(
        "schema {version} hash \"{:016x}\"\n{body}",
        fnv1a_bytes(body.as_bytes())
    )
}

fn program_vars(program: &Program, registry: &Registry) -> Vec<Var> {
    let mut vars: Vec<Var> = program
        .globals
        .iter()
        .map(|g| Var {
            name: crate::base::ident::join(&program.modules[g.module as usize], &g.name),
            persistent: g.persistent,
            ty: g.ty.name(),
        })
        .collect();
    vars.extend(registry.vars().iter().map(|d| Var {
        name: d.name.clone(),
        persistent: d.kind == Kind::Persistent,
        ty: d.ty.name(),
    }));
    vars
}

/// The declarations of the program, with the default values of their fields (`struct { a: int = 0 }`) when `defaults`.
fn program_types(program: &Program, defaults: bool) -> Vec<(String, String)> {
    program
        .types
        .iter()
        // The built-in types (`Ordering`; without a module) are the same in every program
        .filter(|t| t.name.contains(crate::base::ident::PATH_SEP))
        .map(|t| {
            let shape = if defaults {
                shape_with_defaults(t)
            } else {
                t.signature()
            };
            (t.name.to_string(), shape)
        })
        .collect()
}

/// `name: type` with ` = default` when the default value can be written as a literal.
fn field_text(name: &str, ty: &Ty, default: Option<&Value>) -> String {
    match default.and_then(literal) {
        Some(v) => format!("{name}: {} = {v}", ty.name()),
        None => format!("{name}: {}", ty.name()),
    }
}

/// [`TypeDecl::signature`] with the default values of the fields.
fn shape_with_defaults(t: &TypeDecl) -> String {
    let body = match t.kind() {
        TypeKind::Struct { fields } if fields.is_empty() => "struct {}".to_string(),
        TypeKind::Struct { fields } => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(n, ty)| field_text(n, ty, t.field_default(n)))
                .collect();
            format!("struct {{ {} }}", parts.join(", "))
        }
        TypeKind::Enum { variants } => {
            let parts: Vec<String> = variants
                .iter()
                .map(|v| match v.field_names() {
                    Some([]) => format!("{} {{}}", v.name()),
                    Some(names) => {
                        let fs: Vec<String> = names
                            .iter()
                            .zip(v.args())
                            .map(|(n, ty)| field_text(n, ty, t.variant_field_default(v.name(), n)))
                            .collect();
                        format!("{} {{ {} }}", v.name(), fs.join(", "))
                    }
                    None if v.args().is_empty() => v.name().to_string(),
                    None => {
                        let a: Vec<String> = v.args().iter().map(Ty::name).collect();
                        format!("{}({})", v.name(), a.join(", "))
                    }
                })
                .collect();
            format!("enum {{ {} }}", parts.join(", "))
        }
    };
    if t.params().is_empty() {
        return body;
    }
    let ps: Vec<String> = t
        .params()
        .iter()
        .map(crate::value::TypeParam::text)
        .collect();
    let (kw, rest) = body.split_once(' ').unwrap_or((&body, ""));
    format!("{kw}<{}> {rest}", ps.join(", "))
}

/// A value written as a literal of the scripts (`None` for values that have no literal: identities, functions and
/// handles).
fn literal(v: &Value) -> Option<String> {
    let list = |items: &[Value]| -> Option<String> {
        let parts: Option<Vec<String>> = items.iter().map(literal).collect();
        Some(parts?.join(", "))
    };
    Some(match v {
        Value::Unit => "()".to_string(),
        Value::Int(n) => n.to_string(),
        Value::Float(x) => {
            let t = format!("{x:?}");
            if t.contains(['.', 'e', 'E']) {
                t
            } else {
                format!("{t}.0")
            }
        }
        Value::Fixed(x) => format!("{x}fx"),
        Value::Bool(b) => b.to_string(),
        Value::Char(c) => match c {
            '\\' => "'\\\\'".to_string(),
            '\'' => "'\\''".to_string(),
            c if c.is_control() => format!("'\\u{{{:x}}}'", u32::from(*c)),
            c => format!("'{c}'"),
        },
        Value::Str(s) => {
            let mut out = String::from("\"");
            for c in s.as_str().chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '$' => out.push_str("\\$"),
                    c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
                    c => out.push(c),
                }
            }
            out.push('"');
            out
        }
        Value::List(items) => format!("[{}]", list(items.as_slice())?),
        Value::Map(m) => {
            let parts: Option<Vec<String>> = m
                .entries()
                .map(|(k, v)| Some(format!("{}: {}", literal(k)?, literal(v)?)))
                .collect();
            let parts = parts?;
            if parts.is_empty() {
                "map {}".to_string()
            } else {
                format!("map {{ {} }}", parts.join(", "))
            }
        }
        Value::Option(o) => match o.get() {
            Some(x) => format!("Some({})", literal(x)?),
            None => "None".to_string(),
        },
        Value::Result(r) => match r.get() {
            Ok(x) => format!("Ok({})", literal(x)?),
            Err(e) => format!("Err({})", literal(e)?),
        },
        Value::Tuple(st) if st.values().len() == 1 => format!("({},)", literal(&st.values()[0])?),
        Value::Tuple(st) => format!("({})", list(st.values())?),
        Value::Struct(st) if st.shape().is_tuple() => {
            format!("{}({})", st.ty(), list(st.values())?)
        }
        Value::Struct(st) => {
            let parts: Option<Vec<String>> = st
                .fields()
                .map(|(n, x)| Some(format!("{n}: {}", literal(x)?)))
                .collect();
            let parts = parts?;
            if parts.is_empty() {
                format!("{} {{}}", st.ty())
            } else {
                format!("{} {{ {} }}", st.ty(), parts.join(", "))
            }
        }
        Value::Enum(e) => {
            let head = format!("{}::{}", e.ty(), e.variant());
            match e.field_names() {
                Some(names) => {
                    let parts: Option<Vec<String>> = names
                        .iter()
                        .zip(e.args())
                        .map(|(n, x)| Some(format!("{n}: {}", literal(x)?)))
                        .collect();
                    format!("{head} {{ {} }}", parts?.join(", "))
                }
                None if e.args().is_empty() => head,
                None => format!("{head}({})", list(e.args())?),
            }
        }
        _ => return None,
    })
}

/// The content of `schema/vN.schema.yomi` for the root package of the current scripts and the variables `registry`
/// declares (`N` is [`Program::schema_version`]). The variables and types of the other packages
/// ([`Program::package_schema_versions`]) are left out: each package freezes its own. When the root package is a
/// library ([`CompileOptions::root_package`](crate::CompileOptions::root_package)), only the names under it are written,
/// so that the file can be read when another program depends on the library.
pub fn frozen_schema(program: &Program, registry: &Registry) -> String {
    let packages: Vec<String> = program
        .package_migrate
        .iter()
        .map(|p| p.name.clone())
        .collect();
    let root = |name: &str| {
        crate::base::ident::split_package(name, &packages)
            .0
            .is_empty()
            && program
                .library
                .as_deref()
                .is_none_or(|lib| crate::base::ident::under_package(name, lib))
    };
    let mut types = program_types(program, true);
    types.retain(|(n, _)| root(n));
    let mut vars = program_vars(program, registry);
    vars.retain(|v| root(&v.name));
    render(program.schema_version(), &types, &vars)
}

/// Why the schema could not be taken out of a save.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtractError {
    /// Neither a save nor persistent data was given.
    NothingGiven,
    /// The bytes cannot be read (bad magic, old format version, bad checksum, ...).
    Load(LoadError),
    /// The save and the persistent data have different schema versions.
    VersionsDiffer {
        /// The schema version of the save.
        save: u32,
        /// The schema version of the persistent data.
        persistent: u32,
    },
}

impl core::fmt::Display for ExtractError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ExtractError::NothingGiven => f.write_str("nothing_given"),
            ExtractError::Load(e) => write!(f, "load ({e})"),
            ExtractError::VersionsDiffer { save, persistent } => {
                write!(f, "versions_differ (save {save}, persistent {persistent})")
            }
        }
    }
}

impl core::error::Error for ExtractError {}

/// Rebuilds the content of a frozen schema file from the schema embedded in a save and/or persistent data. The version in
/// the header is the schema version of the save.
pub fn extract_schema(
    save: Option<&[u8]>,
    persistent: Option<&[u8]>,
) -> Result<String, ExtractError> {
    let s = save
        .map(save::embedded_schema)
        .transpose()
        .map_err(ExtractError::Load)?;
    let p = persistent
        .map(persistent::embedded_schema)
        .transpose()
        .map_err(ExtractError::Load)?;
    let (version, mut types, mut vars) = match (&s, &p) {
        (None, None) => return Err(ExtractError::NothingGiven),
        (Some(s), Some(p)) if s.version != p.version => {
            return Err(ExtractError::VersionsDiffer {
                save: s.version,
                persistent: p.version,
            });
        }
        (Some(s), _) => (s.version, Vec::new(), Vec::new()),
        (None, Some(p)) => (p.version, Vec::new(), Vec::new()),
    };
    for (e, is_persistent) in [(&s, false), (&p, true)] {
        let Some(e) = e else { continue };
        for t in &e.types {
            if !types.contains(t) {
                types.push(t.clone());
            }
        }
        vars.extend(e.var_types.iter().map(|(name, ty)| Var {
            name: name.clone(),
            persistent: is_persistent,
            ty: ty.clone(),
        }));
    }
    Ok(render(version, &types, &vars))
}

/// Writes the type with the names of its declared types prefixed by `v<version>::`.
fn prefixed(ty: &str, version: u32, decls: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if decls.iter().any(|(n, _)| n == token) {
            out.push_str(&format!("v{version}::"));
        }
        out.push_str(token);
        token.clear();
    };
    for c in ty.chars() {
        if c.is_alphanumeric() || c == '_' || c == '.' || c == ':' {
            token.push(c);
        } else {
            flush(&mut token, &mut out);
            out.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

/// Whether the type text `ty` names the type `name`.
fn mentions(ty: &str, name: &str) -> bool {
    ty.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
        .any(|token| token == name)
}

/// The parts of `text` separated by `,` outside brackets.
fn top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0);
    for (i, c) in text.char_indices() {
        match c {
            '<' | '(' | '{' | '[' => depth += 1,
            '>' | ')' | '}' | ']' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = text[start..].trim();
    if !last.is_empty() {
        parts.push(last);
    }
    parts
}

/// The members of a declaration written as [`TypeDecl::signature`] writes it: whether it is a `struct`, and the name
/// and the rest (the type of a field, the arguments of a variant) of each.
fn members(signature: &str) -> (bool, Vec<(&str, &str)>) {
    let is_struct = signature.starts_with("struct");
    let body = signature
        .split_once('{')
        .and_then(|(_, r)| r.rsplit_once('}'))
        .map_or("", |(b, _)| b);
    let items = top_level(body).into_iter().map(|item| {
        let end = item
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(item.len());
        (&item[..end], item[end..].trim_start_matches(':').trim())
    });
    (is_struct, items.collect())
}

/// How a declaration of a frozen schema differs from the current one.
#[derive(Default)]
struct TypeChange {
    /// A load cannot fit the saved values to the current declaration.
    unfit: bool,
    /// The removed fields are the only reason.
    only_removed: bool,
    removed: Vec<String>,
    /// A removed member and an added one of the same type (a variant when the flag is set).
    renames: Vec<(String, String, bool)>,
}

/// Compares the frozen declaration `old` (as [`TypeDecl::signature`] writes it) with the current `new`.
fn type_change(old: &str, new: &TypeDecl) -> TypeChange {
    let new_sig = new.signature();
    let (old_struct, old_members) = members(old);
    let (new_struct, new_members) = members(&new_sig);
    let head = |s: &str| s.split_once('{').map_or("", |(h, _)| h).trim().to_string();
    if old_struct != new_struct || head(old) != head(&new_sig) {
        return TypeChange {
            unfit: true,
            ..TypeChange::default()
        };
    }
    let was = |n: &str, o: &str| {
        n == o
            || if old_struct {
                new.field_aliases(n).contains(&o)
            } else {
                new.variant_aliases(n).contains(&o)
            }
    };
    let mut change = TypeChange::default();
    let mut retyped = false;
    for (o, rest) in &old_members {
        match new_members.iter().find(|(n, _)| was(n, o)) {
            Some((_, new_rest)) => retyped |= new_rest != rest,
            None => change.removed.push(o.to_string()),
        }
    }
    let added: Vec<&(&str, &str)> = new_members
        .iter()
        .filter(|(n, _)| !old_members.iter().any(|(o, _)| was(n, o)))
        .collect();
    // An added variant, and an added field with a default value, are fitted
    let needs_value = old_struct && added.iter().any(|(n, _)| new.field_default(n).is_none());
    for o in &change.removed {
        let rest = old_members.iter().find(|(n, _)| n == o).map(|(_, r)| *r);
        for (n, new_rest) in &added {
            if Some(*new_rest) == rest {
                change.renames.push((o.clone(), n.to_string(), !old_struct));
            }
        }
    }
    change.unfit = retyped || needs_value || !change.removed.is_empty();
    change.only_removed = old_struct && !retyped && !needs_value && !change.removed.is_empty();
    change
}

/// The `migrate` block that `yomi migrate-init` makes from the latest frozen schema (`frozen`, the content of
/// `schema/v<version>.yomi`) and the current scripts: every line inside is a comment (candidates for `rename` and
/// `convert`). `None` if the variables did not change. If the frozen schema cannot be read, its diagnostics.
pub fn migrate_template(
    program: &Program,
    registry: &Registry,
    frozen: &str,
    version: u32,
) -> Result<Option<String>, Vec<Diagnostic>> {
    let module = format!("schema/v{version}");
    let (ast, diags) = parse_schema_file(frozen, &module, &format!("{module}.yomi"));
    if diags.iter().any(|d| d.severity == Severity::Error) {
        return Err(diags);
    }
    let mut old_types: Vec<(String, String)> = Vec::new();
    let mut old_vars: Vec<Var> = Vec::new();
    for m in &ast.modules {
        for t in &m.types {
            old_types.push((
                crate::base::ident::join(&m.path, &t.name),
                crate::compile::signature_of(t),
            ));
        }
        for v in &m.vars {
            old_vars.push(Var {
                name: crate::base::ident::join(&m.path, &v.name),
                persistent: v.persistent,
                ty: crate::syntax::canon::ty(&v.ty),
            });
        }
    }
    let new_types = program_types(program, false);
    let new_vars = program_vars(program, registry);
    let old_x = Expander::new(&old_types);
    let new_x = Expander::new(&new_types);
    let mut lines: Vec<String> = Vec::new();
    let removed: Vec<&Var> = old_vars
        .iter()
        .filter(|o| !new_vars.iter().any(|n| n.name == o.name))
        .collect();
    let added: Vec<&Var> = new_vars
        .iter()
        .filter(|n| !old_vars.iter().any(|o| o.name == n.name))
        .collect();
    for r in &removed {
        for a in &added {
            if r.persistent == a.persistent && old_x.expand(&r.ty) == new_x.expand(&a.ty) {
                lines.push(format!("// rename v{version}::{} -> {}", r.name, a.name));
            }
        }
    }
    // The types whose values a load cannot fit to the current declaration, and the types that hold them
    let mut unfit: Vec<&str> = Vec::new();
    let mut type_differs = old_types.len() != new_types.len();
    for (name, old) in &old_types {
        let known = |n: &str| old_types.iter().any(|(o, _)| o == n);
        let Some(new) =
            crate::value::current_type(&program.types, (name, false), || old.clone(), known)
        else {
            type_differs = true;
            continue;
        };
        if new.signature() == *old {
            continue;
        }
        type_differs = true;
        let change = type_change(old, new);
        if !change.unfit {
            continue;
        }
        unfit.push(name);
        let (from, to) = (format!("v{version}::{name}"), &new.name);
        for (o, n, variant) in &change.renames {
            let sep = if *variant { "::" } else { "." };
            lines.push(format!("// rename {from}{sep}{o} -> {to}{sep}{n}"));
        }
        if change.only_removed {
            for f in &change.removed {
                lines.push(format!("// drop {from}.{f}"));
            }
        } else {
            lines.push(format!("// convert type {from} -> {to} = |v| v"));
        }
    }
    loop {
        let before = unfit.len();
        for (name, sig) in &old_types {
            if !unfit.contains(&&**name) && unfit.iter().any(|u| mentions(sig, u)) {
                unfit.push(name);
            }
        }
        if unfit.len() == before {
            break;
        }
    }
    for o in &old_vars {
        let Some(n) = new_vars.iter().find(|n| n.name == o.name) else {
            continue;
        };
        // A declaration changed in a way a load fits (a field with a default value added) needs no line
        let changed = o.ty != n.ty || unfit.iter().any(|u| mentions(&o.ty, u));
        if o.persistent == n.persistent && changed && old_x.expand(&o.ty) != new_x.expand(&n.ty) {
            lines.push(format!(
                "// convert v{version}::{}: {} -> {} = |v| v",
                o.name,
                prefixed(&o.ty, version, &old_types),
                n.ty
            ));
        }
    }
    let differs = !removed.is_empty() || !added.is_empty() || !lines.is_empty() || type_differs;
    if !differs {
        return Ok(None);
    }
    let mut out = format!("migrate {} {{\n", version + 1);
    for l in lines {
        out.push_str(&format!("    {l}\n"));
    }
    out.push_str("}\n");
    Ok(Some(out))
}
