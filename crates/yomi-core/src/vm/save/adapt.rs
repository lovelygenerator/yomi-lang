//! Fitting saved `struct` and `enum` values to the current shapes of their declarations, by name
//! (`spec/host/04-save/06-load.md`, "型の形の合わせ方").

use crate::prelude::*;

use alloc::collections::BTreeSet;

use crate::base::hash::HashMap;
use crate::program::TypeStatements as Statements;
use crate::value::saved::{Code, SavedNode, SavedValue, nameable};
use crate::value::{Shared, Ty, TypeDecl, TypeKind, TypeParam, Value, VariantDecl};

/// Where a field of the current shape takes its value from.
#[derive(Clone)]
enum Source {
    /// The saved field at this position.
    Saved(usize),
    /// The default value of the field.
    Default(Vec<SavedNode>),
}

/// How the fields of one saved shape map to the current one.
#[derive(Clone)]
struct Fields {
    from: Vec<Shared<str>>,
    to: Shared<[Shared<str>]>,
    sources: Vec<Source>,
}

#[derive(Clone)]
struct VariantFit {
    to: Shared<str>,
    /// For a variant with named fields.
    fields: Option<Fields>,
}

#[derive(Clone)]
enum TypeFit {
    Struct {
        to: Shared<str>,
        fields: Fields,
    },
    Enum {
        to: Shared<str>,
        variants: HashMap<Shared<str>, VariantFit>,
    },
}

/// The fitting of the values of one set of saved declarations to a set of current ones.
#[derive(Default)]
pub(crate) struct Fitting {
    plans: HashMap<String, TypeFit>,
    /// The current names of the types whose values are fitted.
    pub adapted: Vec<String>,
    /// Saved type names that name another current type (old names).
    pub renamed: Vec<(String, String)>,
    /// Saved types whose changes cannot be fitted (and the types that hold them).
    pub changed: BTreeSet<String>,
    /// Saved type names to the current names their values take (renamed and converted types).
    targets: HashMap<String, String>,
    /// The saved types of `convert type`.
    converted: BTreeSet<String>,
}

fn is_tuple(fields: &[(Shared<str>, Ty)]) -> bool {
    !fields.is_empty()
        && fields
            .iter()
            .all(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
}

fn default_nodes(v: Option<&Value>, names: FnNames<'_>) -> Option<Vec<SavedNode>> {
    let v = v?;
    nameable(v, names).then(|| SavedValue::from_value_named(v, names).0)
}

/// The names saves give the `fn`s and labels of the current scripts (for default values that hold function values).
pub(crate) type FnNames<'s> = &'s dyn Fn(Code<u32>) -> Option<String>;

struct Decider<'s> {
    /// Saved type names to the current names they were renamed to.
    target: HashMap<String, String>,
    changed: BTreeSet<String>,
    stmts: &'s Statements,
    names: FnNames<'s>,
}

