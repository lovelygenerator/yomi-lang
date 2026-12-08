//! Writing and reading declaration files (JSON) (section 2.8 of `spec/host/02-registry.md`).
//!
//! JSON is read and written with `serde_json`. Reading has limits on the size of the input ([`MAX_DECLS_BYTES`]) and the
//! nesting depth ([`MAX_JSON_DEPTH`]), and does not panic on broken or huge input.

mod convert;
mod export;
mod json;
mod ty;

use convert::*;
use json::*;
use ty::*;

use std::collections::HashMap;
use std::sync::Arc;

use crate::host::package::{CommandError, Env, PackageEntry};
use crate::host::registry::{CommandKind, Kind, NativeKind, Registry, RegistryError, Sugar};
use crate::value::{Identity, MAX_TYPE_DEPTH, Ty, TypeDecl, TypeKind, Value, VariantDecl};

/// The `format` of a declaration file.
const FORMAT: &str = "yomi-decls";

/// The version of the declaration file format that can be read.
/// Format versions: version 2 added default values of command parameters (`params[].default`), version 3 the parameters
/// that rewrite the caller's place (`params[].mut`; a reader that did not know it would check calls with wrong types).
/// Versions 1 and 2 are also read (without those).
const VERSION: i64 = 3;

/// The maximum size of a declaration file to read (bytes).
pub const MAX_DECLS_BYTES: usize = 16 * 1024 * 1024;

/// The maximum nesting depth of JSON.
pub const MAX_JSON_DEPTH: usize = 128;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// The reason a declaration file could not be read.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclErrorKind {
    /// Cannot be read as JSON (positions are 1-based).
    Syntax {
        /// Line.
        line: u32,
        /// Column (in characters).
        col: u32,
    },
    /// The input is too large ([`MAX_DECLS_BYTES`]).
    TooLarge,
    /// The JSON nesting is too deep ([`MAX_JSON_DEPTH`]), or the nesting of a type name is too deep.
    TooDeep,
    /// Not a declaration file (the whole is not an object, or `format` is not `"yomi-decls"`).
    NotDecls,
    /// A declaration file with a version that cannot be read.
    UnsupportedVersion(i64),
    /// A required item is missing.
    MissingField,
    /// The JSON type of an item does not match.
    WrongType,
    /// A type name is invalid (an unregistered type, or an unreadable notation). The value is the string as written.
    InvalidType(String),
    /// A value is invalid (an unknown `kind`, a `default` that does not match the type, and so on).
    InvalidValue,
    /// Invalid as a registry (colliding names, errors in type declarations, and so on).
    Registry(RegistryError),
}

impl DeclErrorKind {
    /// The stable English name.
    pub fn code(&self) -> &'static str {
        match self {
            DeclErrorKind::Syntax { .. } => "syntax",
            DeclErrorKind::TooLarge => "too_large",
            DeclErrorKind::TooDeep => "too_deep",
            DeclErrorKind::NotDecls => "not_decls",
            DeclErrorKind::UnsupportedVersion(_) => "unsupported_version",
            DeclErrorKind::MissingField => "missing_field",
            DeclErrorKind::WrongType => "wrong_type",
            DeclErrorKind::InvalidType(_) => "invalid_type",
            DeclErrorKind::InvalidValue => "invalid_value",
            DeclErrorKind::Registry(_) => "registry",
        }
    }
}

/// The error when a declaration file could not be read. Has no message text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclError {
    /// Kind.
    pub kind: DeclErrorKind,
    /// Where the problem is (in the form `commands[3].params[0].type`; empty for the whole).
    pub path: String,
}

impl std::fmt::Display for DeclError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.kind.code())?;
        if !self.path.is_empty() {
            write!(f, " at {}", self.path)?;
        }
        match &self.kind {
            DeclErrorKind::Syntax { line, col } => write!(f, " ({line}:{col})"),
            DeclErrorKind::UnsupportedVersion(v) => write!(f, " ({v})"),
            DeclErrorKind::InvalidType(t) => write!(f, " ({t})"),
            DeclErrorKind::Registry(e) => write!(f, " ({e})"),
            _ => Ok(()),
        }
    }
}

