//! The schema table of saves and persistent data: the names and types of the saved variables and the shapes of all the type
//! declarations, which the `struct` and `enum` nodes of the values point into.

use crate::prelude::*;

use serde::{Deserialize, Serialize};

use alloc::collections::BTreeSet;

use crate::base::hash::HashMap;
use crate::base::record::record;
use crate::value::{
    Constraint, FIBER_TYPE, ITER_TYPE, MAX_TYPE_DEPTH, RECEIVER_TYPE, SENDER_TYPE, Ty, TypeDecl,
    TypeKind, TypeParam, VariantDecl,
};

type StrId = u32;
type TypeId = u32;

/// The first `TypeId` of the type table (0 to 15 are built-in types).
const FIRST_ENTRY: TypeId = 16;
/// The built-in types, by `TypeId`.
const BUILTIN: [Ty; 8] = [
    Ty::Unit,
    Ty::Int,
    Ty::Float,
    Ty::Fixed,
    Ty::Bool,
    Ty::Char,
    Ty::Str,
    Ty::Identity,
];
/// The handle types, by `kind`.
const HANDLES: [&str; 4] = [ITER_TYPE, FIBER_TYPE, SENDER_TYPE, RECEIVER_TYPE];
/// The kinds of [`HANDLES`] that are ends of a channel.
const CHANNEL_KINDS: [u8; 2] = [2, 3];
/// Built-in declarations that are not in the table: the `dyn` value with its table (a node of its own) and the handle
/// types (`Handle` entries).
const LEFT_OUT: [&str; 5] = [
    crate::value::DYN_TABLE_TYPE,
    ITER_TYPE,
    FIBER_TYPE,
    SENDER_TYPE,
    RECEIVER_TYPE,
];

const SHAPE_UNIT: u8 = 0;
const SHAPE_TUPLE: u8 = 1;
const SHAPE_NAMED: u8 = 2;

record! {
    /// The schema table (`spec/host/04-save/03-body.md`).
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub(crate) struct SchemaTable {
        strings: Vec<String>,
        types: Vec<TypeDef>,
        vars: Vec<VarDef>,
        /// The schema version of each package other than the root (name order).
        packages: Vec<(String, u32)>,
    }
}

record! {
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct VarDef {
        path: StrId,
        name: StrId,
        ty: TypeId,
        /// Bit 0: declared by the host.
        flags: u8,
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
enum TypeDef {
    Struct {
        path: StrId,
        name: StrId,
        /// Bit 0: registered by the host.
        flags: u8,
        params: Vec<ParamDef>,
        fields: Vec<FieldDef>,
    },
    Enum {
        path: StrId,
        name: StrId,
        flags: u8,
        params: Vec<ParamDef>,
        variants: Vec<VariantDef>,
    },
    List(TypeId),
    Map(TypeId, TypeId),
    Option(TypeId),
    Result(TypeId, TypeId),
    Tuple(Vec<TypeId>),
    Apply {
        decl: TypeId,
        args: Vec<TypeId>,
    },
    Param(u32),
    Dyn {
        path: StrId,
        name: StrId,
    },
    Fn {
        params: Vec<TypeId>,
        ret: TypeId,
    },
    Handle {
        kind: u8,
        elem: TypeId,
    },
    Label {
        params: Vec<TypeId>,
        ret: TypeId,
    },
}

record! {
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct ParamDef {
        name: StrId,
        bounds: Vec<(StrId, StrId)>,
    }
}

record! {
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct FieldDef {
        /// 0 for the arguments of a tuple-shaped variant.
        name: StrId,
        ty: TypeId,
    }
}

record! {
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct VariantDef {
        name: StrId,
        shape: u8,
        fields: Vec<FieldDef>,
    }
}

/// A variable to put into the table: its full name (`module::variable`), type and whether the host declared it.
pub(crate) struct VarEntry<'t> {
    pub name: &'t str,
    pub ty: &'t Ty,
    pub host: bool,
}

fn split(full: &str) -> (&str, &str) {
    crate::base::ident::split_last(full).unwrap_or(("", full))
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        crate::base::ident::join(path, name)
    }
}

fn unique(names: impl IntoIterator<Item = StrId>) -> bool {
    let mut seen: HashMap<StrId, ()> = HashMap::default();
    names.into_iter().all(|n| seen.insert(n, ()).is_none())
}

/// FNV-1a (64 bits) of the bytes, without a separator after them.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl TypeDef {
    /// The string ids, in the order of the fields.
    fn strs_mut(&mut self, f: &mut dyn FnMut(&mut StrId)) {
        let params = |ps: &mut Vec<ParamDef>, f: &mut dyn FnMut(&mut StrId)| {
            for p in ps {
                f(&mut p.name);
                for (a, b) in &mut p.bounds {
                    f(a);
                    f(b);
                }
            }
        };
        match self {
            TypeDef::Struct {
                path,
                name,
                params: ps,
                fields,
                ..
            } => {
                f(path);
                f(name);
                params(ps, f);
                for x in fields {
                    f(&mut x.name);
                }
            }
            TypeDef::Enum {
                path,
                name,
                params: ps,
                variants,
                ..
            } => {
                f(path);
                f(name);
                params(ps, f);
                for v in variants {
                    f(&mut v.name);
                    for x in &mut v.fields {
                        f(&mut x.name);
                    }
                }
            }
            TypeDef::Dyn { path, name } => {
                f(path);
                f(name);
            }
            _ => {}
        }
    }

    /// The traits it names: the path, which can be changed, and the name.
    fn traits_mut(&mut self, f: &mut dyn FnMut(&mut StrId, StrId)) {
        match self {
            TypeDef::Struct { params, .. } | TypeDef::Enum { params, .. } => {
                for (path, name) in params.iter_mut().flat_map(|p| &mut p.bounds) {
                    f(path, *name);
                }
            }
            TypeDef::Dyn { path, name } => f(path, *name),
            _ => {}
        }
    }

    /// The type ids it refers to.
    fn refs(&self) -> Vec<TypeId> {
        match self {
            TypeDef::Struct { fields, .. } => fields.iter().map(|x| x.ty).collect(),
            TypeDef::Enum { variants, .. } => variants
                .iter()
                .flat_map(|v| v.fields.iter().map(|x| x.ty))
                .collect(),
            TypeDef::List(t) | TypeDef::Option(t) => vec![*t],
            TypeDef::Map(a, b) | TypeDef::Result(a, b) => vec![*a, *b],
            TypeDef::Tuple(ts) => ts.clone(),
            TypeDef::Apply { decl, args } => core::iter::once(*decl).chain(args.clone()).collect(),
            TypeDef::Fn { params, ret } | TypeDef::Label { params, ret } => {
                params.iter().copied().chain([*ret]).collect()
            }
            TypeDef::Handle { elem, .. } => vec![*elem],
            TypeDef::Param(_) | TypeDef::Dyn { .. } => Vec::new(),
        }
    }

    fn is_decl(&self) -> bool {
        matches!(self, TypeDef::Struct { .. } | TypeDef::Enum { .. })
    }
}