impl Decider<'_> {
    fn target_of<'n>(&'n self, saved: &'n str) -> &'n str {
        if let Some((_, n)) = self.stmts.converted.iter().find(|(o, _)| *o == *saved) {
            return n;
        }
        self.target.get(saved).map_or(saved, String::as_str)
    }

    fn same_ty(&self, a: &Ty, b: &Ty) -> bool {
        match (a, b) {
            (Ty::List(x), Ty::List(y)) | (Ty::Option(x), Ty::Option(y)) => self.same_ty(x, y),
            (Ty::Map(k1, v1), Ty::Map(k2, v2)) | (Ty::Result(k1, v1), Ty::Result(k2, v2)) => {
                self.same_ty(k1, k2) && self.same_ty(v1, v2)
            }
            (Ty::Tuple(x), Ty::Tuple(y)) => self.same_all(x, y),
            (Ty::Fn(p1, r1), Ty::Fn(p2, r2)) | (Ty::Label(p1, r1), Ty::Label(p2, r2)) => {
                self.same_all(p1, p2) && self.same_ty(r1, r2)
            }
            // Saved types are written without `&mut`
            (_, Ty::MutRef(y)) => self.same_ty(a, y),
            (Ty::Struct(n1, a1), Ty::Struct(n2, a2)) | (Ty::Enum(n1, a1), Ty::Enum(n2, a2)) => {
                self.target_of(n1) == &**n2
                    && !self.changed.contains(&**n1)
                    && self.same_all(a1, a2)
            }
            _ => a == b,
        }
    }

    fn same_all(&self, a: &[Ty], b: &[Ty]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.same_ty(x, y))
    }

    /// Maps the saved fields to the current ones: by name or old name; current fields not saved take their defaults.
    fn fields(
        &self,
        ty: &str,
        saved: &[(Shared<str>, Ty)],
        current: &[(Shared<str>, Ty)],
        aliases: &dyn Fn(&str) -> Vec<String>,
        default: &dyn Fn(&str) -> Option<Vec<SavedNode>>,
    ) -> Option<Fields> {
        if (is_tuple(saved) || is_tuple(current))
            && saved.iter().map(|f| &f.0).ne(current.iter().map(|f| &f.0))
        {
            return None;
        }
        let dropped = |f: &str| {
            self.stmts
                .field_drops
                .iter()
                .any(|(t, x)| *t == *ty && *x == *f)
        };
        let renamed = |f: &str| {
            self.stmts
                .field_renames
                .iter()
                .find(|(t, o, _)| *t == *ty && *o == *f)
                .map(|(_, _, n)| n.as_str())
        };
        let mut used: Vec<bool> = saved.iter().map(|(n, _)| dropped(n)).collect();
        let mut sources = Vec::new();
        for (name, ty) in current {
            let olds = aliases(name);
            let found = saved.iter().position(|(n, _)| {
                !dropped(n)
                    && match renamed(n) {
                        Some(to) => *to == **name,
                        None => n == name || olds.iter().any(|o| **o == **n),
                    }
            });
            match found {
                Some(i) if !used[i] && self.same_ty(&saved[i].1, ty) => {
                    used[i] = true;
                    sources.push(Source::Saved(i));
                }
                Some(_) => return None,
                None => sources.push(Source::Default(default(name)?)),
            }
        }
        used.iter().all(|u| *u).then(|| Fields {
            from: saved.iter().map(|f| f.0.clone()).collect(),
            to: current.iter().map(|f| f.0.clone()).collect(),
            sources,
        })
    }

    fn plan(&self, s: &TypeDecl, c: &TypeDecl, full: &TypeDecl) -> Option<TypeFit> {
        if s.params
            .iter()
            .map(TypeParam::text)
            .ne(c.params.iter().map(TypeParam::text))
        {
            return None;
        }
        match (&s.kind, &c.kind) {
            (TypeKind::Struct { fields: sf }, TypeKind::Struct { fields: cf }) => {
                let fields = self.fields(
                    &s.name,
                    sf,
                    cf,
                    &|f| {
                        full.field_aliases(f)
                            .into_iter()
                            .map(String::from)
                            .collect()
                    },
                    &|f| default_nodes(full.field_default(f), self.names),
                )?;
                Some(TypeFit::Struct {
                    to: c.name.clone(),
                    fields,
                })
            }
            (TypeKind::Enum { variants: sv }, TypeKind::Enum { variants: cv }) => {
                let mut variants = HashMap::default();
                let mut used = vec![false; cv.len()];
                for v in sv {
                    let renamed = self
                        .stmts
                        .variant_renames
                        .iter()
                        .find(|(t, o, _)| **t == *s.name && **o == *v.name)
                        .map(|(_, _, n)| n.as_str());
                    let at = cv.iter().position(|x| match renamed {
                        Some(to) => *x.name == *to,
                        None => {
                            x.name == v.name || full.variant_aliases(&x.name).contains(&&*v.name)
                        }
                    })?;
                    if used[at] {
                        return None;
                    }
                    used[at] = true;
                    variants.insert(v.name.clone(), self.variant(v, &cv[at], full)?);
                }
                Some(TypeFit::Enum {
                    to: c.name.clone(),
                    variants,
                })
            }
            _ => None,
        }
    }

    fn variant(&self, s: &VariantDecl, c: &VariantDecl, full: &TypeDecl) -> Option<VariantFit> {
        let fields = match (&s.fields, &c.fields) {
            (None, None) => {
                if !self.same_all(&s.args, &c.args) {
                    return None;
                }
                None
            }
            (Some(sn), Some(cn)) => {
                let pair = |ns: &[Shared<str>], ts: &[Ty]| -> Vec<(Shared<str>, Ty)> {
                    ns.iter().cloned().zip(ts.iter().cloned()).collect()
                };
                Some(self.fields(
                    "",
                    &pair(sn, &s.args),
                    &pair(cn, &c.args),
                    &|_| Vec::new(),
                    &|f| default_nodes(full.variant_field_default(&c.name, f), self.names),
                )?)
            }
            _ => return None,
        };
        Some(VariantFit {
            to: c.name.clone(),
            fields,
        })
    }
}

