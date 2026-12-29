//! Finding the values that a `convert type` converts: the outermost values of its old type.

use crate::prelude::*;

use crate::program::TypeConvert;
use crate::value::saved::SavedNode;
use crate::value::{Shared, Ty, TypeDecl, TypeKind, find_type};

use super::super::adapt::arity;

/// The first node of the subtree of each node (the nodes are in postfix order). `None` if the nodes are broken.
pub(super) fn starts(nodes: &[SavedNode]) -> Option<Vec<usize>> {
    let mut out = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        let mut first = i;
        for _ in 0..arity(node) {
            let child = first.checked_sub(1)?;
            first = out[child];
        }
        out.push(first);
    }
    Some(out)
}

/// The children of node `i`, in order.
fn children(start: &[usize], i: usize, n: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(n);
    let mut at = i;
    for _ in 0..n {
        let child = at - 1;
        out.push(child);
        at = start[child];
    }
    out.reverse();
    out
}

/// The roots of the values to convert in a value whose type is unknown (a local variable and the like): the outermost
/// `struct` and `enum` values named by a `convert type` of a type without type arguments. With the index of the
/// `convert type`.
pub(super) fn named_roots(
    nodes: &[SavedNode],
    start: &[usize],
    converts: &[TypeConvert],
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = nodes.len();
    while i > 0 {
        i -= 1;
        let found = node_type(&nodes[i]).and_then(|t| {
            converts
                .iter()
                .position(|c| c.old == c.old_name && *c.old_name == *t)
        });
        if let Some(c) = found {
            out.push((i, c));
            i = start[i];
        }
    }
    out
}

fn node_type(node: &SavedNode) -> Option<&str> {
    match node {
        SavedNode::Struct { ty, .. }
        | SavedNode::Enum { ty, .. }
        | SavedNode::EnumNamed { ty, .. } => Some(ty),
        _ => None,
    }
}

/// Finds the roots of the values to convert in a value of type `ty`, whose declarations are `decls`.
pub(super) struct Typed<'a> {
    pub nodes: &'a [SavedNode],
    pub start: &'a [usize],
    pub decls: &'a [TypeDecl],
    pub converts: &'a [TypeConvert],
}