impl std::error::Error for DeclError {}

/// Makes a `DeclError` from the kind of error and the location (the JSON path).
fn err(kind: DeclErrorKind, path: &str) -> DeclError {
    DeclError {
        kind,
        path: path.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Values and JSON (initial values of variables)
// ---------------------------------------------------------------------------

/// Adds a key or an index to a JSON path.
fn join(path: &str, part: &str) -> String {
    if path.is_empty() {
        part.to_string()
    } else if part.starts_with('[') {
        format!("{path}{part}")
    } else {
        format!("{path}.{part}")
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// The name of a command kind in declaration files.
fn kind_name(k: CommandKind) -> &'static str {
    k.name()
}

impl Registry {
    /// Makes a registry without functions from a declaration file (JSON; the output of [`Registry::export_decls`]).
    ///
    /// The registry can only be used for compiling scripts (checking, the LSP, `assign-ids`, `yomi check`). Passing it to
    /// [`Vm::new`](crate::Vm::new) or [`Vm::load`](crate::Vm::load) is an error ([`Registry::is_decl_only`]).
    ///
    /// - `format` must be `"yomi-decls"` and `version` must be 1, 2 or 3. Unknown items are ignored.
    /// - Broken input, input that is too large ([`MAX_DECLS_BYTES`]) and nesting that is too deep ([`MAX_JSON_DEPTH`]) do
    ///   not panic; a [`DeclError`] is returned.
    pub fn from_decls(json: &str) -> Result<Registry, DeclError> {
        let root = parse_json(json)?;
        build(&root)
    }

    /// Adds to this registry the declarations of a declaration file that it does not have yet, so that scripts using the
    /// host's commands can run without the host (`spec/host/02-registry.md`, 2.8a).
    ///
    /// - Packages this registry already has are kept as they are: their commands and variables in the file are skipped.
    /// - A type, a stop command or a variable with a name this registry already has is skipped when its declaration is the
    ///   same, and is an error ([`DeclErrorKind::Registry`]) when it differs.
    /// - Added stop commands are ordinary stop commands (the host answers them). Added effect and query commands run a
    ///   stand-in function that returns the initial value of the return type (and does nothing else).
    /// - Sugar bindings in the file replace the bindings of this registry.
    ///
    /// On error the registry may be partly changed. A registry made by [`Registry::from_decls`] stays one that cannot run.
    pub fn add_decls(&mut self, json: &str) -> Result<(), DeclError> {
        let root = parse_json(json)?;
        check_header(&root)?;
        let mode = Mode {
            existing: self.packages.iter().map(|e| e.name.clone()).collect(),
            existing_stops: self.stops.iter().map(|d| d.name.clone()).collect(),
            existing_vars: self.vars.iter().map(|d| d.name.clone()).collect(),
            stand_ins: !self.decl_only,
        };
        build_packages(self, &root, &mode)?;
        let kinds = build_types(self, &root)?;
        build_commands(self, &root, &kinds, &mode)?;
        build_operators(self, &root, &kinds, &mode)?;
        build_variables(self, &root, &kinds, &mode)?;
        build_sugar(self, &root, true)
    }

    /// Reads a value of type `ty` written in JSON, in the form of the `default` of variables in declaration files
    /// (`spec/host/02-registry.md`, 2.8). Named types are looked up in this registry. The errors are those of reading
    /// declaration files, with an empty path.
    pub fn value_from_json(&self, ty: &Ty, json: &str) -> Result<Value, DeclError> {
        let j = parse_json(json)?;
        json_value(&j, ty, &self.types, "")
    }
}

impl Value {
    /// Writes the value as compact JSON, in the form [`Registry::value_from_json`] and [`crate::Program::value_from_json`]
    /// read (object keys in name order). The value carries the names of its fields and variants, so no types are needed,
    /// and reading the result with the value's type gives the same value back. Values of function types, which have no such
    /// form, are written as `null`.
    pub fn to_json(&self) -> String {
        value_json(self).to_string()
    }
}

impl crate::Program {
    /// [`Registry::value_from_json`] with the types of this program: those of the registry it was compiled with and those
    /// declared in the scripts (`main::Button`). For reading values for [`crate::Vm::start_label`] and
    /// [`crate::Vm::call_fn`] from outside.
    pub fn value_from_json(&self, ty: &Ty, json: &str) -> Result<Value, DeclError> {
        let j = parse_json(json)?;
        json_value(&j, ty, &self.types, "")
    }
}

/// How the `build_*` functions add to a registry.
#[derive(Default)]
struct Mode {
    /// The packages the registry had before (their declarations in the file are skipped).
    existing: std::collections::HashSet<String>,
    /// The stop commands and variables the registry had before (the same declarations in the file are skipped).
    existing_stops: std::collections::HashSet<String>,
    existing_vars: std::collections::HashSet<String>,
    /// Whether effect and query commands get stand-in functions (otherwise functions that fail: the registry cannot run).
    stand_ins: bool,
}

// ---------------------------------------------------------------------------
// Reading (from the JSON tree to a registry)
// ---------------------------------------------------------------------------

/// Turns a registry error into a declaration file error with a location.
fn reg_err(e: RegistryError, path: &str) -> DeclError {
    err(DeclErrorKind::Registry(e), path)
}

/// Makes the path of an array item (`array[i]`).
fn item_path(array: &str, i: usize) -> String {
    format!("{array}[{i}]")
}

/// The function of a command that cannot run (a registry made from a declaration file).
fn no_function() -> crate::host::registry::NativeFn {
    Arc::new(|_env: Env<'_>, _args: &[Value]| {
        Err(CommandError::with_code("core.decl_only_function", []))
    })
}

/// The stand-in function of a declared command added by [`Registry::add_decls`]: returns `value` (and leaves the places it
/// is given with `&mut` as they are).
fn stand_in(value: Value, muts: Vec<bool>) -> crate::host::registry::NativeFn {
    Arc::new(move |_env: Env<'_>, args: &[Value]| {
        if !muts.contains(&true) {
            return Ok(value.clone());
        }
        let mut all = vec![value.clone()];
        all.extend(
            args.iter()
                .zip(&muts)
                .filter(|(_, m)| **m)
                .map(|(a, _)| a.clone()),
        );
        Ok(Value::List(all.into()))
    })
}

/// Builds a registry from the JSON tree. Types are registered before commands and variables (which use them), and aliases
/// after commands.
fn build(root: &Json) -> JResult<Registry> {
    check_header(root)?;
    let mut reg = Registry::new();
    reg.decl_only = true;
    let mode = Mode::default();
    build_packages(&mut reg, root, &mode)?;
    let kinds = build_types(&mut reg, root)?;
    build_commands(&mut reg, root, &kinds, &mode)?;
    build_operators(&mut reg, root, &kinds, &mode)?;
    build_variables(&mut reg, root, &kinds, &mode)?;
    build_sugar(&mut reg, root, false)?;
    Ok(reg)
}

/// Checks the format and version of the declaration file.
fn check_header(root: &Json) -> JResult<()> {
    if !matches!(root, Json::Object(_)) {
        return Err(err(DeclErrorKind::NotDecls, ""));
    }
    match root.get("format") {
        Some(Json::String(f)) if f == FORMAT => {}
        _ => return Err(err(DeclErrorKind::NotDecls, "format")),
    }
    match root.get("version") {
        Some(Json::Number(n)) => match n.as_i64() {
            Some(1..=VERSION) => {}
            Some(other) => return Err(err(DeclErrorKind::UnsupportedVersion(other), "version")),
            None => return Err(err(DeclErrorKind::WrongType, "version")),
        },
        Some(_) => return Err(err(DeclErrorKind::WrongType, "version")),
        None => return Err(err(DeclErrorKind::MissingField, "version")),
    }
    Ok(())
}

/// Packages.
fn build_packages(reg: &mut Registry, root: &Json, mode: &Mode) -> JResult<()> {
    for (i, p) in opt_arr(root, "packages", "")?.iter().enumerate() {
        let path = item_path("packages", i);
        let name = want_str(p, "name", &path)?;
        if mode.existing.contains(name) {
            continue;
        }
        if reg.packages.iter().any(|e| e.name == name) {
            return Err(reg_err(RegistryError::DuplicatePackage(name.into()), &path));
        }
        let version = match p.get("version") {
            Some(Json::Number(n)) => n
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| err(DeclErrorKind::InvalidValue, &join(&path, "version")))?,
            Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&path, "version"))),
            None => 1,
        };
        let mut depends = Vec::new();
        for (k, d) in opt_arr(p, "depends", &path)?.iter().enumerate() {
            match d {
                Json::String(t) => depends.push(t.clone()),
                _ => {
                    return Err(err(
                        DeclErrorKind::WrongType,
                        &join(&join(&path, "depends"), &format!("[{k}]")),
                    ));
                }
            }
        }
        let std = match p.get("std") {
            Some(Json::Bool(b)) => *b,
            Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&path, "std"))),
            None => false,
        };
        let namespace = match p.get("namespace") {
            Some(Json::String(ns)) if std && ns != "std" => {
                return Err(err(DeclErrorKind::WrongType, &join(&path, "namespace")));
            }
            Some(Json::String(ns)) => Some(ns.clone()),
            Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&path, "namespace"))),
            None => std.then(|| "std".to_string()),
        };
        let mut entry = PackageEntry::decl_only(name, version, depends, namespace);
        entry.source = opt_str(p, "source", &path)?.map(str::to_string);
        reg.packages.push(entry);
    }
    Ok(())
}