impl Fitting {
    /// Decides how values of the `saved` declarations fit the `current` ones (with their old names and default values).
    /// `rename` gives the current name a saved type was renamed to.
    pub(crate) fn new(
        saved: &[TypeDecl],
        current: &[TypeDecl],
        stmts: &Statements,
        names: FnNames<'_>,
    ) -> Fitting {
        let full = current;
        let mut d = Decider {
            target: HashMap::default(),
            changed: BTreeSet::new(),
            stmts,
            names,
        };
        let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
        for (si, s) in saved.iter().enumerate() {
            if stmts.converted.iter().any(|(o, _)| **o == *s.name) {
                continue;
            }
            let to = crate::value::current_type(
                full,
                (&s.name, s.evolution.host),
                || s.signature(),
                |n| saved.iter().any(|t| *t.name == *n),
            )
            .map_or_else(|| s.name.to_string(), |t| t.name.to_string());
            let (Some(ci), Some(fi)) = (
                current.iter().position(|t| *t.name == *to),
                full.iter().position(|t| *t.name == *to),
            ) else {
                continue;
            };
            if to != *s.name {
                d.target.insert(s.name.to_string(), to);
            } else if current[ci].signature() == s.signature() {
                continue;
            }
            candidates.push((si, ci, fi));
        }
        loop {
            let before = d.changed.len();
            for &(si, ci, fi) in &candidates {
                let s = &saved[si];
                if !d.changed.contains(&*s.name) && d.plan(s, &current[ci], &full[fi]).is_none() {
                    d.changed.insert(s.name.to_string());
                }
            }
            if d.changed.len() == before {
                break;
            }
        }
        // Types that hold a changed type cannot be fitted either, even with the same declaration
        loop {
            let before = d.changed.len();
            for s in saved {
                if !d.changed.contains(&*s.name)
                    && !stmts.converted.iter().any(|(o, _)| **o == *s.name)
                    && s.used_types().iter().any(|u| d.changed.contains(*u))
                {
                    d.changed.insert(s.name.to_string());
                }
            }
            if d.changed.len() == before {
                break;
            }
        }
        let mut targets = d.target.clone();
        for (o, n) in &stmts.converted {
            targets.insert(o.clone(), n.clone());
        }
        let mut out = Fitting {
            changed: d.changed.clone(),
            targets,
            converted: stmts.converted.iter().map(|(o, _)| o.clone()).collect(),
            ..Fitting::default()
        };
        for &(si, ci, fi) in &candidates {
            let s = &saved[si];
            if d.changed.contains(&*s.name) {
                continue;
            }
            if let Some(plan) = d.plan(s, &current[ci], &full[fi]) {
                out.plans.insert(s.name.to_string(), plan);
                out.adapted.push(current[ci].name.to_string());
                if let Some(to) = d.target.get(&*s.name) {
                    out.renamed.push((s.name.to_string(), to.clone()));
                }
            }
        }
        out.adapted.sort();
        out.adapted.dedup();
        out
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.plans.is_empty()
    }

