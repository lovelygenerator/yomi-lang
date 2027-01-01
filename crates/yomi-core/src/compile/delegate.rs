//! Delegation of trait implementations (`impl Trait for Wrapper by self.inner`): before the declarations are made, each
//! method of the trait that the `impl` does not write gets a body that calls the field's method of the same name.

mod names;

use super::*;
use crate::compile::expr::operators::OpTrait;
use crate::syntax::ast::{
    BinOp, Expr, FieldInit, IfCond, IfExpr, ImplDecl, LabelDecl, MethodAst, Module, Param, Sep,
    Src, Stmt, TailLine, TraitDecl, TyName, TypeParamAst, TypeRef, UnOp, ValueBlock,
};

use names::{Args, Kind, args_of, put, seen};
pub(super) use names::{Names, seen_from};

/// Gives the delegating `impl`s of the modules their passed-on methods. Only the modules that change are returned (the
/// others are `None`).
pub(super) fn expand(names: &Names<'_>) -> Vec<Option<Module>> {
    let mut out: Vec<Option<Module>> = vec![None; names.asts.len()];
    for (m, ast) in names.asts.iter().enumerate().take(names.modules.len()) {
        if !ast.impls.iter().any(|d| d.by.is_some()) {
            continue;
        }
        let mut copy = (*ast).clone();
        for i in 0..copy.impls.len() {
            let Some((field, at)) = copy.impls[i].by.clone() else {
                continue;
            };
            let place = Place {
                names,
                module: m,
                field: &field,
                target: &ast.impls[i].target.name,
                at,
                shape: names.field(m, &copy.impls[i].target, &field),
            };
            let builtin = find_trait(names, m, &copy.impls[i].trait_name).is_none();
            if builtin && let Some(op) = OpTrait::from_name(&copy.impls[i].trait_name) {
                if let Some(output) = op_output(names, m, &copy.impls[i], op, MAX_CHAIN) {
                    copy.impls[i]
                        .outputs
                        .push(("Output".to_string(), output, at));
                }
                let d = copy.impls[i].clone();
                if d.methods.iter().any(|x| x.name == op.method()) {
                    continue;
                }
                let (method, decl) = pass_on_op(&d, op, &place);
                copy.fns.push(decl);
                copy.impls[i].methods.push(MethodAst {
                    body: Some(copy.fns.len() - 1),
                    ..method
                });
                continue;
            }
            let Some(wanted) = trait_methods(names, m, &copy.impls[i]) else {
                continue;
            };
            let copied = copied_outputs(names, m, &copy.impls[i], MAX_CHAIN);
            copy.impls[i].outputs.extend(copied);
            let d = copy.impls[i].clone();
            let trait_base = d.trait_name.rsplit("::").next().unwrap_or(&d.trait_name);
            let mut added = Vec::new();
            let mut blocked = Vec::new();
            for w in wanted {
                if d.methods.iter().any(|x| x.name == w.name) {
                    continue;
                }
                // `check_impls` reports a method that cannot be passed on (and has no body in the trait)
                if let Some(reason) = cannot_pass_on(&w, &place) {
                    blocked.push((w.name.clone(), reason));
                    continue;
                }
                let compare = match (builtin, trait_base, w.name.as_str()) {
                    (true, "Eq", "eq") => Some(BinOp::Eq),
                    (true, "Ord", "cmp") => Some(BinOp::Lt),
                    _ => None,
                };
                let (method, decl) = pass_on(&d, w, &place, compare);
                copy.fns.push(decl);
                added.push(MethodAst {
                    body: Some(copy.fns.len() - 1),
                    ..method
                });
            }
            copy.impls[i].methods.extend(added);
            copy.impls[i].blocked = blocked;
        }
        out[m] = Some(copy);
    }
    out
}

/// Where a delegating `impl` passes its methods on: the field, the position of `by`, and the field's type with the
/// number of fields of the `impl`'s type (when the type is a `struct` found here).
struct Place<'a> {
    names: &'a Names<'a>,
    /// The module of the `impl`.
    module: usize,
    field: &'a str,
    /// The `impl`'s type as written (for a struct literal of it).
    target: &'a str,
    at: Pos,
    shape: Option<(TyName, usize)>,
}