/// Types. Sorted so that used types are registered first. Returns a table from type name to whether it is a struct
/// (false means enum).
fn build_types(reg: &mut Registry, root: &Json) -> JResult<HashMap<String, bool>> {
    let types_json = opt_arr(root, "types", "")?;
    let mut kinds: HashMap<String, bool> = HashMap::new();
    let before: Vec<TypeDecl> = reg.types.clone();
    for (i, t) in types_json.iter().enumerate() {
        let path = item_path("types", i);
        let name = want_str(t, "name", &path)?;
        let is_struct = match want_str(t, "kind", &path)? {
            "struct" => true,
            "enum" => false,
            _ => return Err(err(DeclErrorKind::InvalidValue, &join(&path, "kind"))),
        };
        if kinds.insert(name.to_string(), is_struct).is_some() {
            return Err(reg_err(RegistryError::DuplicateType(name.into()), &path));
        }
    }
    for t in &before {
        kinds
            .entry(t.name.clone())
            .or_insert(matches!(t.kind, TypeKind::Struct { .. }));
    }
    let mut parsed: Vec<(usize, TypeDecl)> = Vec::new();
    for (i, t) in types_json.iter().enumerate() {
        let path = item_path("types", i);
        let name = want_str(t, "name", &path)?.to_string();
        let kind = if kinds[&name] {
            let mut fields = Vec::new();
            for (k, f) in opt_arr(t, "fields", &path)?.iter().enumerate() {
                let fp = format!("{path}.fields[{k}]");
                let fname = want_str(f, "name", &fp)?.to_string();
                let ty = parse_ty(want_str(f, "type", &fp)?, &kinds, &join(&fp, "type"))?;
                fields.push((fname, ty));
            }
            TypeKind::Struct { fields }
        } else {
            let mut variants = Vec::new();
            for (k, v) in opt_arr(t, "variants", &path)?.iter().enumerate() {
                let vp = format!("{path}.variants[{k}]");
                let vname = want_str(v, "name", &vp)?.to_string();
                let mut args = Vec::new();
                for (m, a) in opt_arr(v, "fields", &vp)?.iter().enumerate() {
                    let ap = format!("{vp}.fields[{m}]");
                    args.push(parse_ty(
                        want_str(a, "type", &ap)?,
                        &kinds,
                        &join(&ap, "type"),
                    )?);
                }
                variants.push(VariantDecl { name: vname, args });
            }
            TypeKind::Enum { variants }
        };
        parsed.push((
            i,
            TypeDecl {
                name,
                params: Vec::new(),
                kind,
            },
        ));
    }
    // In dependency order (used types first)
    let index_of: HashMap<&str, usize> = parsed
        .iter()
        .enumerate()
        .map(|(k, (_, d))| (d.name.as_str(), k))
        .collect();
    let mut waiting: Vec<usize> = vec![0; parsed.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); parsed.len()];
    for (k, (_, d)) in parsed.iter().enumerate() {
        let mut used: Vec<&str> = d.used_types();
        used.sort_unstable();
        used.dedup();
        for u in used {
            if let Some(&j) = index_of.get(u)
                && j != k
            {
                waiting[k] += 1;
                dependents[j].push(k);
            }
        }
    }
    let mut ready: Vec<usize> = (0..parsed.len()).filter(|&k| waiting[k] == 0).collect();
    ready.reverse();
    let mut done = vec![false; parsed.len()];
    while let Some(k) = ready.pop() {
        done[k] = true;
        let (orig, decl) = &parsed[k];
        let path = item_path("types", *orig);
        match before.iter().find(|t| t.name == decl.name) {
            Some(same) if same == decl => {}
            Some(_) => {
                return Err(reg_err(
                    RegistryError::DuplicateType(decl.name.clone()),
                    &path,
                ));
            }
            None => {
                reg.add_type(None, decl.clone())
                    .map_err(|e| reg_err(e, &path))?;
                let doc = opt_str(&types_json[*orig], "doc", &path)?;
                if let Some(d) = doc {
                    let last = reg.type_docs.len() - 1;
                    reg.type_docs[last] = Some(d.to_string());
                }
            }
        }
        for &m in dependents[k].iter().rev() {
            waiting[m] -= 1;
            if waiting[m] == 0 {
                ready.push(m);
            }
        }
    }
    if let Some(k) = done.iter().position(|d| !d) {
        // Types that use each other (including themselves)
        let (orig, decl) = &parsed[k];
        return Err(reg_err(
            RegistryError::RecursiveType(decl.name.clone()),
            &item_path("types", *orig),
        ));
    }
    Ok(kinds)
}