    /// The current name that values of the saved type `saved` take, when it is another name.
    pub(crate) fn target(&self, saved: &str) -> Option<&str> {
        self.targets.get(saved).map(String::as_str)
    }

    /// Whether values of the saved type `saved` become values of the current type `current` (renamed, converted or
    /// fitted types taken as their new types).
    pub(crate) fn fits(&self, saved: &Ty, current: &Ty) -> bool {
        let all = |a: &[Ty], b: &[Ty]| {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.fits(x, y))
        };
        match (saved, current) {
            (Ty::List(x), Ty::List(y)) | (Ty::Option(x), Ty::Option(y)) => self.fits(x, y),
            (Ty::Map(k1, v1), Ty::Map(k2, v2)) | (Ty::Result(k1, v1), Ty::Result(k2, v2)) => {
                self.fits(k1, k2) && self.fits(v1, v2)
            }
            (Ty::Tuple(x), Ty::Tuple(y)) => all(x, y),
            (Ty::Fn(p1, r1), Ty::Fn(p2, r2)) | (Ty::Label(p1, r1), Ty::Label(p2, r2)) => {
                all(p1, p2) && self.fits(r1, r2)
            }
            (_, Ty::MutRef(y)) => self.fits(saved, y),
            (Ty::Struct(n1, a1), Ty::Struct(n2, a2))
            | (Ty::Enum(n1, a1), Ty::Enum(n2, a2))
            | (Ty::Struct(n1, a1), Ty::Enum(n2, a2))
            | (Ty::Enum(n1, a1), Ty::Struct(n2, a2)) => {
                if self.converted.contains(&**n1) {
                    return self.targets.get(&**n1).is_some_and(|t| *t == **n2);
                }
                core::mem::discriminant(saved) == core::mem::discriminant(current)
                    && self.targets.get(&**n1).map_or(n1 == n2, |t| *t == **n2)
                    && !self.changed.contains(&**n1)
                    && all(a1, a2)
            }
            _ => saved == current,
        }
    }

    /// Fits the `struct` and `enum` nodes of `v` (in the form the core holds). Values already in the current shape are left
    /// as they are. `false` if a node does not match its saved declaration (broken).
    pub(crate) fn fit(&self, v: &mut SavedValue) -> bool {
        if self.plans.is_empty() {
            return true;
        }
        let mut segs: Vec<Vec<SavedNode>> = Vec::new();
        for node in v.0.drain(..) {
            let n = arity(&node);
            let Some(at) = segs.len().checked_sub(n) else {
                return false;
            };
            let children: Vec<Vec<SavedNode>> = segs.split_off(at);
            let (node, children) = match self.fit_node(node, children) {
                Some(x) => x,
                None => return false,
            };
            let mut seg: Vec<SavedNode> = children.into_iter().flatten().collect();
            seg.push(node);
            segs.push(seg);
        }
        if segs.len() != 1 {
            return false;
        }
        v.0 = segs.pop().unwrap_or_default();
        true
    }

    fn fit_node(
        &self,
        node: SavedNode,
        children: Vec<Vec<SavedNode>>,
    ) -> Option<(SavedNode, Vec<Vec<SavedNode>>)> {
        match node {
            SavedNode::Struct { ty, names } => match self.plans.get(&*ty) {
                Some(TypeFit::Struct { to, fields }) => {
                    let children = reorder(fields, &names, children)?;
                    Some((
                        SavedNode::Struct {
                            ty: to.clone(),
                            names: fields.to.clone(),
                        },
                        children,
                    ))
                }
                Some(TypeFit::Enum { .. }) => None,
                None => Some((SavedNode::Struct { ty, names }, children)),
            },
            SavedNode::Enum { ty, variant, n } => match self.plans.get(&*ty) {
                Some(TypeFit::Enum { .. }) if self.current_variant(&ty, &variant) => {
                    Some((SavedNode::Enum { ty, variant, n }, children))
                }
                Some(TypeFit::Enum { to, variants }) => {
                    let fit = variants.get(&variant)?;
                    if fit.fields.is_some() {
                        return None;
                    }
                    Some((
                        SavedNode::Enum {
                            ty: to.clone(),
                            variant: fit.to.clone(),
                            n,
                        },
                        children,
                    ))
                }
                Some(TypeFit::Struct { .. }) => None,
                None => Some((SavedNode::Enum { ty, variant, n }, children)),
            },
            SavedNode::EnumNamed { ty, variant, names } => match self.plans.get(&*ty) {
                Some(TypeFit::Enum { .. }) if self.current_variant(&ty, &variant) => {
                    Some((SavedNode::EnumNamed { ty, variant, names }, children))
                }
                Some(TypeFit::Enum { to, variants }) => {
                    let fit = variants.get(&variant)?;
                    let fields = fit.fields.as_ref()?;
                    let children = reorder(fields, &names, children)?;
                    Some((
                        SavedNode::EnumNamed {
                            ty: to.clone(),
                            variant: fit.to.clone(),
                            names: fields.to.clone(),
                        },
                        children,
                    ))
                }
                Some(TypeFit::Struct { .. }) => None,
                None => Some((SavedNode::EnumNamed { ty, variant, names }, children)),
            },
            other => Some((other, children)),
        }
    }

    /// Whether an `enum` node is already in the current shape (a value made by `convert type`): its type keeps its name and
    /// its variant is not a saved one.
    fn current_variant(&self, ty: &str, variant: &str) -> bool {
        matches!(self.plans.get(ty), Some(TypeFit::Enum { to, variants })
            if **to == *ty && !variants.contains_key(variant)
                && variants.values().any(|v| *v.to == *variant))
    }

    /// Renames the saved type names in a type string.
    pub(crate) fn rename_in(&self, ty: &str) -> String {
        if self.targets.is_empty() {
            return ty.to_string();
        }
        let mut out = String::new();
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            match self.targets.get(word.as_str()) {
                Some(to) => out.push_str(to),
                None => out.push_str(word),
            }
            word.clear();
        };
        for ch in ty.chars() {
            if ch.is_alphanumeric() || ch == '_' || ch == ':' {
                word.push(ch);
            } else {
                flush(&mut word, &mut out);
                out.push(ch);
            }
        }
        flush(&mut word, &mut out);
        out
    }
}