/// What a type takes when it is written out, up to the declarations it names.
#[derive(Clone, Copy, Default)]
struct Span {
    depth: u32,
    size: u32,
    /// One more than the largest number of a `Param` in it; 0 without any.
    params: u32,
}

impl Span {
    const DECL: Span = Span {
        depth: 1,
        size: 1,
        params: 0,
    };
}

/// The most parts a type of a table may have: entries that name the same entry twice, one after another, would otherwise
/// make a type too large to build out of a few bytes.
const MAX_TYPE_SIZE: u32 = 1 << 20;

/// Builds the table of a program.
struct Builder<'p> {
    strings: Vec<&'p str>,
    string_ids: HashMap<&'p str, StrId>,
    types: Vec<TypeDef>,
    composites: HashMap<TypeDef, TypeId>,
    decls: HashMap<&'p str, TypeId>,
    /// A type named a parameter or a declaration that is not there (only a broken program read from bytes does).
    broken: bool,
}

impl<'p> Builder<'p> {
    fn str(&mut self, s: &'p str) -> StrId {
        if let Some(&id) = self.string_ids.get(s) {
            return id;
        }
        let id = self.strings.len() as StrId;
        self.strings.push(s);
        self.string_ids.insert(s, id);
        id
    }

    fn intern(&mut self, t: TypeDef) -> TypeId {
        if let Some(&id) = self.composites.get(&t) {
            return id;
        }
        let id = FIRST_ENTRY + self.types.len() as TypeId;
        self.types.push(t.clone());
        self.composites.insert(t, id);
        id
    }

    fn ids(&mut self, ts: &'p [Ty], params: &[&'p TypeParam]) -> Vec<TypeId> {
        ts.iter().map(|t| self.id(t, params)).collect()
    }

    /// The id of a type (`params` are the type parameters of the declaration it is in).
    fn id(&mut self, t: &'p Ty, params: &[&'p TypeParam]) -> TypeId {
        if let Some(i) = BUILTIN.iter().position(|b| b == t) {
            return i as TypeId;
        }
        let entry = match t {
            Ty::List(e) => TypeDef::List(self.id(e, params)),
            Ty::Option(e) => TypeDef::Option(self.id(e, params)),
            Ty::Map(k, v) => TypeDef::Map(self.id(k, params), self.id(v, params)),
            Ty::Result(k, v) => TypeDef::Result(self.id(k, params), self.id(v, params)),
            Ty::Tuple(ts) => TypeDef::Tuple(self.ids(ts, params)),
            Ty::Fn(ps, r) => TypeDef::Fn {
                params: self.ids(ps, params),
                ret: self.id(r, params),
            },
            Ty::Label(ps, r) => TypeDef::Label {
                params: self.ids(ps, params),
                ret: self.id(r, params),
            },
            // Written without `&mut` (the format has no entry for it; loads compare without it)
            Ty::MutRef(inner) => return self.id(inner, params),
            Ty::Dyn(n) => {
                let (p, n) = split(n);
                TypeDef::Dyn {
                    path: self.str(p),
                    name: self.str(n),
                }
            }
            Ty::Param(n) => {
                let Some(i) = params.iter().position(|p| *p.name == **n) else {
                    self.broken = true;
                    return 0;
                };
                TypeDef::Param(i as u32)
            }
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                if let Some(kind) = HANDLES.iter().position(|h| **n == **h) {
                    let elem = match &args[..] {
                        [e] => self.id(e, params),
                        _ => 0,
                    };
                    TypeDef::Handle {
                        kind: kind as u8,
                        elem,
                    }
                } else {
                    let Some(&decl) = self.decls.get(&**n) else {
                        self.broken = true;
                        return 0;
                    };
                    if args.is_empty() {
                        return decl;
                    }
                    TypeDef::Apply {
                        decl,
                        args: self.ids(args, params),
                    }
                }
            }
            _ => return 0,
        };
        self.intern(entry)
    }

    /// Whether a type outside the declarations can be written in the table: it names only declarations of the table and
    /// handles, and no type parameter (the types of the local variables of hidden labels may not).
    fn can_write(&self, t: &Ty) -> bool {
        match t {
            Ty::Param(_) => false,
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                (HANDLES.contains(&&**n) || self.decls.contains_key(&**n))
                    && args.iter().all(|a| self.can_write(a))
            }
            _ => t.inner().all(|x| self.can_write(x)),
        }
    }

    fn param_defs(&mut self, params: &[&'p TypeParam]) -> Vec<ParamDef> {
        params
            .iter()
            .map(|p| ParamDef {
                name: self.str(&p.name),
                bounds: p
                    .constraints
                    .iter()
                    .map(|c| {
                        let (a, b) = split(c.name());
                        (self.str(a), self.str(b))
                    })
                    .collect(),
            })
            .collect()
    }
}