impl Place<'_> {
    /// The field's type as a path for a call of its function. `None` when it is not known here, or its name in this module
    /// is not that type (the `impl`'s type is another module's).
    fn field_type(&self) -> Option<&str> {
        let (ty, _) = self.shape.as_ref()?;
        if seen_from(&ty.name).is_none() {
            return Some(&ty.name);
        }
        let written = ty.args.first()?;
        let key = |t| self.names.type_key(self.module, t);
        (key(written) == key(ty)).then_some(&written.name)
    }
}

/// How many delegating `impl`s one is passed through for a type it does not write (`Outer` by `Wrap` by `Inner`).
const MAX_CHAIN: usize = 32;

/// The associated types (`type Item = int`) that a delegating `impl` of module `m` does not write, taken from the `impl`
/// of the same trait for the field's type. A type left out where the field's type is a type parameter, or has no such
/// `impl` here, stays missing (the declarations report it).
fn copied_outputs(
    names: &Names<'_>,
    m: usize,
    d: &ImplDecl,
    chain: usize,
) -> Vec<(String, TyName, Pos)> {
    let Some((field, at)) = &d.by else {
        return Vec::new();
    };
    let wanted: Vec<&str> = match find_trait(names, m, &d.trait_name) {
        Some((tm, t)) => {
            let all = names.asts[tm].traits[t].assoc_types.iter();
            all.map(|a| a.name.as_str()).collect()
        }
        None if d.trait_name == "Iterator" => vec!["Item"],
        None => Vec::new(),
    };
    let missing: Vec<&str> = wanted
        .into_iter()
        .filter(|n| !d.outputs.iter().any(|(o, _, _)| o == n))
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let Some((field_ty, _)) = names.field(m, &d.target, field) else {
        return Vec::new();
    };
    let trait_key = names.trait_key(m, &d.trait_name);
    let Some((from, source)) = impls(names).find(|&(n, x)| {
        x.trait_args.len() == d.trait_args.len()
            && names.trait_key(n, &x.trait_name) == trait_key
            && names.type_key(n, &x.target) == names.type_key(m, &field_ty)
            && (x.trait_args.iter().zip(&d.trait_args)).all(|(a, b)| names.same((n, a), (m, b)))
    }) else {
        return Vec::new();
    };
    let more = match chain.checked_sub(1) {
        Some(chain) => copied_outputs(names, from, source, chain),
        None => Vec::new(),
    };
    let given: Vec<_> = source.outputs.iter().chain(&more).collect();
    let map = impl_args(names, (from, source), (m, &field_ty));
    missing
        .into_iter()
        .filter_map(|n| {
            let (_, ty, _) = given.iter().find(|(o, _, _)| o == n)?;
            let mut ty = seen(put(ty.clone(), &map), from, m);
            set_pos(&mut ty, *at);
            Some((n.to_string(), ty, *at))
        })
        .collect()
}

/// The `impl`s of the modules, each with its module.
fn impls<'a>(names: &Names<'a>) -> impl Iterator<Item = (usize, &'a ImplDecl)> {
    let all = names.asts.iter().enumerate();
    all.flat_map(|(n, a)| a.impls.iter().map(move |x| (n, x)))
}

/// What the type parameters of the `impl` `x` of module `from` and `Self` are for the type `ty` of module `m`.
fn impl_args(names: &Names<'_>, (from, x): (usize, &ImplDecl), (m, ty): (usize, &TyName)) -> Args {
    let own = |n: &str| x.type_params.iter().find(|p| p.name == n).cloned();
    let params: Option<Vec<TypeParamAst>> = x.target.args.iter().map(|a| own(&a.name)).collect();
    let (of, settled) = names.settle(m, ty);
    let mut map = args_of(&params.unwrap_or_default(), &settled.args, of, from);
    map.insert("Self".to_string(), seen(ty.clone(), m, from));
    map
}

/// The methods of the trait of `d`, with the types written as the `impl` would write them (`Self` is the type of the
/// `impl`, and the trait's type parameters are the types after its name). `None` when the trait is not found here (the
/// declarations report it).
fn trait_methods(names: &Names<'_>, m: usize, d: &ImplDecl) -> Option<Vec<MethodAst>> {
    let Some((tm, t)) = find_trait(names, m, &d.trait_name) else {
        let mut all = builtin_methods(&d.trait_name)?;
        for w in &mut all {
            if let Some(r) = &mut w.ret {
                put_types(r, &Args::default(), &d.target);
            }
        }
        return Some(all);
    };
    let decl: &TraitDecl = &names.asts[tm].traits[t];
    let args = d.trait_args.iter().map(|a| seen(a.clone(), m, tm));
    let map: Args = decl
        .type_params
        .iter()
        .map(|(n, _)| n.clone())
        .zip(args)
        .collect();
    let target = seen(d.target.clone(), m, tm);
    let there = |t: &mut TyName| {
        put_types(t, &map, &target);
        *t = seen(core::mem::take(t), tm, m);
    };
    Some(
        decl.methods
            .iter()
            .filter(|x| !x.is_const)
            .map(|x| {
                let mut method = x.clone();
                method.params.iter_mut().for_each(|p| there(&mut p.ty));
                method.ret.iter_mut().for_each(there);
                for tp in &mut method.type_params {
                    names.seen_bounds(tp, &map, tm, m);
                }
                method
            })
            .collect(),
    )
}