/// Puts the children in the current order, with default values for the fields not saved. Children already in the current
/// shape stay as they are.
fn reorder(
    fields: &Fields,
    names: &[Shared<str>],
    children: Vec<Vec<SavedNode>>,
) -> Option<Vec<Vec<SavedNode>>> {
    if names == &fields.to[..] {
        return Some(children);
    }
    if names != &fields.from[..] {
        return None;
    }
    let mut children: Vec<Option<Vec<SavedNode>>> = children.into_iter().map(Some).collect();
    fields
        .sources
        .iter()
        .map(|s| match s {
            Source::Saved(i) => children.get_mut(*i)?.take(),
            Source::Default(d) => Some(d.clone()),
        })
        .collect()
}

/// The number of values before a node that belong to it.
pub(super) fn arity(node: &SavedNode) -> usize {
    match node {
        SavedNode::List(n) | SavedNode::Tuple(n) => *n as usize,
        SavedNode::Map(n) => (*n as usize).saturating_mul(2),
        SavedNode::Some | SavedNode::Ok | SavedNode::Err => 1,
        SavedNode::Struct { names, .. } | SavedNode::EnumNamed { names, .. } => names.len(),
        SavedNode::Enum { n, .. } | SavedNode::Fn { n, .. } | SavedNode::FnRef { n, .. } => {
            *n as usize
        }
        SavedNode::Dyn => 2,
        _ => 0,
    }
}