impl SchemaTable {
    /// The table of the declarations `types` (the first `host_types` are registered by the host) and the variables `vars`.
    pub(crate) fn build<'p>(
        types: &'p [TypeDecl],
        host_types: usize,
        vars: &[VarEntry<'p>],
        locals: &[&'p Ty],
        packages: &[(String, u32)],
    ) -> (SchemaTable, HashMap<Ty, TypeId>, bool) {
        let mut b = Builder {
            strings: vec![""],
            string_ids: HashMap::default(),
            types: Vec::new(),
            composites: HashMap::default(),
            decls: HashMap::default(),
            broken: false,
        };
        b.string_ids.insert("", 0);
        let decls: Vec<(usize, &TypeDecl)> = types
            .iter()
            .enumerate()
            .filter(|(_, t)| !LEFT_OUT.contains(&&*t.name))
            .collect();
        // The declarations come first, so that their ids are known before their fields are read
        for (i, (_, t)) in decls.iter().enumerate() {
            b.decls.insert(&t.name, FIRST_ENTRY + i as TypeId);
            b.types.push(TypeDef::Param(0));
        }
        for (i, (at, t)) in decls.iter().enumerate() {
            let (p, n) = split(&t.name);
            let (path, name) = (b.str(p), b.str(n));
            let flags = u8::from(*at < host_types);
            // The associated types of the parameters (`B::Item`) follow them, named with `::`
            let all: Vec<&TypeParam> = t
                .params
                .iter()
                .chain(t.projections.iter().map(|p| &p.param))
                .collect();
            let params = b.param_defs(&all);
            let def = match &t.kind {
                TypeKind::Struct { fields } => TypeDef::Struct {
                    path,
                    name,
                    flags,
                    params,
                    fields: fields
                        .iter()
                        .map(|(f, ty)| FieldDef {
                            name: b.str(f),
                            ty: b.id(ty, &all),
                        })
                        .collect(),
                },
                TypeKind::Enum { variants } => TypeDef::Enum {
                    path,
                    name,
                    flags,
                    params,
                    variants: variants
                        .iter()
                        .map(|v| {
                            let name = b.str(&v.name);
                            let (shape, names): (u8, Vec<StrId>) = match &v.fields {
                                Some(fs) => (SHAPE_NAMED, fs.iter().map(|f| b.str(f)).collect()),
                                None if v.args.is_empty() => (SHAPE_UNIT, Vec::new()),
                                None => (SHAPE_TUPLE, vec![0; v.args.len()]),
                            };
                            VariantDef {
                                name,
                                shape,
                                fields: names
                                    .into_iter()
                                    .zip(&v.args)
                                    .map(|(name, ty)| FieldDef {
                                        name,
                                        ty: b.id(ty, &all),
                                    })
                                    .collect(),
                            }
                        })
                        .collect(),
                },
            };
            b.types[i] = def;
        }
        let vars = vars
            .iter()
            .map(|v| {
                let (p, n) = split(v.name);
                let (path, name) = (b.str(p), b.str(n));
                VarDef {
                    path,
                    name,
                    ty: b.id(v.ty, &[]),
                    flags: u8::from(v.host),
                }
            })
            .collect();
        let mut local_ids = HashMap::default();
        for t in locals {
            if !local_ids.contains_key(*t) && b.can_write(t) {
                let id = b.id(t, &[]);
                local_ids.insert((*t).clone(), id);
            }
        }
        // The channels of a save name the types of their values, whatever holds their handles
        let elems: Vec<TypeId> = (b.types.iter())
            .filter_map(|t| match t {
                TypeDef::Handle { kind, elem } if CHANNEL_KINDS.contains(kind) => Some(*elem),
                _ => None,
            })
            .collect();
        let broken = b.broken;
        let mut packages = packages.to_vec();
        packages.sort();
        let mut table = SchemaTable {
            strings: Vec::new(),
            types: b.types,
            vars,
            packages,
        };
        table.order_strings(&b.strings);
        for id in elems {
            if let Some(ty) = table.local_ty(id) {
                local_ids.entry(ty).or_insert(id);
            }
        }
        (table, local_ids, broken)
    }

    /// Puts in `strings`, renumbered in the order they are first read (the types, then the variables, each in field order).
    fn order_strings(&mut self, strings: &[&str]) {
        let mut map: Vec<Option<StrId>> = vec![None; strings.len()];
        map[0] = Some(0);
        let mut order: Vec<StrId> = vec![0];
        let mut see = |s: &mut StrId| {
            if map[*s as usize].is_none() {
                map[*s as usize] = Some(order.len() as StrId);
                order.push(*s);
            }
        };
        for t in &mut self.types {
            t.strs_mut(&mut see);
        }
        for v in &mut self.vars {
            see(&mut v.path);
            see(&mut v.name);
        }
        let mut rename = |s: &mut StrId| *s = map[*s as usize].unwrap_or(0);
        for t in &mut self.types {
            t.strs_mut(&mut rename);
        }
        for v in &mut self.vars {
            rename(&mut v.path);
            rename(&mut v.name);
        }
        self.strings = order
            .into_iter()
            .map(|i| strings[i as usize].to_string())
            .collect();
    }

    /// The bytes of the table.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("メモリへの直列化は失敗しない")
    }

    /// Reads and checks a table (`None` if it is broken).
    pub(crate) fn read(bytes: &[u8]) -> Option<SchemaTable> {
        let (mut table, rest): (SchemaTable, _) = postcard::take_from_bytes(bytes).ok()?;
        table.tell_types_apart();
        if !rest.is_empty() || !table.valid() {
            return None;
        }
        Some(table)
    }

    /// Gives a script's type that has the full name of a type of the host the name it has now (`crate::gfx::Shape`).
    /// Yomi 0.5.1 and before wrote both under one name.
    fn tell_types_apart(&mut self) {
        let key = |t: &TypeDef| match t {
            TypeDef::Struct {
                path, name, flags, ..
            }
            | TypeDef::Enum {
                path, name, flags, ..
            } => Some((*path, *name, *flags)),
            _ => None,
        };
        let host: BTreeSet<(StrId, StrId)> = (self.types.iter().filter_map(key))
            .filter(|(.., flags)| *flags == 1)
            .map(|(path, name, _)| (path, name))
            .collect();
        // The strings by their text, made at the first of them (the table of a save can be of any size)
        let mut ids: Option<HashMap<String, StrId>> = None;
        for i in 0..self.types.len() {
            let Some((path, name, 0)) = key(&self.types[i]) else {
                continue;
            };
            if path == 0 || !host.contains(&(path, name)) {
                continue;
            }
            let Some(old) = self.strings.get(path as usize).cloned() else {
                continue;
            };
            let ids = ids.get_or_insert_with(|| {
                let all = self.strings.iter().enumerate();
                all.map(|(i, s)| (s.clone(), i as StrId)).collect()
            });
            let new = crate::base::ident::join(crate::base::ident::SCRIPT_CRATE, &old);
            let to = ids.get(&new).copied().unwrap_or_else(|| {
                self.strings.push(new.clone());
                (self.strings.len() - 1) as StrId
            });
            ids.insert(new, to);
            if let TypeDef::Struct { path, .. } | TypeDef::Enum { path, .. } = &mut self.types[i] {
                *path = to;
            }
        }
    }