/// Commands and their aliases.
/// Reads the operators of host types (`operators`).
fn build_operators(
    reg: &mut Registry,
    root: &Json,
    kinds: &HashMap<String, bool>,
    mode: &Mode,
) -> JResult<()> {
    for (i, o) in opt_arr(root, "operators", "")?.iter().enumerate() {
        let path = item_path("operators", i);
        let package = want_str(o, "package", &path)?;
        if mode.existing.contains(package) {
            continue;
        }
        let op = match want_str(o, "op", &path)? {
            "add" => "add",
            "sub" => "sub",
            "mul" => "mul",
            "div" => "div",
            "rem" => "rem",
            "bitand" => "bitand",
            "bitor" => "bitor",
            "bitxor" => "bitxor",
            "shl" => "shl",
            "shr" => "shr",
            "neg" => "neg",
            "pos" => "pos",
            "not" => "not",
            _ => return Err(err(DeclErrorKind::InvalidValue, &join(&path, "op"))),
        };
        let mut args = vec![parse_ty(
            want_str(o, "lhs", &path)?,
            kinds,
            &join(&path, "lhs"),
        )?];
        if let Some(r) = opt_str(o, "rhs", &path)? {
            args.push(parse_ty(r, kinds, &join(&path, "rhs"))?);
        }
        let ret = parse_ty(
            want_str(o, "returns", &path)?,
            kinds,
            &join(&path, "returns"),
        )?;
        let Some(index) = reg.packages.iter().position(|e| e.name == package) else {
            return Err(reg_err(RegistryError::InvalidName(package.into()), &path));
        };
        let func = if mode.stand_ins {
            stand_in(ret.default_in(&reg.types), Vec::new())
        } else {
            no_function()
        };
        let native = reg
            .add_operator(index, op, false, args, ret, func)
            .map_err(|e| reg_err(e, &path))?;
        if let Some(d) = opt_str(o, "doc", &path)? {
            reg.doc(&native, d).map_err(|e| reg_err(e, &path))?;
        }
    }
    Ok(())
}

