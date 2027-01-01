//! Writing and reading declaration files (JSON) (section 2.8 of `spec/host/02-registry.md`).
//!
//! JSON is read and written with `serde_json`. Reading has limits on the size of the input ([`MAX_DECLS_BYTES`]) and the
//! nesting depth ([`MAX_JSON_DEPTH`]), and does not panic on broken or huge input.

use crate::prelude::*;

mod convert;
mod export;
mod json;
mod ty;

use convert::*;
use json::*;
use ty::*;

use crate::base::hash::HashMap;
use alloc::sync::Arc;

use crate::host::package::{CommandError, Env, PackageEntry};
use crate::host::registry::{CommandKind, Kind, NativeKind, Registry, RegistryError, Sugar};
use crate::value::evolution::Member;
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
    /// An `int` out of the range of its field ([`Registry::field_range`]); the path is `Type.field`.
    OutOfRange {
        /// The value written.
        value: i64,
        /// The range (written as `0..=100`).
        range: String,
    },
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
            DeclErrorKind::OutOfRange { .. } => "out_of_range",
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

impl core::fmt::Display for DeclError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.kind.code())?;
        if !self.path.is_empty() {
            write!(f, " at {}", self.path)?;
        }
        match &self.kind {
            DeclErrorKind::Syntax { line, col } => write!(f, " ({line}:{col})"),
            DeclErrorKind::UnsupportedVersion(v) => write!(f, " ({v})"),
            DeclErrorKind::InvalidType(t) => write!(f, " ({t})"),
            DeclErrorKind::Registry(e) => write!(f, " ({e})"),
            DeclErrorKind::OutOfRange { value, range } => write!(f, " ({value}, {range})"),
            _ => Ok(()),
        }
    }
}

impl core::error::Error for DeclError {}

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
    /// declaration files, with an empty path; an `int` field out of its range ([`Registry::field_range`]) is
    /// [`DeclErrorKind::OutOfRange`] with the path `Type.field`.
    pub fn value_from_json(&self, ty: &Ty, json: &str) -> Result<Value, DeclError> {
        let j = parse_json(json)?;
        let v = json_value(&j, ty, &self.types, "")?;
        match self.range_break(None, &v) {
            Some(b) => Err(err(
                DeclErrorKind::OutOfRange {
                    value: b.value,
                    range: b.range.to_string(),
                },
                &b.place,
            )),
            None => Ok(v),
        }
    }
}

impl Registry {
    /// Checks the ranges of a value that goes into scripts ([`Registry::returns_range`] of `command` when given, and
    /// [`Registry::field_range`] of the `struct`s inside it): [`DeclErrorKind::OutOfRange`] with the path of the command
    /// or `Type.field`. For values read with [`crate::Program::value_from_json`], which has no registry.
    pub fn check_ranges(&self, command: Option<&str>, value: &Value) -> Result<(), DeclError> {
        let top = command.and_then(|c| {
            let id = self.command_id(c)?;
            Some((c, self.command(id).returns_range?))
        });
        match self.range_break(top, value) {
            Some(b) => Err(err(
                DeclErrorKind::OutOfRange {
                    value: b.value,
                    range: b.range.to_string(),
                },
                &b.place,
            )),
            None => Ok(()),
        }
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
    existing: crate::base::hash::HashSet<String>,
    /// The stop commands and variables the registry had before (the same declarations in the file are skipped).
    existing_stops: crate::base::hash::HashSet<String>,
    existing_vars: crate::base::hash::HashSet<String>,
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
        match p.get("modules") {
            Some(Json::Object(modules)) => {
                for (m, src) in modules {
                    let at = join(&join(&path, "modules"), m);
                    let Json::String(src) = src else {
                        return Err(err(DeclErrorKind::WrongType, &at));
                    };
                    if !m.split("::").all(crate::host::registry::is_plain_ident) {
                        return Err(err(DeclErrorKind::InvalidValue, &at));
                    }
                    entry.modules.push((m.clone(), src.clone()));
                }
            }
            Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&path, "modules"))),
            None => {}
        }
        reg.packages.push(entry);
    }
    Ok(())
}