    /// Gives the scripts' traits the names they have in the current program's table, where a package has a trait of that
    /// name too (`crate::gfx::Draw`; they were `gfx::Draw` in Yomi 0.5.1 and before, and before the package had it).
    pub(crate) fn follow_traits(&mut self, current: &SchemaTable) {
        let now = current.traits();
        let before = self.traits();
        let own: BTreeSet<(String, String)> = now
            .iter()
            .filter(|t| !before.contains(*t))
            .filter_map(|(p, n)| Some((p.strip_prefix("crate::")?.to_string(), n.clone())))
            .filter(|t| before.contains(t) && !now.contains(t))
            .collect();
        for (path, name) in own {
            let find = |s: &str| self.strings.iter().position(|x| x == s);
            let (Some(p), Some(n)) = (find(&path), find(&name)) else {
                continue;
            };
            let new = crate::base::ident::join(crate::base::ident::SCRIPT_CRATE, &path);
            let at = find(&new);
            let to = at.unwrap_or_else(|| {
                self.strings.push(new.clone());
                self.strings.len() - 1
            }) as StrId;
            for t in &mut self.types {
                t.traits_mut(&mut |path, name| {
                    if (*path, name) == (p as StrId, n as StrId) {
                        *path = to;
                    }
                });
            }
        }
    }

    /// The traits it names (path and name).
    fn traits(&self) -> BTreeSet<(String, String)> {
        let mut out = BTreeSet::new();
        for t in &self.types {
            t.clone().traits_mut(&mut |path, name| {
                out.insert((self.s(*path).to_string(), self.s(name).to_string()));
            });
        }
        out
    }

    /// The schema version of each package other than the root when saved (name order).
    pub(crate) fn packages(&self) -> &[(String, u32)] {
        &self.packages
    }