fn build_commands(
    reg: &mut Registry,
    root: &Json,
    kinds: &HashMap<String, bool>,
    mode: &Mode,
) -> JResult<()> {
    let mut alias_list: Vec<(String, String, String)> = Vec::new();
    for (i, c) in opt_arr(root, "commands", "")?.iter().enumerate() {
        let path = item_path("commands", i);
        let name = want_str(c, "name", &path)?;
        let kind = match want_str(c, "kind", &path)? {
            "effect" => CommandKind::Effect,
            "query" => CommandKind::Query,
            "stop" => CommandKind::Stop,
            _ => return Err(err(DeclErrorKind::InvalidValue, &join(&path, "kind"))),
        };
        let package = opt_str(c, "package", &path)?;
        if package.is_some_and(|p| mode.existing.contains(p)) {
            continue;
        }
        let mut args: Vec<Ty> = Vec::new();
        let mut params: Vec<Option<String>> = Vec::new();
        let mut defaults: Vec<Option<Value>> = Vec::new();
        let mut muts: Vec<bool> = Vec::new();
        let mut allowed: Vec<(String, Vec<String>, String, &Json)> = Vec::new();
        let mut keyed: Vec<(String, &Json, String)> = Vec::new();
        for (k, p) in opt_arr(c, "params", &path)?.iter().enumerate() {
            let pp = format!("{path}.params[{k}]");
            let ty = parse_ty(want_str(p, "type", &pp)?, kinds, &join(&pp, "type"))?;
            let default = match p.get("default") {
                Some(Json::Null) | None => None,
                Some(d) => Some(json_value(d, &ty, &reg.types, &join(&pp, "default"))?),
            };
            let rewrites = match p.get("mut") {
                None | Some(Json::Bool(false)) => false,
                Some(Json::Bool(true)) if default.is_none() && kind != CommandKind::Stop => true,
                Some(Json::Bool(true)) => {
                    return Err(err(DeclErrorKind::InvalidValue, &join(&pp, "mut")));
                }
                Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&pp, "mut"))),
            };
            muts.push(rewrites);
            args.push(ty);
            let pname = opt_str(p, "name", &pp)?.map(str::to_string);
            if let Some(values) = p.get("allowed") {
                let at = join(&pp, "allowed");
                let Json::Array(items) = values else {
                    return Err(err(DeclErrorKind::WrongType, &at));
                };
                let mut list = Vec::new();
                for item in items {
                    let Json::String(v) = item else {
                        return Err(err(DeclErrorKind::WrongType, &at));
                    };
                    list.push(v.clone());
                }
                let Some(n) = &pname else {
                    return Err(err(DeclErrorKind::InvalidValue, &at));
                };
                allowed.push((n.clone(), list, at, p));
            }
            if let Some(marked) = p.get("allowed_keys") {
                let at = join(&pp, "allowed_keys");
                let Some(n) = &pname else {
                    return Err(err(DeclErrorKind::InvalidValue, &at));
                };
                keyed.push((n.clone(), marked, at));
            }
            params.push(pname);
            defaults.push(default);
        }
        // Parameters with default values have names and come last
        if defaults
            .iter()
            .zip(&params)
            .any(|(d, n)| d.is_some() && n.is_none())
            || defaults
                .windows(2)
                .any(|w| w[0].is_some() && w[1].is_none())
        {
            return Err(err(DeclErrorKind::InvalidValue, &join(&path, "params")));
        }
        let ret = match opt_str(c, "returns", &path)? {
            None | Some("()") => Ty::Unit,
            Some(t) => parse_ty(t, kinds, &join(&path, "returns"))?,
        };
        if kind == CommandKind::Stop
            && mode.existing_stops.contains(name)
            && let Some(id) = reg.command_id(name)
        {
            let have = reg.command(id);
            if have.name == name && have.args == args && have.ret == ret {
                continue;
            }
            return Err(reg_err(RegistryError::DuplicateCommand(name.into()), &path));
        }
        match kind {
            CommandKind::Stop => {
                reg.add_stop(name, args, ret, package, None, None)
                    .map_err(|e| reg_err(e, &path))?;
                let last = reg.stops.len() - 1;
                reg.stops[last].params = params;
                reg.stops[last].defaults = defaults;
                reg.stops[last].doc = opt_str(c, "doc", &path)?.map(str::to_string);
            }
            _ => {
                let Some(package) = package else {
                    return Err(err(DeclErrorKind::MissingField, &join(&path, "package")));
                };
                let Some(index) = reg.packages.iter().position(|e| e.name == package) else {
                    return Err(reg_err(RegistryError::InvalidName(name.into()), &path));
                };
                let native_kind = if kind == CommandKind::Effect {
                    NativeKind::Effect
                } else {
                    NativeKind::Query
                };
                let func = if mode.stand_ins {
                    stand_in(ret.default_in(&reg.types), muts.clone())
                } else {
                    no_function()
                };
                reg.add_native(index, name, native_kind, (args, muts), ret, func)
                    .map_err(|e| reg_err(e, &path))?;
                let last = reg.natives.len() - 1;
                reg.natives[last].params = params;
                reg.natives[last].defaults = defaults;
                reg.natives[last].doc = opt_str(c, "doc", &path)?.map(str::to_string);
                match c.get("infix") {
                    None | Some(Json::Bool(false)) => {}
                    Some(Json::Bool(true)) => reg
                        .infix(name)
                        .map_err(|e| reg_err(e, &join(&path, "infix")))?,
                    Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&path, "infix"))),
                }
                match c.get("internal") {
                    None | Some(Json::Bool(false)) => {}
                    Some(Json::Bool(true)) => reg
                        .internal(name)
                        .map_err(|e| reg_err(e, &join(&path, "internal")))?,
                    Some(_) => {
                        return Err(err(DeclErrorKind::WrongType, &join(&path, "internal")));
                    }
                }
            }
        }
        for (param, values, at, p) in &allowed {
            let values: Vec<&str> = values.iter().map(String::as_str).collect();
            reg.allowed_values(name, param)
                .and_then(|()| reg.allow_values(name, param, &values))
                .map_err(|e| reg_err(e, at))?;
            let docs_at = at.replace(".allowed", ".allowed_docs");
            for (value, doc) in docs_of(p.get("allowed_docs"), &docs_at)? {
                reg.value_doc(name, param, value, doc)
                    .map_err(|e| reg_err(e, &join(&docs_at, value)))?;
            }
        }
        for (param, marked, at) in &keyed {
            let by = want_str(marked, "by", at)?;
            reg.allowed_keys(name, param, by)
                .map_err(|e| reg_err(e, &join(at, "by")))?;
            let keys_at = join(at, "keys");
            let keys = match marked.get("keys") {
                None => continue,
                Some(Json::Object(m)) => m,
                Some(_) => return Err(err(DeclErrorKind::WrongType, &keys_at)),
            };
            for (value, list) in keys {
                let item_at = join(&keys_at, value);
                let Json::Array(items) = list else {
                    return Err(err(DeclErrorKind::WrongType, &item_at));
                };
                let mut ks: Vec<&str> = Vec::new();
                for k in items {
                    let Json::String(k) = k else {
                        return Err(err(DeclErrorKind::WrongType, &item_at));
                    };
                    ks.push(k);
                }
                reg.allow_keys(name, param, value, &ks)
                    .map_err(|e| reg_err(e, &item_at))?;
            }
            let docs_at = join(at, "docs");
            let docs = match marked.get("docs") {
                None => continue,
                Some(Json::Object(m)) => m,
                Some(_) => return Err(err(DeclErrorKind::WrongType, &docs_at)),
            };
            for (value, per_key) in docs {
                let value_at = join(&docs_at, value);
                for (key, doc) in docs_of(Some(per_key), &value_at)? {
                    reg.key_doc(name, param, value, key, doc)
                        .map_err(|e| reg_err(e, &join(&value_at, key)))?;
                }
            }
        }
        for (k, a) in opt_arr(c, "aliases", &path)?.iter().enumerate() {
            match a {
                Json::String(old) => alias_list.push((
                    old.clone(),
                    name.to_string(),
                    format!("{path}.aliases[{k}]"),
                )),
                _ => {
                    return Err(err(
                        DeclErrorKind::WrongType,
                        &format!("{path}.aliases[{k}]"),
                    ));
                }
            }
        }
    }
    for (old, target, path) in alias_list {
        reg.alias(&old, &target).map_err(|e| reg_err(e, &path))?;
    }
    Ok(())
}