/// The trait `name` as module `m` sees it: the module that declares it, and which of its traits it is. A name that leads
/// to no trait is taken as the trait of that name when only one module has one.
fn find_trait(names: &Names<'_>, m: usize, name: &str) -> Option<(usize, usize)> {
    let of = |mi: usize, t: &str| {
        let i = names.asts[mi].traits.iter().position(|x| x.name == t)?;
        Some((mi, i))
    };
    if let Some((mi, t)) = names.find(m, Kind::Trait, name) {
        return of(mi, &t);
    }
    if name.contains("::") {
        return None;
    }
    let mut all = (0..names.modules.len()).filter_map(|mi| of(mi, name));
    match (all.next(), all.next()) {
        (Some(found), None) => Some(found),
        _ => None,
    }
}

/// The methods of the traits built into the language, as an `impl` writes them.
fn builtin_methods(name: &str) -> Option<Vec<MethodAst>> {
    let ty = |name: &str, args: Vec<TyName>| TyName {
        name: name.to_string(),
        args,
        pos: Pos::default(),
    };
    let me = || ty("Self", Vec::new());
    let other = |t: TyName| Param {
        name: "other".to_string(),
        pos: Pos::default(),
        mut_ref: None,
        mutable: None,
        amp: None,
        ty: t,
        default: None,
    };
    let method = |name: &str, has_self: bool, params: Vec<Param>, ret: TyName| MethodAst {
        name: name.to_string(),
        pos: Pos::default(),
        has_self,
        type_params: Vec::new(),
        self_mut: None,
        self_mutable: None,
        params,
        ret: Some(ret),
        body: None,
        is_const: false,
    };
    let one = |m: MethodAst| Some(vec![m]);
    match name {
        "Display" => one(method("fmt", true, Vec::new(), ty("str", Vec::new()))),
        "Iterator" => {
            let mut next = method(
                "next",
                true,
                Vec::new(),
                ty("Option", vec![ty("Self::Item", Vec::new())]),
            );
            next.self_mut = Some(Pos::default());
            one(next)
        }
        "Eq" => one(method(
            "eq",
            true,
            vec![other(me())],
            ty("bool", Vec::new()),
        )),
        "Ord" => one(method(
            "cmp",
            true,
            vec![other(me())],
            ty("Ordering", Vec::new()),
        )),
        "Default" => one(method("default", false, Vec::new(), me())),
        _ => None,
    }
}