    fn valid(&self) -> bool {
        if self.packages.iter().any(|(n, _)| n.is_empty())
            || self.packages.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return false;
        }
        let strings = &self.strings;
        if strings.first().is_none_or(|s| !s.is_empty()) {
            return false;
        }
        let mut seen: HashMap<&str, ()> = HashMap::default();
        if strings.iter().any(|s| seen.insert(s, ()).is_some()) {
            return false;
        }
        let n_str = strings.len() as u64;
        let str_ok = |s: StrId| u64::from(s) < n_str;
        let named = |s: StrId| s != 0 && str_ok(s);
        let n_types = self.types.len() as u64;
        let ty_ok = |t: TypeId| t < 8 || (t >= FIRST_ENTRY && u64::from(t - FIRST_ENTRY) < n_types);
        let entry = |t: TypeId| {
            t.checked_sub(FIRST_ENTRY)
                .and_then(|i| self.types.get(i as usize))
        };
        let mut decl_names: HashMap<(StrId, StrId), ()> = HashMap::default();
        let mut spans: Vec<Span> = Vec::with_capacity(self.types.len());
        let span_of = |spans: &[Span], t: TypeId| match t.checked_sub(FIRST_ENTRY) {
            Some(i) => spans.get(i as usize).copied().unwrap_or(Span::DECL),
            None => Span::default(),
        };
        for (i, t) in self.types.iter().enumerate() {
            let me = FIRST_ENTRY + i as TypeId;
            if !t.refs().into_iter().all(ty_ok) {
                return false;
            }
            match t {
                TypeDef::Struct {
                    path,
                    name,
                    flags,
                    params,
                    fields,
                } => {
                    if !str_ok(*path)
                        || !named(*name)
                        || *flags > 1
                        || decl_names.insert((*path, *name), ()).is_some()
                        || !self.params_valid(params)
                        || !fields.iter().all(|f| named(f.name))
                        || !unique(fields.iter().map(|f| f.name))
                    {
                        return false;
                    }
                }
                TypeDef::Enum {
                    path,
                    name,
                    flags,
                    params,
                    variants,
                } => {
                    if !str_ok(*path)
                        || !named(*name)
                        || *flags > 1
                        || decl_names.insert((*path, *name), ()).is_some()
                        || !self.params_valid(params)
                        || !unique(variants.iter().map(|v| v.name))
                    {
                        return false;
                    }
                    for v in variants {
                        let shape_ok = match v.shape {
                            SHAPE_UNIT => v.fields.is_empty(),
                            SHAPE_TUPLE => {
                                !v.fields.is_empty() && v.fields.iter().all(|f| f.name == 0)
                            }
                            SHAPE_NAMED => {
                                v.fields.iter().all(|f| named(f.name))
                                    && unique(v.fields.iter().map(|f| f.name))
                            }
                            _ => false,
                        };
                        if !named(v.name) || !shape_ok {
                            return false;
                        }
                    }
                }
                TypeDef::Dyn { path, name } => {
                    if !str_ok(*path) || !named(*name) {
                        return false;
                    }
                }
                TypeDef::Apply { decl, args } => {
                    let Some(d) = entry(*decl).filter(|d| d.is_decl()) else {
                        return false;
                    };
                    let n = self.written_param_count(d);
                    if n == 0 || n != args.len() {
                        return false;
                    }
                }
                TypeDef::Tuple(ts) => {
                    if !(crate::value::MIN_TUPLE..=crate::value::MAX_TUPLE).contains(&ts.len()) {
                        return false;
                    }
                }
                TypeDef::Handle { kind, .. } if usize::from(*kind) >= HANDLES.len() => {
                    return false;
                }
                _ => {}
            }
            // A composite entry refers only to built-in types, declarations and earlier composite entries
            if !t.is_decl() && !t.refs().into_iter().all(|r| r < me) {
                return false;
            }
            let mut span = Span::DECL;
            if !t.is_decl() {
                for r in t.refs() {
                    let inner = match entry(r) {
                        Some(e) if e.is_decl() => Span::DECL,
                        _ => span_of(&spans, r),
                    };
                    span.depth = span.depth.max(inner.depth + 1);
                    span.size = span.size.saturating_add(inner.size);
                    span.params = span.params.max(inner.params);
                }
            }
            if let TypeDef::Param(i) = t {
                span.params = i.saturating_add(1);
            }
            if span.depth > MAX_TYPE_DEPTH || span.size > MAX_TYPE_SIZE {
                return false;
            }
            spans.push(span);
        }
        // Only now is it known that the composite entries do not go round in circles
        let params_in = |t: TypeId| match entry(t) {
            Some(e) if e.is_decl() => 0,
            _ => span_of(&spans, t).params as usize,
        };
        if !self.types.iter().all(|t| match t {
            TypeDef::Struct { params, .. } | TypeDef::Enum { params, .. } => {
                t.refs().into_iter().all(|r| params_in(r) <= params.len())
            }
            _ => true,
        }) {
            return false;
        }
        let mut var_names: HashMap<(StrId, StrId), ()> = HashMap::default();
        self.vars.iter().all(|v| {
            str_ok(v.path)
                && named(v.name)
                && v.flags <= 1
                && ty_ok(v.ty)
                && params_in(v.ty) == 0
                && var_names.insert((v.path, v.name), ()).is_none()
        })
    }

    /// The type parameters of a declaration as written (without the associated types `B::Item`, which follow them).
    fn written_param_count(&self, d: &TypeDef) -> usize {
        match d {
            TypeDef::Struct { params, .. } | TypeDef::Enum { params, .. } => params
                .iter()
                .take_while(|p| !self.s(p.name).contains("::"))
                .count(),
            _ => 0,
        }
    }

    fn params_valid(&self, params: &[ParamDef]) -> bool {
        let mut seen: HashMap<StrId, ()> = HashMap::default();
        params.iter().all(|p| {
            p.name != 0
                && (p.name as usize) < self.strings.len()
                && seen.insert(p.name, ()).is_none()
                && p.bounds.iter().all(|(a, b)| {
                    (*a as usize) < self.strings.len()
                        && *b != 0
                        && (*b as usize) < self.strings.len()
                })
        })
    }

    /// Whether the type contains a `Param`.
    fn has_param(&self, t: TypeId) -> bool {
        let mut todo = vec![t];
        while let Some(t) = todo.pop() {
            match t
                .checked_sub(FIRST_ENTRY)
                .and_then(|i| self.types.get(i as usize))
            {
                Some(TypeDef::Param(_)) => return true,
                Some(e) if !e.is_decl() => todo.extend(e.refs()),
                _ => {}
            }
        }
        false
    }

    fn s(&self, id: StrId) -> &str {
        &self.strings[id as usize]
    }

    fn entry(&self, t: TypeId) -> Option<&TypeDef> {
        t.checked_sub(FIRST_ENTRY)
            .and_then(|i| self.types.get(i as usize))
    }

    /// The type `t` (`params` are the names of the type parameters of the declaration it is in).
    fn ty(&self, t: TypeId, params: &[Shared<str>]) -> Ty {
        if let Some(b) = BUILTIN.get(t as usize) {
            return b.clone();
        }
        let ty = |t: TypeId| self.ty(t, params);
        let tys = |ts: &[TypeId]| {
            ts.iter()
                .map(|t| self.ty(*t, params))
                .collect::<Shared<[Ty]>>()
        };
        match self.entry(t) {
            Some(TypeDef::Struct { path, name, .. }) => {
                Ty::Struct(join(self.s(*path), self.s(*name)).into(), Shared::default())
            }
            Some(TypeDef::Enum { path, name, .. }) => {
                Ty::Enum(join(self.s(*path), self.s(*name)).into(), Shared::default())
            }
            Some(TypeDef::List(e)) => Ty::list(ty(*e)),
            Some(TypeDef::Option(e)) => Ty::option(ty(*e)),
            Some(TypeDef::Map(k, v)) => Ty::map(ty(*k), ty(*v)),
            Some(TypeDef::Result(k, v)) => Ty::result(ty(*k), ty(*v)),
            Some(TypeDef::Tuple(ts)) => Ty::Tuple(tys(ts)),
            Some(TypeDef::Fn { params: ps, ret }) => Ty::Fn(tys(ps), Shared::new(ty(*ret))),
            Some(TypeDef::Label { params: ps, ret }) => Ty::Label(tys(ps), Shared::new(ty(*ret))),
            Some(TypeDef::Dyn { path, name }) => Ty::Dyn(join(self.s(*path), self.s(*name)).into()),
            Some(TypeDef::Param(i)) => params
                .get(*i as usize)
                .map_or(Ty::Unit, |n| Ty::Param(n.clone())),
            Some(TypeDef::Handle { kind, elem }) => Ty::Struct(
                HANDLES[usize::from(*kind)].into(),
                [ty(*elem)].into_iter().collect(),
            ),
            Some(TypeDef::Apply { decl, args }) => match self.ty(*decl, params) {
                Ty::Struct(n, _) => Ty::Struct(n, tys(args)),
                Ty::Enum(n, _) => Ty::Enum(n, tys(args)),
                other => other,
            },
            None => Ty::Unit,
        }
    }

    /// The type `t` of a saved local variable or channel. `None` if it is not an id of the table or holds a type parameter.
    pub(crate) fn local_ty(&self, t: TypeId) -> Option<Ty> {
        let known = (t as usize) < BUILTIN.len()
            || t.checked_sub(FIRST_ENTRY)
                .is_some_and(|i| (i as usize) < self.types.len());
        (known && !self.has_param(t)).then(|| self.ty(t, &[]))
    }

    /// The declarations, as the core holds them (with the constraints of type parameters by name only).
    pub(crate) fn decls(&self) -> Vec<TypeDecl> {
        self.types
            .iter()
            .filter_map(|t| {
                let (path, name, flags, params) = match t {
                    TypeDef::Struct {
                        path,
                        name,
                        flags,
                        params,
                        ..
                    }
                    | TypeDef::Enum {
                        path,
                        name,
                        flags,
                        params,
                        ..
                    } => (path, name, flags, params),
                    _ => return None,
                };
                let names: Vec<Shared<str>> =
                    params.iter().map(|p| self.s(p.name).into()).collect();
                let all: Vec<TypeParam> = params
                    .iter()
                    .map(|p| {
                        TypeParam::new(
                            self.s(p.name),
                            p.bounds
                                .iter()
                                .map(|(a, b)| {
                                    let full = join(self.s(*a), self.s(*b));
                                    Constraint::from_name(&full).unwrap_or(Constraint::Trait(full))
                                })
                                .collect(),
                        )
                    })
                    .collect();
                let kind = match t {
                    TypeDef::Struct { fields, .. } => TypeKind::Struct {
                        fields: fields
                            .iter()
                            .map(|f| (self.s(f.name).into(), self.ty(f.ty, &names)))
                            .collect(),
                    },
                    TypeDef::Enum { variants, .. } => TypeKind::Enum {
                        variants: variants
                            .iter()
                            .map(|v| VariantDecl {
                                name: self.s(v.name).into(),
                                args: v.fields.iter().map(|f| self.ty(f.ty, &names)).collect(),
                                fields: (v.shape == SHAPE_NAMED).then(|| {
                                    v.fields.iter().map(|f| self.s(f.name).into()).collect()
                                }),
                            })
                            .collect(),
                    },
                    _ => return None,
                };
                let written = all.iter().take_while(|p| !p.name.contains("::")).count();
                let params = all[..written].to_vec();
                let mut owners: Vec<Shared<str>> = params.iter().map(|p| p.name.clone()).collect();
                let mut projections = Vec::new();
                for p in &all[written..] {
                    let owner = p
                        .name
                        .rsplit_once("::")
                        .and_then(|(o, _)| owners.iter().position(|n| **n == *o))?;
                    owners.push(p.name.clone());
                    projections.push(crate::value::Projection {
                        param: p.clone(),
                        owner: owner as u32,
                        entries: Vec::new(),
                    });
                }
                Some(TypeDecl {
                    name: join(self.s(*path), self.s(*name)).into(),
                    params,
                    kind,
                    evolution: crate::value::evolution::Evolution {
                        host: *flags == 1,
                        ..Default::default()
                    },
                    projections,
                })
            })
            .collect()
    }

    /// The saved declarations that scripts declare (name and shape), as compared with the current declarations on load.
    /// The built-in ones (without a module) are left out: they are the same in every program. So are the declarations
    /// that neither the variables' types nor the entries `used` (ids that value nodes point at) can reach: no saved
    /// value holds them, so their changes do not matter to the load.
    pub(crate) fn signatures(&self, used: &BTreeSet<TypeId>) -> Vec<(String, String)> {
        let reached = self.reached(used);
        self.decls()
            .into_iter()
            .enumerate()
            .filter(|(i, t)| reached[*i] && t.name.contains(crate::base::ident::PATH_SEP))
            .map(|(_, t)| (t.name.to_string(), t.signature()))
            .collect()
    }

    fn reached(&self, used: &BTreeSet<TypeId>) -> Vec<bool> {
        let mut seen = alloc::vec![false; self.types.len()];
        let mut stack: Vec<TypeId> = self.vars.iter().map(|v| v.ty).collect();
        stack.extend(used);
        while let Some(id) = stack.pop() {
            let Some(i) = id.checked_sub(FIRST_ENTRY).map(|i| i as usize) else {
                continue;
            };
            let Some(t) = self.types.get(i) else {
                continue;
            };
            if core::mem::replace(&mut seen[i], true) {
                continue;
            }
            match t {
                TypeDef::Struct { fields, .. } => stack.extend(fields.iter().map(|f| f.ty)),
                TypeDef::Enum { variants, .. } => {
                    stack.extend(variants.iter().flat_map(|v| v.fields.iter().map(|f| f.ty)));
                }
                TypeDef::List(a) | TypeDef::Option(a) | TypeDef::Handle { elem: a, .. } => {
                    stack.push(*a);
                }
                TypeDef::Map(a, b) | TypeDef::Result(a, b) => stack.extend([*a, *b]),
                TypeDef::Tuple(ts) => stack.extend(ts),
                TypeDef::Apply { decl, args } => {
                    stack.push(*decl);
                    stack.extend(args);
                }
                TypeDef::Fn { params, ret } | TypeDef::Label { params, ret } => {
                    stack.extend(params);
                    stack.push(*ret);
                }
                TypeDef::Param(_) | TypeDef::Dyn { .. } => {}
            }
        }
        seen
    }

    /// The variables (full name, type, declared by the host), in table order.
    pub(crate) fn vars(&self) -> Vec<(String, Ty, bool)> {
        self.vars
            .iter()
            .map(|v| {
                (
                    join(self.s(v.path), self.s(v.name)),
                    self.ty(v.ty, &[]),
                    v.flags & 1 != 0,
                )
            })
            .collect()
    }

    /// The shapes of the declarations, for the value nodes.
    pub(crate) fn shapes(&self) -> Shapes {
        let decls: Vec<DeclShape> = self
            .types
            .iter()
            .map_while(|t| match t {
                TypeDef::Struct {
                    path, name, fields, ..
                } => Some(DeclShape {
                    name: join(self.s(*path), self.s(*name)).into(),
                    fields: fields.iter().map(|f| self.s(f.name).into()).collect(),
                    variants: None,
                }),
                TypeDef::Enum {
                    path,
                    name,
                    variants,
                    ..
                } => Some(DeclShape {
                    name: join(self.s(*path), self.s(*name)).into(),
                    fields: Shared::default(),
                    variants: Some(
                        variants
                            .iter()
                            .map(|v| VariantShape {
                                name: self.s(v.name).into(),
                                n: v.fields.len() as u32,
                                names: (v.shape == SHAPE_NAMED).then(|| {
                                    v.fields.iter().map(|f| self.s(f.name).into()).collect()
                                }),
                            })
                            .collect(),
                    ),
                }),
                _ => None,
            })
            .collect();
        let by_name = decls
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.to_string(), i as u32))
            .collect();
        Shapes {
            decls,
            by_name,
            dyn_names: [Shared::from("value"), Shared::from("table")]
                .into_iter()
                .collect(),
        }
    }
}