/// Variables declared by the host.
fn build_variables(
    reg: &mut Registry,
    root: &Json,
    kinds: &HashMap<String, bool>,
    mode: &Mode,
) -> JResult<()> {
    for (i, v) in opt_arr(root, "variables", "")?.iter().enumerate() {
        let path = item_path("variables", i);
        let name = want_str(v, "name", &path)?;
        let ty = parse_ty(want_str(v, "type", &path)?, kinds, &join(&path, "type"))?;
        let kind = match want_str(v, "kind", &path)? {
            "save" => Kind::Save,
            "persistent" => Kind::Persistent,
            _ => return Err(err(DeclErrorKind::InvalidValue, &join(&path, "kind"))),
        };
        if name
            .split_once(crate::base::ident::PATH_SEP)
            .is_some_and(|(p, _)| mode.existing.contains(p))
        {
            continue;
        }
        if mode.existing_vars.contains(name)
            && let Some(have) = reg.vars.iter().find(|d| d.name == name)
        {
            if have.ty == ty && have.kind == kind {
                continue;
            }
            return Err(reg_err(RegistryError::DuplicateCommand(name.into()), &path));
        }
        let init = match v.get("default") {
            Some(d) => json_value(d, &ty, &reg.types, &join(&path, "default"))?,
            None => return Err(err(DeclErrorKind::MissingField, &join(&path, "default"))),
        };
        let read_only = match v.get("read_only") {
            Some(Json::Bool(b)) => *b,
            Some(Json::Null) | None => false,
            Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&path, "read_only"))),
        };
        let index = reg
            .add_var(None, name, ty, kind, init)
            .map_err(|e| reg_err(e, &path))?;
        reg.vars[index].read_only = read_only;
        reg.vars[index].doc = opt_str(v, "doc", &path)?.map(str::to_string);
    }
    Ok(())
}

