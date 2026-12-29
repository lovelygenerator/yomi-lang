//! The items of the `reference` tool: the registry's declarations with the descriptions of the reference texts.

use yomi_core::reference::{Doc, builtin_methods};
use yomi_core::{CommandDecl, Registry, TypeDecl, TypeKind};

use super::types::{ReferenceItem, ReferencePart};

/// The items named `name` (a command, type, variable, constant or built-in method such as `list::push`), or every item of
/// the package or built-in type `name`.
pub fn items(reg: &Registry, name: &str) -> Vec<ReferenceItem> {
    let commands = reg.commands();
    let one = |n: &str| -> Vec<ReferenceItem> {
        let mut out = Vec::new();
        if let Some(c) = commands
            .iter()
            .find(|c| c.name == n || c.aliases.iter().any(|a| a == n))
        {
            out.push(command_item(reg, c));
        } else if let Some(d) = doc_of(reg, |r| r.command(reg, n)) {
            out.push(item("command", n, n.to_string(), d, Vec::new()));
        }
        if let Some(t) = yomi_core::find_type(reg.types(), n) {
            out.push(type_item(reg, t));
        }
        if let Some(v) = reg.vars().iter().find(|v| v.name == n) {
            let d = doc_of(reg, |r| r.var(reg, n)).unwrap_or_default();
            out.push(item(
                "variable",
                n,
                format!("var {}: {}", v.name, v.ty.name()),
                d,
                Vec::new(),
            ));
        }
        if let Some(d) = doc_of(reg, |r| r.constant(n)) {
            out.push(item("constant", n, format!("const {n}"), d, Vec::new()));
        }
        if let Some((ty, m)) = n.rsplit_once("::").or_else(|| n.rsplit_once('.')) {
            out.extend(method_items(reg, ty, Some(m)));
        }
        out
    };
    let found = one(name);
    if !found.is_empty() || name.contains("::") || name.contains('.') {
        return found;
    }
    let methods = method_items(reg, name, None);
    if !methods.is_empty() {
        return methods;
    }
    let prefix = format!("{name}::");
    let mut names: Vec<String> = commands
        .iter()
        .filter(|c| c.package.as_deref() == Some(name) && !c.internal)
        .map(|c| c.name.clone())
        .collect();
    if let Some(r) = reg.reference() {
        names.extend(
            r.command_names()
                .into_iter()
                .chain(r.constant_names())
                .filter(|n| n.starts_with(&prefix))
                .map(str::to_string),
        );
    }
    names.extend(
        reg.types()
            .iter()
            .filter(|t| t.name().starts_with(&prefix))
            .map(|t| t.name().to_string()),
    );
    names.extend(
        reg.vars()
            .iter()
            .filter(|v| v.name.starts_with(&prefix))
            .map(|v| v.name.clone()),
    );
    names.sort();
    names.dedup();
    names.iter().flat_map(|n| one(n)).collect()
}

fn doc_of(
    reg: &Registry,
    f: impl FnOnce(&yomi_core::reference::Reference) -> Option<Doc>,
) -> Option<Doc> {
    reg.reference().and_then(f)
}

fn item(
    kind: &str,
    name: &str,
    signature: String,
    d: Doc,
    parts: Vec<ReferencePart>,
) -> ReferenceItem {
    ReferenceItem {
        kind: kind.into(),
        name: name.into(),
        signature,
        doc: d.doc,
        parts,
        examples: d.examples,
    }
}

/// A type name followed by its range (`int in 0..=100`), when it has one.
fn with_range(ty: String, range: Option<yomi_core::IntRange>) -> String {
    match range {
        Some(r) => format!("{ty} in {r}"),
        None => ty,
    }
}

fn command_item(reg: &Registry, c: &CommandDecl) -> ReferenceItem {
    let d = doc_of(reg, |r| r.command(reg, &c.name)).unwrap_or_default();
    let params: Vec<String> = c
        .args
        .iter()
        .enumerate()
        .map(|(i, ty)| {
            let shown = with_range(ty.name(), c.ranges.get(i).copied().flatten());
            match c.params.get(i).cloned().flatten() {
                Some(n) => format!("{n}: {shown}"),
                None => shown,
            }
        })
        .collect();
    let mut signature = format!("{}({})", c.name, params.join(", "));
    if c.ret != yomi_core::Ty::Unit {
        let ret = with_range(c.ret.name(), c.returns_range);
        signature.push_str(&format!(" -> {ret}"));
    }
    let parts = c
        .params
        .iter()
        .flatten()
        .filter_map(|n| {
            d.params.get(n).map(|doc| ReferencePart {
                name: n.clone(),
                doc: doc.clone(),
            })
        })
        .collect();
    let mut it = item("command", &c.name, signature, d, parts);
    if it.doc.is_empty() {
        it.doc = c.doc.clone().unwrap_or_default();
    }
    it
}

fn type_item(reg: &Registry, t: &TypeDecl) -> ReferenceItem {
    let mut d = doc_of(reg, |r| r.ty(reg, t.name())).unwrap_or_default();
    if d.doc.is_empty() {
        d.doc = reg.type_doc(t.name()).unwrap_or_default().to_string();
    }
    let (signature, parts) = match &t.kind() {
        TypeKind::Struct { fields } => {
            let list: Vec<String> = fields
                .iter()
                .map(|(n, ty)| {
                    let shown = with_range(ty.name(), reg.field_range_of(t.name(), n));
                    format!("{n}: {shown}")
                })
                .collect();
            let parts = fields
                .iter()
                .filter_map(|(n, _)| d.fields.get(&**n).map(|doc| part(n, doc)))
                .collect();
            (
                format!("struct {} {{ {} }}", t.name(), list.join(", ")),
                parts,
            )
        }
        TypeKind::Enum { variants } => {
            let list: Vec<String> = variants
                .iter()
                .map(|v| {
                    if v.args().is_empty() {
                        v.name().to_string()
                    } else {
                        let args: Vec<String> = v.args().iter().map(|a| a.name()).collect();
                        format!("{}({})", v.name(), args.join(", "))
                    }
                })
                .collect();
            let parts = variants
                .iter()
                .filter_map(|v| d.variants.get(v.name()).map(|doc| part(v.name(), doc)))
                .collect();
            (
                format!("enum {} {{ {} }}", t.name(), list.join(", ")),
                parts,
            )
        }
        _ => (t.name().to_string(), Vec::new()),
    };
    item("type", t.name(), signature, d, parts)
}

fn part(name: &str, doc: &str) -> ReferencePart {
    ReferencePart {
        name: name.into(),
        doc: doc.into(),
    }
}

/// The built-in methods of the built-in type `ty` (only `name` when given).
fn method_items(reg: &Registry, ty: &str, name: Option<&str>) -> Vec<ReferenceItem> {
    builtin_methods()
        .filter(|m| m.ty == ty && name.is_none_or(|n| n == m.name))
        .map(|m| {
            let key = format!("{}::{}", m.ty, m.name);
            let d = doc_of(reg, |r| r.method(m.ty, m.name)).unwrap_or_default();
            item(
                "method",
                &key,
                format!("{}.{}{}", m.ty, m.name, m.signature),
                d,
                Vec::new(),
            )
        })
        .collect()
}