/// Types. Sorted so that used types are registered first. Returns a table from type name to whether it is a struct
/// (false means enum).
fn build_types(reg: &mut Registry, root: &Json) -> JResult<HashMap<String, bool>> {
    let types_json = opt_arr(root, "types", "")?;
    let mut kinds: HashMap<String, bool> = HashMap::default();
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
            .entry(t.name.to_string())
            .or_insert(matches!(t.kind, TypeKind::Struct { .. }));
    }
    // Without the compiler, the types declared by packages' sources cannot be read (a declaration file cannot use them)
    #[cfg(feature = "compiler")]
    for t in reg.source_types_of(|_| true) {
        kinds.entry(t.name).or_insert(t.is_struct);
    }
    let mut parsed: Vec<(usize, TypeDecl)> = Vec::new();
    for (i, t) in types_json.iter().enumerate() {
        let path = item_path("types", i);
        let name = want_str(t, "name", &path)?.to_string();
        let mut aliases = Vec::new();
        let kind = if kinds[&name] {
            let mut fields = Vec::new();
            for (k, f) in opt_arr(t, "fields", &path)?.iter().enumerate() {
                let fp = format!("{path}.fields[{k}]");
                let fname = want_str(f, "name", &fp)?.to_string();
                let ty = parse_ty(want_str(f, "type", &fp)?, &kinds, &join(&fp, "type"))?;
                match f.get("private") {
                    None | Some(Json::Bool(false)) => {}
                    Some(Json::Bool(true)) => {
                        let p = reg.private_fields.entry(name.clone()).or_default();
                        if !p.contains(&fname) {
                            p.push(fname.clone());
                        }
                    }
                    Some(_) => return Err(err(DeclErrorKind::WrongType, &join(&fp, "private"))),
                }
                for a in opt_strs(f, "aliases", &fp)? {
                    aliases.push((Member::Field(fname.as_str().into()), a.into()));
                }
                fields.push((fname.into(), ty));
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
                for a in opt_strs(v, "aliases", &vp)? {
                    aliases.push((Member::Variant(vname.as_str().into()), a.into()));
                }
                variants.push(VariantDecl::positional(vname, args));
            }
            TypeKind::Enum { variants }
        };
        let mut params = Vec::new();
        for (k, p) in opt_arr(t, "params", &path)?.iter().enumerate() {
            let Json::String(p) = p else {
                return Err(err(
                    DeclErrorKind::WrongType,
                    &format!("{path}.params[{k}]"),
                ));
            };
            params.push(crate::value::TypeParam {
                name: p.as_str().into(),
                constraints: Vec::new(),
            });
        }
        let evolution = crate::value::evolution::Evolution {
            aliases: opt_strs(t, "aliases", &path)?
                .into_iter()
                .map(Into::into)
                .collect(),
            member_aliases: aliases,
            defaults: Vec::new(),
            host: false,
        };
        parsed.push((
            i,
            TypeDecl {
                name: name.into(),
                params,
                kind,
                evolution,
                projections: Vec::new(),
            },
        ));
    }
    // In dependency order (used types first)
    let index_of: HashMap<&str, usize> = parsed
        .iter()
        .enumerate()
        .map(|(k, (_, d))| (d.name.as_ref(), k))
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
        // Default values may be of types registered before this one
        let mut decl = decl.clone();
        if let TypeKind::Struct { fields } = decl.kind.clone() {
            for (n, (f, (fname, ty))) in opt_arr(&types_json[*orig], "fields", &path)?
                .iter()
                .zip(&fields)
                .enumerate()
            {
                if let Some(d) = f.get("default") {
                    let dp = format!("{path}.fields[{n}].default");
                    let value = json_value(d, ty, &reg.types, &dp)?;
                    decl = decl.with_field_default(fname, value);
                }
            }
        }
        let decl = &decl;
        match before.iter().find(|t| t.name == decl.name) {
            Some(same) if same == decl => {}
            Some(_) => {
                return Err(reg_err(
                    RegistryError::DuplicateType(decl.name.to_string()),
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
            RegistryError::RecursiveType(decl.name.to_string()),
            &item_path("types", *orig),
        ));
    }
    for (i, t) in types_json.iter().enumerate() {
        let path = item_path("types", i);
        let name = want_str(t, "name", &path)?;
        for (k, f) in opt_arr(t, "fields", &path)?.iter().enumerate() {
            let fp = format!("{path}.fields[{k}]");
            let range_at = join(&fp, "range");
            if let Some(r) = range_of(f.get("range"), &range_at)? {
                let field = want_str(f, "name", &fp)?;
                reg.field_range(name, field, r)
                    .map_err(|e| reg_err(e, &range_at))?;
            }
            let Some(values) = f.get("allowed") else {
                continue;
            };
            let at = join(&fp, "allowed");
            let Json::Array(items) = values else {
                return Err(err(DeclErrorKind::WrongType, &at));
            };
            let mut list = Vec::new();
            for item in items {
                let Json::String(v) = item else {
                    return Err(err(DeclErrorKind::WrongType, &at));
                };
                list.push(v.as_str());
            }
            let field = want_str(f, "name", &fp)?;
            reg.allowed_field_values(name, field)
                .and_then(|()| reg.allow_field_values(name, field, &list))
                .map_err(|e| reg_err(e, &at))?;
            let docs_at = join(&fp, "allowed_docs");
            for (value, doc) in docs_of(f.get("allowed_docs"), &docs_at)? {
                reg.field_value_doc(name, field, value, doc)
                    .map_err(|e| reg_err(e, &join(&docs_at, value)))?;
            }
        }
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

/// `t` with the type parameter `name`, which [`parse_ty`] reads as a `struct` without type arguments, made
/// [`Ty::Param`].
fn struct_to_param(t: &Ty, name: &str) -> Ty {
    let put = |t: &Ty| struct_to_param(t, name);
    match t {
        Ty::Struct(n, a) if &n[..] == name && a.is_empty() => Ty::Param(name.into()),
        Ty::List(t) => Ty::list(put(t)),
        Ty::Option(t) => Ty::option(put(t)),
        Ty::Map(k, v) => Ty::map(put(k), put(v)),
        Ty::Result(k, v) => Ty::result(put(k), put(v)),
        Ty::Struct(n, a) => Ty::Struct(n.clone(), a.iter().map(put).collect()),
        Ty::Enum(n, a) => Ty::Enum(n.clone(), a.iter().map(put).collect()),
        Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(put).collect()),
        Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(put).collect(), Shared::new(put(r))),
        Ty::Label(ps, r) => Ty::Label(ps.iter().map(put).collect(), Shared::new(put(r))),
        Ty::MutRef(t) => Ty::MutRef(Shared::new(put(t))),
        other => other.clone(),
    }
}