/// The shape of a declaration.
#[derive(Debug, Clone, PartialEq)]
struct DeclShape {
    name: Shared<str>,
    /// The fields of a `struct`.
    fields: Shared<[Shared<str>]>,
    /// The variants of an `enum`.
    variants: Option<Vec<VariantShape>>,
}

#[derive(Debug, Clone, PartialEq)]
struct VariantShape {
    name: Shared<str>,
    n: u32,
    names: Option<Shared<[Shared<str>]>>,
}

/// The declarations of a table, by position and by name: turns the `struct` and `enum` nodes of values between the names
/// the core holds and the table's ids.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shapes {
    decls: Vec<DeclShape>,
    by_name: HashMap<String, u32>,
    dyn_names: Shared<[Shared<str>]>,
}

use crate::value::saved::{SavedNode, SavedValue};

/// Adds the entries the nodes of `v` (in the form in bytes) point at.
pub(crate) fn used_ids(v: &SavedValue, out: &mut BTreeSet<TypeId>) {
    for node in &v.0 {
        if let SavedNode::StructRef { ty } | SavedNode::EnumRef { ty, .. } = node {
            out.insert(*ty);
        }
    }
}

impl Shapes {
    /// Turns the nodes into the form in bytes (ids into the table). `false` if a value has a type that is not in the
    /// table.
    pub(crate) fn to_ids(&self, v: &mut SavedValue) -> bool {
        for node in &mut v.0 {
            let new = match node {
                SavedNode::Struct { ty, names } if **ty == *crate::value::DYN_TABLE_TYPE => {
                    if names.len() != 2 {
                        return false;
                    }
                    SavedNode::Dyn
                }
                SavedNode::Struct { ty, names } => {
                    let Some(&i) = self.by_name.get(&**ty) else {
                        return false;
                    };
                    if self.decls[i as usize].fields[..] != names[..] {
                        return false;
                    }
                    SavedNode::StructRef {
                        ty: FIRST_ENTRY + i,
                    }
                }
                SavedNode::Enum { ty, variant, .. } | SavedNode::EnumNamed { ty, variant, .. } => {
                    let Some(&i) = self.by_name.get(&**ty) else {
                        return false;
                    };
                    let Some(vs) = &self.decls[i as usize].variants else {
                        return false;
                    };
                    let Some(at) = vs.iter().position(|x| *x.name == **variant) else {
                        return false;
                    };
                    SavedNode::EnumRef {
                        ty: FIRST_ENTRY + i,
                        variant: at as u32,
                    }
                }
                _ => continue,
            };
            *node = new;
        }
        true
    }