/// Whether a call of the field's method can stand for the method. It takes `self`, or the field's type is known and
/// either the result is not `Self` or the field is the type's only field (`Default::default()` is
/// `Self { inner: Inner::default() }`). A parameter and the result may be `Self` itself (given the field of the argument,
/// and made again around the field's result), not a type that holds it (`Option<Self>`), and no parameter rewrites the
/// caller's place.
fn cannot_pass_on(m: &MethodAst, place: &Place<'_>) -> Option<&'static str> {
    let ok = |t: &TyName| is_self(t) || !names_self(t);
    if m.params.iter().any(|p| p.mut_ref.is_some()) {
        return Some("mut_param");
    }
    if !m.params.iter().all(|p| ok(&p.ty)) || !m.ret.as_ref().is_none_or(ok) {
        return Some("self_inside");
    }
    if m.has_self {
        return None;
    }
    if place.field_type().is_none() {
        return Some("no_field_type");
    }
    match &place.shape {
        Some((_, n)) if m.ret.as_ref().is_none_or(|r| !is_self(r)) || *n == 1 => None,
        Some(_) => Some("other_fields"),
        None => Some("no_field_type"),
    }
}

fn is_self(t: &TyName) -> bool {
    t.name == "Self" && t.args.is_empty()
}

fn names_self(t: &TyName) -> bool {
    t.name == "Self" || t.args.iter().any(names_self)
}

/// Puts the trait's type arguments and the type of the `impl` into a type written in the trait. `Self` stays (it is
/// checked by [`cannot_pass_on`]), and so does `Self::Item`.
fn put_types(t: &mut TyName, map: &Args, target: &TyName) {
    if t.args.is_empty()
        && let Some(to) = map.get(&t.name)
    {
        *t = TyName {
            pos: t.pos,
            ..to.clone()
        };
        return;
    }
    if let Some(name) = t.name.strip_prefix("Self::")
        && t.args.is_empty()
    {
        *t = TyName {
            name: format!("::{name}"),
            args: vec![TyName {
                pos: t.pos,
                ..target.clone()
            }],
            pos: t.pos,
        };
        return;
    }
    for a in &mut t.args {
        put_types(a, map, target);
    }
}

/// The method of the `impl` that calls the field's method (`self.inner.name(a, b)`, or `Inner::name(a, b)` without
/// `self`), and its body. An argument of type `Self` gives its field (`other.inner`), and a result of type `Self` is made
/// again around the field's result (`Self { inner: …, ..self }`). `compare` is for `Eq` and `Ord`, whose methods are
/// written as operators (`self.inner == other.inner`). Everything is placed at `by`.
fn pass_on(
    d: &ImplDecl,
    m: MethodAst,
    place: &Place<'_>,
    compare: Option<BinOp>,
) -> (MethodAst, LabelDecl) {
    let at = place.at;
    let returns_self = m.ret.as_ref().is_some_and(is_self);
    let args: Vec<Expr> = m
        .params
        .iter()
        .map(|p| {
            if is_self(&p.ty) {
                field_of(&p.name, place)
            } else {
                Expr::Name(p.name.clone(), at)
            }
        })
        .collect();
    let value = match compare {
        Some(BinOp::Eq) => binary(BinOp::Eq, field_of("self", place), args[0].clone(), at),
        Some(_) => ordering(field_of("self", place), args[0].clone(), at),
        None if m.has_self => Expr::Method(
            Box::new(field_of("self", place)),
            m.name.clone(),
            args,
            at,
            Sep::Dot,
        ),
        None => path_call(place.field_type().unwrap_or("Self"), &m.name, args, at),
    };
    let value = if returns_self {
        rewrap(value, m.has_self, place)
    } else {
        value
    };
    method_decl(d, m, at, value)
}

/// The operator method of a delegating `impl` of an operator trait (`self.inner + rhs.inner`, made again around the
/// result when `Output` is `Self`).
fn pass_on_op(d: &ImplDecl, op: OpTrait, place: &Place<'_>) -> (MethodAst, LabelDecl) {
    let at = place.at;
    let ty = |name: &str| TyName {
        name: name.to_string(),
        args: Vec::new(),
        pos: at,
    };
    let rhs_ty = d.trait_arg.clone().unwrap_or_else(|| ty("Self"));
    let mine = |t: &TyName| {
        is_self(t)
            || place
                .names
                .same((place.module, t), (place.module, &d.target))
    };
    let rhs_self = mine(&rhs_ty);
    let output = d
        .outputs
        .iter()
        .find(|(n, ..)| n == "Output")
        .map_or_else(|| ty("Self"), |(_, t, _)| t.clone());
    let rewraps = mine(&output);
    let mine = field_of("self", place);
    let value = if op.is_unary() {
        let u = match op {
            OpTrait::Neg => UnOp::Neg,
            OpTrait::Pos => UnOp::Pos,
            _ => UnOp::Not,
        };
        Expr::Unary(u, Box::new(mine), at)
    } else {
        let rhs = if rhs_self {
            field_of("rhs", place)
        } else {
            Expr::Name("rhs".to_string(), at)
        };
        binary(binary_op(op), mine, rhs, at)
    };
    let value = if rewraps {
        rewrap(value, true, place)
    } else {
        value
    };
    let params = if op.is_unary() {
        Vec::new()
    } else {
        vec![Param {
            name: "rhs".to_string(),
            pos: at,
            mut_ref: None,
            mutable: None,
            amp: None,
            ty: rhs_ty,
            default: None,
        }]
    };
    let m = MethodAst {
        name: op.method().to_string(),
        pos: at,
        has_self: true,
        type_params: Vec::new(),
        self_mut: None,
        self_mutable: None,
        params,
        ret: Some(output),
        body: None,
        is_const: false,
    };
    method_decl(d, m, at, value)
}

/// The `Output` that a delegating `impl` of an operator trait of module `m` leaves out: the field's `impl` of the same
/// operator gives it (`Self` when that is the field's own type), and `Self` when there is none (a built-in type:
/// `int + int` is `int`). `None` when the `impl` writes it.
fn op_output(
    names: &Names<'_>,
    m: usize,
    d: &ImplDecl,
    op: OpTrait,
    chain: usize,
) -> Option<TyName> {
    if d.outputs.iter().any(|(n, ..)| n == "Output") {
        return None;
    }
    let (field, at) = d.by.as_ref()?;
    let me = TyName {
        name: "Self".to_string(),
        args: Vec::new(),
        pos: *at,
    };
    let Some((field_ty, _)) = names.field(m, &d.target, field) else {
        return Some(me);
    };
    let field_key = names.type_key(m, &field_ty);
    let rhs = d.trait_arg.as_ref();
    let rhs_self = rhs.is_none_or(|t| is_self(t) || names.same((m, t), (m, &d.target)));
    let found = impls(names).find(|&(n, x)| {
        let own = |t: &TyName| is_self(t) || names.type_key(n, t) == field_key;
        x.trait_name == op.name()
            && names.type_key(n, &x.target) == field_key
            && match (&x.trait_arg, rhs_self) {
                (None, true) => true,
                (Some(t), true) => own(t),
                (Some(t), false) => {
                    rhs.is_some_and(|w| names.type_key(m, w) == names.type_key(n, t))
                }
                (None, false) => false,
            }
    });
    let Some((from, x)) = found else {
        return Some(me);
    };
    let copied = chain
        .checked_sub(1)
        .and_then(|chain| op_output(names, from, x, op, chain));
    let written = x.outputs.iter().find(|(n, ..)| n == "Output");
    match written.map(|(_, t, _)| t).or(copied.as_ref()) {
        Some(t) if !is_self(t) && names.type_key(from, t) != field_key => {
            let map = impl_args(names, (from, x), (m, &field_ty));
            let mut t = seen(put(t.clone(), &map), from, m);
            set_pos(&mut t, *at);
            Some(t)
        }
        _ => Some(me),
    }
}

fn binary_op(op: OpTrait) -> BinOp {
    match op {
        OpTrait::Add => BinOp::Add,
        OpTrait::Sub => BinOp::Sub,
        OpTrait::Mul => BinOp::Mul,
        OpTrait::Div => BinOp::Div,
        OpTrait::Rem => BinOp::Rem,
        OpTrait::BitAnd => BinOp::BitAnd,
        OpTrait::BitOr => BinOp::BitOr,
        OpTrait::BitXor => BinOp::BitXor,
        OpTrait::Shl => BinOp::Shl,
        _ => BinOp::Shr,
    }
}

fn binary(op: BinOp, a: Expr, b: Expr, at: Pos) -> Expr {
    Expr::Binary(op, Box::new(a), Box::new(b), at)
}

/// `name.field`.
fn field_of(name: &str, place: &Place<'_>) -> Expr {
    Expr::Field(
        Box::new(Expr::Name(name.to_string(), place.at)),
        place.field.to_string(),
        place.at,
        Sep::Dot,
    )
}

/// `Wrapper { field: value, ..self }` (without `..self` when the field is the only one, or there is no `self`).
fn rewrap(value: Expr, has_self: bool, place: &Place<'_>) -> Expr {
    let at = place.at;
    let more = place.shape.as_ref().is_none_or(|(_, n)| *n > 1);
    let (module, name) = match place.target.rsplit_once("::") {
        Some((m, n)) => (Some((m.to_string(), at)), n),
        None => (None, place.target),
    };
    Expr::StructLit(
        TypeRef {
            module,
            name: name.to_string(),
            pos: at,
        },
        vec![FieldInit {
            name: place.field.to_string(),
            pos: at,
            value,
            short: false,
        }],
        (has_self && more).then(|| Box::new(Expr::Name("self".to_string(), at))),
        at,
    )
}

/// `if a < b { Ordering::Less } else if a == b { Ordering::Equal } else { Ordering::Greater }` (`Ord`'s `cmp` is
/// written with the operators, which call the field's `cmp` and `eq`).
fn ordering(a: Expr, b: Expr, at: Pos) -> Expr {
    let block = |value: Expr| ValueBlock {
        stmts: Vec::new(),
        value: Some(value),
        pos: at,
        src: Src::default(),
    };
    let order = |v: &str| Expr::Qualified("Ordering".to_string(), v.to_string(), at);
    let equal = Expr::If(Box::new(IfExpr {
        cond: IfCond::Expr(binary(BinOp::Eq, a.clone(), b.clone(), at)),
        then: block(order("Equal")),
        otherwise: block(order("Greater")),
        pos: at,
    }));
    Expr::If(Box::new(IfExpr {
        cond: IfCond::Expr(binary(BinOp::Lt, a, b, at)),
        then: block(order("Less")),
        otherwise: block(equal),
        pos: at,
    }))
}

/// A call of a function of a type written as a path (`Inner::default()`, `shapes::Box::make(a)`, `T::default()`).
fn path_call(ty: &str, name: &str, args: Vec<Expr>, at: Pos) -> Expr {
    let segs: Vec<&str> = ty.split("::").collect();
    if let [one] = segs.as_slice() {
        return Expr::QueryCall(
            (*one).to_string(),
            name.to_string(),
            args,
            at,
            Box::default(),
        );
    }
    let mut e = Expr::Qualified(segs[0].to_string(), segs[1].to_string(), at);
    for seg in &segs[2..] {
        e = Expr::Field(Box::new(e), (*seg).to_string(), at, Sep::Path);
    }
    Expr::Method(Box::new(e), name.to_string(), args, at, Sep::Path)
}

/// The method of the `impl` with the body `value`, and the body as a `fn`. Everything is placed at `by`.
fn method_decl(d: &ImplDecl, mut m: MethodAst, at: Pos, value: Expr) -> (MethodAst, LabelDecl) {
    let at_ty = |t: &mut TyName| {
        set_pos(t, at);
        put_self(t, &d.target);
    };
    m.pos = at;
    for p in &mut m.params {
        p.pos = at;
        p.mutable = None;
        p.amp = None;
        p.default = None;
        at_ty(&mut p.ty);
    }
    if let Some(r) = &mut m.ret {
        at_ty(r);
    }
    m.self_mut = m.self_mut.map(|_| at);
    // The body only calls the field's method, so it never rewrites its own `mut self`
    m.self_mutable = None;
    let own: Vec<TypeParamAst> = m.type_params.clone();
    let mut params = Vec::new();
    if m.has_self {
        params.push(Param {
            name: "self".to_string(),
            pos: at,
            mut_ref: m.self_mut,
            mutable: m.self_mutable,
            amp: None,
            ty: TyName {
                pos: at,
                ..d.target.clone()
            },
            default: None,
        });
    }
    params.extend(m.params.iter().cloned());
    let decl = LabelDecl {
        name: format!(
            "{}.{}.{}",
            d.target.name,
            d.trait_name.strip_prefix("self::").unwrap_or(&d.trait_name),
            m.name
        ),
        type_params: d.type_params.iter().chain(&own).cloned().collect(),
        params,
        ret: m.ret.clone(),
        yields: None,
        body: vec![Stmt::Tail(Box::new(TailLine {
            stmt: call_stmt(&value, at),
            expr: value,
            semi: false,
        }))],
        pos: at,
        infix: None,
        const_fn: None,
    };
    m.body = None;
    (m, decl)
}

/// The call of the field's method as a statement (for a method without a return value). `None` for an operator.
fn call_stmt(value: &Expr, at: Pos) -> Option<Stmt> {
    let (ty, name, args) = match value {
        Expr::Method(_, _, _, _, Sep::Dot) => return Some(Stmt::MethodCall(value.clone(), at)),
        Expr::Method(ty, name, args, ..) => (crate::syntax::canon::expr(ty), name, args),
        Expr::QueryCall(ty, name, args, ..) => (ty.clone(), name, args),
        _ => return None,
    };
    Some(Stmt::Command(CommandCall {
        name: format!("{ty}::{name}"),
        args: args.clone(),
        id: None,
        question: false,
        pos: at,
        spans: Box::default(),
    }))
}

/// Writes the type of the `impl` for `Self` (in the types of a passed-on method).
fn put_self(t: &mut TyName, target: &TyName) {
    if is_self(t) {
        *t = TyName {
            pos: t.pos,
            ..target.clone()
        };
        return;
    }
    for a in &mut t.args {
        put_self(a, target);
    }
}

fn set_pos(t: &mut TyName, at: Pos) {
    t.pos = at;
    for a in &mut t.args {
        set_pos(a, at);
    }
}