/// The type parameter of a generic query or stop command (`"type_params": [{ "name": "T", "bound": "Serializable" }]`).
fn generic_param(
    c: &Json,
    kind: CommandKind,
    path: &str,
) -> JResult<Option<crate::value::TypeParam>> {
    let at = join(path, "type_params");
    let list = opt_arr(c, "type_params", path)?;
    let [p] = list else {
        return if list.is_empty() {
            Ok(None)
        } else {
            Err(err(DeclErrorKind::InvalidValue, &at))
        };
    };
    let at = format!("{at}[0]");
    let name = want_str(p, "name", &at)?;
    let constraints = match opt_str(p, "bound", &at)? {
        None => Vec::new(),
        Some(b) => match crate::value::Constraint::from_name(b) {
            Some(c) => vec![c],
            None => return Err(err(DeclErrorKind::InvalidValue, &join(&at, "bound"))),
        },
    };
    if name != "T" || kind == CommandKind::Effect {
        return Err(err(DeclErrorKind::InvalidValue, &at));
    }
    Ok(Some(crate::value::TypeParam {
        name: name.into(),
        constraints,
    }))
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
        let type_param = generic_param(c, kind, &path)?;
        let inferred = crate::host::package::INFERRED_PARAM;
        let with_t;
        let kinds = match &type_param {
            Some(tp) => {
                with_t = {
                    let mut k = kinds.clone();
                    k.insert(tp.name.to_string(), true);
                    k.insert(inferred.to_string(), true);
                    k
                };
                &with_t
            }
            None => kinds,
        };
        let parse_ty = |text: &str, kinds: &HashMap<String, bool>, at: &str| {
            parse_ty(text, kinds, at).map(|t| match &type_param {
                Some(tp) => struct_to_param(&struct_to_param(&t, &tp.name), inferred),
                None => t,
            })
        };
        let mut args: Vec<Ty> = Vec::new();
        let mut params: Vec<Option<String>> = Vec::new();
        let mut defaults: Vec<Option<Value>> = Vec::new();
        let mut muts: Vec<bool> = Vec::new();
        let mut allowed: Vec<(String, Vec<String>, String, &Json)> = Vec::new();
        let mut keyed: Vec<(String, &Json, String)> = Vec::new();
        let mut ranged: Vec<(String, crate::IntRange, String)> = Vec::new();
        for (k, p) in opt_arr(c, "params", &path)?.iter().enumerate() {
            let pp = format!("{path}.params[{k}]");
            let ty = parse_ty(want_str(p, "type", &pp)?, kinds, &join(&pp, "type"))?;
            let default = match p.get("default") {
                None => None,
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
            let range_at = join(&pp, "range");
            if let Some(r) = range_of(p.get("range"), &range_at)? {
                let Some(n) = &pname else {
                    return Err(err(DeclErrorKind::InvalidValue, &range_at));
                };
                ranged.push((n.clone(), r, range_at));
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
        let returns_at = join(&path, "returns_range");
        let returns_range = range_of(c.get("returns_range"), &returns_at)?;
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
                reg.stops[last].type_param = type_param.clone();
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
                    let value = match (ret.default_in(&reg.types), returns_range) {
                        (Value::Int(v), Some(r)) => Value::Int(r.clamp(v)),
                        (v, _) => v,
                    };
                    stand_in(value, muts.clone())
                } else {
                    no_function()
                };
                reg.add_native(index, name, native_kind, (args, muts), ret, func)
                    .map_err(|e| reg_err(e, &path))?;
                let last = reg.natives.len() - 1;
                let d = alloc::sync::Arc::make_mut(&mut reg.natives[last]);
                d.params = params;
                d.defaults = defaults;
                d.type_param = type_param.clone();
                d.doc = opt_str(c, "doc", &path)?.map(str::to_string);
                command_flags(reg, c, name, last, &path)?;
            }
        }
        if let Some(instead) = opt_str(c, "deprecated", &path)? {
            reg.deprecate(name, instead)
                .map_err(|e| reg_err(e, &join(&path, "deprecated")))?;
        }
        allowed_values_of(reg, name, &allowed)?;
        allowed_keys_of(reg, name, &keyed)?;
        for (param, r, at) in ranged {
            reg.param_range(name, &param, r)
                .map_err(|e| reg_err(e, &at))?;
        }
        if let Some(r) = returns_range {
            reg.returns_range(name, r)
                .map_err(|e| reg_err(e, &returns_at))?;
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

/// A range written as `{ "min": .., "max": .. }` (either end can be left out).
fn range_of(json: Option<&Json>, at: &str) -> JResult<Option<crate::IntRange>> {
    let Some(json) = json else {
        return Ok(None);
    };
    let Json::Object(o) = json else {
        return Err(err(DeclErrorKind::WrongType, at));
    };
    let end = |key: &str| -> JResult<Option<i64>> {
        match o.get(key) {
            None => Ok(None),
            Some(Json::Number(n)) => n
                .as_i64()
                .map(Some)
                .ok_or_else(|| err(DeclErrorKind::WrongType, &join(at, key))),
            Some(_) => Err(err(DeclErrorKind::WrongType, &join(at, key))),
        }
    };
    let r = crate::IntRange::new(end("min")?, end("max")?);
    if !r.is_valid() {
        return Err(err(DeclErrorKind::InvalidValue, at));
    }
    Ok(Some(r))
}

/// The flags `infix`, `internal` and `constant` of the native command `name` (the last one of `reg.natives`).
fn command_flags(reg: &mut Registry, c: &Json, name: &str, last: usize, path: &str) -> JResult<()> {
    match c.get("infix") {
        None | Some(Json::Bool(false)) => {}
        Some(Json::Bool(true)) => reg
            .infix(name)
            .map_err(|e| reg_err(e, &join(path, "infix")))?,
        Some(_) => return Err(err(DeclErrorKind::WrongType, &join(path, "infix"))),
    }
    match c.get("internal") {
        None | Some(Json::Bool(false)) => {}
        Some(Json::Bool(true)) => reg
            .internal(name)
            .map_err(|e| reg_err(e, &join(path, "internal")))?,
        Some(_) => {
            return Err(err(DeclErrorKind::WrongType, &join(path, "internal")));
        }
    }
    match c.get("constant") {
        None | Some(Json::Bool(false)) => {}
        Some(Json::Bool(true)) => {
            // Constant expressions get the initial value of the return type (a registry made from a
            // declaration file only checks scripts, and added commands do nothing else)
            let v = reg.natives[last].ret.default_in(&reg.types);
            let pure: crate::host::registry::PureFn = Arc::new(move |_: &[Value]| Ok(v.clone()));
            reg.set_pure(name, pure)
                .map_err(|e| reg_err(e, &join(path, "constant")))?;
            alloc::sync::Arc::make_mut(&mut reg.natives[last]).no_value = true;
        }
        Some(_) => {
            return Err(err(DeclErrorKind::WrongType, &join(path, "constant")));
        }
    }
    Ok(())
}

/// The allowed values of the parameters of the command `name`: (parameter, values, path, the parameter's JSON).
fn allowed_values_of(
    reg: &mut Registry,
    name: &str,
    allowed: &[(String, Vec<String>, String, &Json)],
) -> JResult<()> {
    for (param, values, at, p) in allowed {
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
    Ok(())
}

/// The allowed keys of the parameters of the command `name`: (parameter, the `allowed_keys` JSON, its path).
fn allowed_keys_of(
    reg: &mut Registry,
    name: &str,
    keyed: &[(String, &Json, String)],
) -> JResult<()> {
    for (param, marked, at) in keyed {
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