    /// Turns the nodes read from bytes back into the form the core holds. `false` if broken (a node with a name, or an id
    /// that does not name a declaration of the right kind).
    pub(crate) fn to_names(&self, v: &mut SavedValue) -> bool {
        for node in &mut v.0 {
            let new = match node {
                SavedNode::Struct { .. } | SavedNode::Enum { .. } | SavedNode::EnumNamed { .. } => {
                    return false;
                }
                SavedNode::Dyn => SavedNode::Struct {
                    ty: crate::value::DYN_TABLE_TYPE.into(),
                    names: self.dyn_names.clone(),
                },
                SavedNode::StructRef { ty } => {
                    let Some(d) = ty
                        .checked_sub(FIRST_ENTRY)
                        .and_then(|i| self.decls.get(i as usize))
                        .filter(|d| d.variants.is_none())
                    else {
                        return false;
                    };
                    SavedNode::Struct {
                        ty: d.name.clone(),
                        names: d.fields.clone(),
                    }
                }
                SavedNode::EnumRef { ty, variant } => {
                    let Some(d) = ty
                        .checked_sub(FIRST_ENTRY)
                        .and_then(|i| self.decls.get(i as usize))
                    else {
                        return false;
                    };
                    let Some(v) = d.variants.as_ref().and_then(|vs| vs.get(*variant as usize))
                    else {
                        return false;
                    };
                    match &v.names {
                        Some(names) => SavedNode::EnumNamed {
                            ty: d.name.clone(),
                            variant: v.name.clone(),
                            names: names.clone(),
                        },
                        None => SavedNode::Enum {
                            ty: d.name.clone(),
                            variant: v.name.clone(),
                            n: v.n,
                        },
                    }
                }
                _ => continue,
            };
            *node = new;
        }
        true
    }
}

/// The schema of one kind of data (saves or persistent data) of a program: the table, its bytes and hash, and its
/// declarations by name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Schema {
    pub table: SchemaTable,
    pub bytes: Vec<u8>,
    pub hash: u64,
    pub shapes: Shapes,
    /// The host-declared variables in the table (name and type), to tell whether a VM's registry has the same ones.
    pub host_vars: Vec<(String, Ty)>,
    /// The ids of the types of the labels' local variables (only in the schema of a program).
    pub local_ids: HashMap<Ty, TypeId>,
    /// A type of the program named a type parameter or a declaration that is not there (a broken program read from
    /// bytes; [`crate::Program::from_bytes`] rejects it).
    pub broken: bool,
}

impl Schema {
    pub(crate) fn new(
        types: &[TypeDecl],
        host_types: usize,
        vars: &[VarEntry<'_>],
        locals: &[&Ty],
        packages: &[(String, u32)],
    ) -> Schema {
        let (table, local_ids, broken) =
            SchemaTable::build(types, host_types, vars, locals, packages);
        let bytes = table.to_bytes();
        Schema {
            local_ids,
            broken,
            hash: fnv1a(&bytes),
            shapes: table.shapes(),
            host_vars: vars
                .iter()
                .filter(|v| v.host)
                .map(|v| (v.name.to_string(), v.ty.clone()))
                .collect(),
            table,
            bytes,
        }
    }
}

impl Schema {
    /// The schema of a table read from bytes (its bytes are not kept).
    pub(crate) fn read(table: SchemaTable, hash: u64) -> Schema {
        Schema {
            shapes: table.shapes(),
            host_vars: Vec::new(),
            local_ids: HashMap::default(),
            broken: false,
            table,
            bytes: Vec::new(),
            hash,
        }
    }
}

/// The schemas of a program: of saves and of persistent data.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Schemas {
    pub save: Option<Schema>,
    pub persistent: Option<Schema>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table with a struct whose field has the type of the last of `rest`, and a variable of that struct.
    fn table(rest: Vec<TypeDef>) -> SchemaTable {
        let field = FieldDef {
            name: 2,
            ty: FIRST_ENTRY + rest.len() as TypeId,
        };
        let mut types = vec![TypeDef::Struct {
            path: 0,
            name: 1,
            flags: 0,
            params: Vec::new(),
            fields: vec![field],
        }];
        types.extend(rest);
        SchemaTable {
            strings: ["", "Item", "x"].map(String::from).to_vec(),
            types,
            vars: vec![VarDef {
                path: 0,
                name: 2,
                ty: FIRST_ENTRY,
                flags: 0,
            }],
            packages: Vec::new(),
        }
    }