impl Typed<'_> {
    /// The roots below node `i` (and `i` itself), last first.
    pub(super) fn roots(&self, i: usize, ty: &Ty, out: &mut Vec<(usize, usize)>) {
        let node = &self.nodes[i];
        let kids = |n: usize| children(self.start, i, n);
        match (ty, node) {
            (Ty::List(x), SavedNode::List(n)) => {
                for c in kids(*n as usize).into_iter().rev() {
                    self.roots(c, x, out);
                }
            }
            (Ty::Map(k, v), SavedNode::Map(n)) => {
                for (j, c) in kids(*n as usize * 2).into_iter().enumerate().rev() {
                    self.roots(c, if j % 2 == 0 { k } else { v }, out);
                }
            }
            (Ty::Option(x), SavedNode::Some) | (Ty::Result(x, _), SavedNode::Ok) => {
                self.roots(i - 1, x, out);
            }
            (Ty::Result(_, e), SavedNode::Err) => self.roots(i - 1, e, out),
            (Ty::Tuple(ts), SavedNode::Tuple(n)) if ts.len() == *n as usize => {
                for (c, t) in kids(ts.len()).into_iter().zip(ts.iter()).rev() {
                    self.roots(c, t, out);
                }
            }
            (Ty::Struct(name, args) | Ty::Enum(name, args), _) => {
                let text = ty.name();
                if let Some(c) = self.converts.iter().position(|c| c.old == text) {
                    out.push((i, c));
                    return;
                }
                if let Some(d) = find_type(self.decls, name) {
                    self.declared(i, d, args, out);
                }
            }
            _ => {}
        }
    }

    fn declared(&self, i: usize, d: &TypeDecl, args: &[Ty], out: &mut Vec<(usize, usize)>) {
        let sub = |t: &Ty| crate::value::subst(t, d, args);
        let field_types: Vec<Ty> = match (&d.kind, &self.nodes[i]) {
            (TypeKind::Struct { fields }, SavedNode::Struct { names, .. }) => names
                .iter()
                .map(|n| fields.iter().find(|(f, _)| f == n).map(|(_, t)| sub(t)))
                .collect::<Option<_>>()
                .unwrap_or_default(),
            (TypeKind::Enum { variants }, SavedNode::Enum { variant, .. }) => variants
                .iter()
                .find(|v| v.name == *variant)
                .map(|v| v.args.iter().map(sub).collect())
                .unwrap_or_default(),
            (TypeKind::Enum { variants }, SavedNode::EnumNamed { variant, names, .. }) => variants
                .iter()
                .find(|v| v.name == *variant)
                .and_then(|v| {
                    let fields = v.fields.as_ref()?;
                    names
                        .iter()
                        .map(|n| fields.iter().position(|f| f == n).map(|k| sub(&v.args[k])))
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        if field_types.len() != arity(&self.nodes[i]) {
            return;
        }
        let kids = children(self.start, i, field_types.len());
        for (c, t) in kids.into_iter().zip(field_types.iter()).rev() {
            self.roots(c, t, out);
        }
    }
}

/// Reads a type string written with the names of `decls` (`list<game::Item>`, `(int, str)`). `None` if it does not read.
pub(super) fn parse_type(text: &str, decls: &[TypeDecl]) -> Option<Ty> {
    let mut p = TypeText { text, at: 0, decls };
    let t = p.ty(0)?;
    p.skip();
    (p.at == text.len()).then_some(t)
}

struct TypeText<'a> {
    text: &'a str,
    at: usize,
    decls: &'a [TypeDecl],
}

impl TypeText<'_> {
    fn skip(&mut self) {
        while self.text[self.at..].starts_with(' ') {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip();
        if self.text[self.at..].starts_with(c) {
            self.at += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn word(&mut self) -> &str {
        self.skip();
        let rest = &self.text[self.at..];
        let len = rest
            .find(['<', '>', ',', '(', ')', ' '])
            .unwrap_or(rest.len());
        self.at += len;
        &rest[..len]
    }

    /// The types up to `close`, separated by commas.
    fn list(&mut self, close: char, depth: u32) -> Option<Vec<Ty>> {
        let mut out = Vec::new();
        if self.eat(close) {
            return Some(out);
        }
        loop {
            out.push(self.ty(depth + 1)?);
            if self.eat(close) {
                return Some(out);
            }
            if !self.eat(',') {
                return None;
            }
            if self.eat(close) {
                return Some(out);
            }
        }
    }

    fn ty(&mut self, depth: u32) -> Option<Ty> {
        if depth > crate::value::MAX_TYPE_DEPTH + 2 {
            return None;
        }
        if self.eat('(') {
            let items = self.list(')', depth)?;
            return Some(if items.is_empty() {
                Ty::Unit
            } else {
                Ty::Tuple(items.into())
            });
        }
        let name = self.word().to_string();
        let args = if self.eat('<') {
            self.list('>', depth)?
        } else {
            Vec::new()
        };
        let one = |mut a: Vec<Ty>| (a.len() == 1).then(|| Shared::new(a.remove(0)));
        let two = |mut a: Vec<Ty>| {
            (a.len() == 2).then(|| {
                let b = a.remove(1);
                (Shared::new(a.remove(0)), Shared::new(b))
            })
        };
        Some(match name.as_str() {
            "int" => Ty::Int,
            "float" => Ty::Float,
            "fixed" => Ty::Fixed,
            "bool" => Ty::Bool,
            "char" => Ty::Char,
            "str" => Ty::Str,
            "Identity" => Ty::Identity,
            "list" => Ty::List(one(args)?),
            "Option" => Ty::Option(one(args)?),
            "map" => {
                let (k, v) = two(args)?;
                Ty::Map(k, v)
            }
            "Result" => {
                let (k, v) = two(args)?;
                Ty::Result(k, v)
            }
            _ => {
                let d = find_type(self.decls, &name)?;
                let n: Shared<str> = name.as_str().into();
                match d.kind {
                    TypeKind::Struct { .. } => Ty::Struct(n, args.into()),
                    TypeKind::Enum { .. } => Ty::Enum(n, args.into()),
                }
            }
        })
    }
}