/// Sugar bindings.
/// Sugar bindings. With `replace`, a binding in the file replaces the registry's one.
fn build_sugar(reg: &mut Registry, root: &Json, replace: bool) -> JResult<()> {
    if let Some(sugar) = root.get("sugar") {
        if !matches!(sugar, Json::Object(_)) {
            return Err(err(DeclErrorKind::WrongType, "sugar"));
        }
        for kind in [Sugar::Plain, Sugar::Quote, Sugar::Choice] {
            let path = join("sugar", kind.name());
            if replace && sugar.get(kind.name()).is_some() {
                reg.unbind(kind);
            }
            match sugar.get(kind.name()) {
                None => {}
                Some(Json::Null) => reg.ignore(kind).map_err(|e| reg_err(e, &path))?,
                Some(Json::String(command)) => {
                    reg.bind(kind, command).map_err(|e| reg_err(e, &path))?
                }
                Some(_) => return Err(err(DeclErrorKind::WrongType, &path)),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

/// The pairs of an object of descriptions (`{ name: doc }`; none when absent).
fn docs_of<'a>(docs: Option<&'a Json>, at: &str) -> JResult<Vec<(&'a str, &'a str)>> {
    let Some(docs) = docs else {
        return Ok(Vec::new());
    };
    let Json::Object(m) = docs else {
        return Err(err(DeclErrorKind::WrongType, at));
    };
    m.iter()
        .map(|(k, v)| match v {
            Json::String(d) => Ok((k.as_str(), d.as_str())),
            _ => Err(err(DeclErrorKind::WrongType, &join(at, k))),
        })
        .collect()
}