    // @spec: schema-table.check.type-ids
    #[test]
    fn a_table_whose_types_go_round_in_circles_is_refused() {
        let first = FIRST_ENTRY + 1;
        assert!(table(vec![TypeDef::List(0)]).valid());
        assert!(!table(vec![TypeDef::List(first)]).valid());
        assert!(!table(vec![TypeDef::List(first + 1), TypeDef::Option(first)]).valid());
    }

    #[test]
    fn a_table_with_a_type_too_large_to_build_is_refused() {
        let pairs = |n: TypeId| {
            let pair = |i| TypeDef::Tuple(vec![FIRST_ENTRY + i; 2]);
            table((0..n).map(pair).collect())
        };
        assert!(pairs(5).valid());
        assert!(!pairs(30).valid());
    }

    // @spec: schema-table.check.apply
    #[test]
    fn a_type_parameter_is_only_in_a_declaration_that_has_it() {
        let param = vec![TypeDef::Param(0), TypeDef::List(FIRST_ENTRY + 1)];
        let mut t = table(param);
        assert!(!t.valid());
        let TypeDef::Struct { params, .. } = &mut t.types[0] else {
            unreachable!()
        };
        params.push(ParamDef {
            name: 1,
            bounds: Vec::new(),
        });
        t.vars.clear();
        assert!(t.valid());
    }

    // @spec: schema-table.check.postcard
    #[test]
    fn the_bytes_are_read_only_when_they_are_used_up_exactly() {
        let bytes = table(vec![TypeDef::List(0)]).to_bytes();
        assert!(SchemaTable::read(&bytes).is_some());
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(SchemaTable::read(&longer).is_none());
        assert!(SchemaTable::read(&bytes[..bytes.len() - 1]).is_none());
    }

    // @spec: schema-table.check.strings schema-table.empty-string
    #[test]
    fn the_first_string_is_empty_and_no_string_is_written_twice() {
        let mut t = table(vec![TypeDef::List(0)]);
        t.strings[0] = "a".into();
        assert!(!t.valid());

        let mut t = table(vec![TypeDef::List(0)]);
        t.strings.push("x".into());
        assert!(!t.valid());

        // A string or a type that is not in the table
        let mut t = table(vec![TypeDef::List(0)]);
        t.vars[0].name = 9;
        assert!(!t.valid());
        assert!(!table(vec![TypeDef::List(FIRST_ENTRY + 9)]).valid());
        assert!(!table(vec![TypeDef::List(8)]).valid());
    }

    // @spec: schema-table.check.names
    #[test]
    fn names_are_not_empty_and_flags_have_known_values() {
        let mut t = table(vec![TypeDef::List(0)]);
        t.vars[0].name = 0;
        assert!(!t.valid());

        let mut t = table(vec![TypeDef::List(0)]);
        let TypeDef::Struct { name, .. } = &mut t.types[0] else {
            unreachable!()
        };
        *name = 0;
        assert!(!t.valid());

        let mut t = table(vec![TypeDef::List(0)]);
        let TypeDef::Struct { flags, .. } = &mut t.types[0] else {
            unreachable!()
        };
        *flags = 2;
        assert!(!t.valid());
    }

    // @spec: schema-table.check.duplicates
    #[test]
    fn a_declaration_a_variable_or_a_field_is_not_written_twice() {
        let mut t = table(vec![TypeDef::List(0)]);
        t.vars.push(t.vars[0].clone());
        assert!(!t.valid());

        let mut t = table(vec![TypeDef::List(0)]);
        let TypeDef::Struct { fields, .. } = &mut t.types[0] else {
            unreachable!()
        };
        fields.push(FieldDef { name: 2, ty: 0 });
        assert!(!t.valid());

        let mut t = table(vec![TypeDef::List(0)]);
        let again = t.types[0].clone();
        t.types.push(again);
        assert!(!t.valid());
    }

    // @spec: schema-table.check.depth
    #[test]
    fn a_type_nested_too_deep_is_refused() {
        let lists = |n: TypeId| {
            let list = |i| TypeDef::List(if i == 0 { 0 } else { FIRST_ENTRY + i });
            table((0..n).map(list).collect())
        };
        assert!(lists(MAX_TYPE_DEPTH - 2).valid());
        assert!(!lists(MAX_TYPE_DEPTH + 2).valid());
    }

    // @spec: schema-table.check.duplicates
    #[test]
    fn a_type_of_the_host_and_one_of_the_scripts_with_the_same_name_are_told_apart() {
        let decl = |flags: u8, field: StrId| TypeDef::Struct {
            path: 1,
            name: 2,
            flags,
            params: Vec::new(),
            fields: vec![FieldDef { name: field, ty: 0 }],
        };
        let table = |a: u8, b: u8| SchemaTable {
            strings: ["", "gfx", "Shape", "x", "y"].map(String::from).to_vec(),
            types: vec![decl(a, 3), decl(b, 4)],
            vars: Vec::new(),
            packages: Vec::new(),
        };
        let read = |t: SchemaTable| SchemaTable::read(&postcard::to_allocvec(&t).unwrap());
        // As Yomi 0.5.1 wrote them
        let decls = read(table(1, 0)).unwrap().decls();
        let names: Vec<&str> = decls.iter().map(|d| &*d.name).collect();
        assert_eq!(names, ["gfx::Shape", "crate::gfx::Shape"]);
        assert!(decls[0].evolution.host && !decls[1].evolution.host);
        // Two of the same kind are broken
        assert!(read(table(0, 0)).is_none());
        assert!(read(table(1, 1)).is_none());
    }
}
