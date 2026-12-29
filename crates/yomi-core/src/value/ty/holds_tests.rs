//! Unit tests that the search for what a type holds matches a plain walk, through long chains and recursive types.

use super::*;

/// The walk with the type arguments put in and no cut-off, to compare with (it ends only for types that do not grow).
fn holds_plain(t: &Ty, types: &[TypeDecl], here: fn(&Ty) -> bool, seen: &mut Vec<Ty>) -> bool {
    if here(t) {
        return true;
    }
    match t {
        Ty::Fn(..) | Ty::Label(..) => false,
        Ty::Struct(..) | Ty::Enum(..) => {
            if seen.contains(t) {
                return false;
            }
            seen.push(t.clone());
            t.parts_in(types)
                .iter()
                .any(|p| holds_plain(p, types, here, seen))
        }
        _ => t.inner().any(|p| holds_plain(p, types, here, seen)),
    }
}

fn st(n: &str, args: Vec<Ty>) -> Ty {
    Ty::Struct(n.into(), args.into())
}

fn iter() -> Ty {
    st(ITER_TYPE, vec![Ty::Int])
}

fn decl(n: &str, params: &[&str], fields: Vec<Ty>) -> TypeDecl {
    TypeDecl {
        name: n.into(),
        params: params
            .iter()
            .map(|p| TypeParam {
                name: (*p).into(),
                constraints: Vec::new(),
            })
            .collect(),
        kind: TypeKind::Struct {
            fields: fields
                .into_iter()
                .enumerate()
                .map(|(i, t)| (format!("f{i}").into(), t))
                .collect(),
        },
        evolution: Default::default(),
        projections: Vec::new(),
    }
}

#[test]
fn an_iterator_at_the_end_of_a_long_chain_is_found() {
    // S0 holds S1, which holds S2, … and S40 holds an iterator
    let mut types: Vec<TypeDecl> = (0..40)
        .map(|i| {
            decl(
                &format!("m::S{i}"),
                &[],
                vec![st(&format!("m::S{}", i + 1), vec![])],
            )
        })
        .collect();
    types.push(decl("m::S40", &[], vec![iter()]));
    assert!(st("m::S0", vec![]).holds_iter(&types));
    types.pop();
    types.push(decl("m::S40", &[], vec![Ty::Int]));
    assert!(!st("m::S0", vec![]).holds_iter(&types));
}

#[test]
fn an_iterator_behind_many_field_types_is_found() {
    // W has 40 fields of different types; only the last one holds an iterator, a function and a fiber
    let mut types: Vec<TypeDecl> = (0..40)
        .map(|i| decl(&format!("m::F{i}"), &[], vec![Ty::Int, Ty::Str]))
        .collect();
    types.push(decl(
        "m::F40",
        &[],
        vec![
            iter(),
            Ty::Fn(vec![Ty::Int].into(), Shared::new(Ty::Int)),
            st(FIBER_TYPE, vec![]),
        ],
    ));
    types.push(decl(
        "m::W",
        &[],
        (0..=40).map(|i| st(&format!("m::F{i}"), vec![])).collect(),
    ));
    let w = st("m::W", vec![]);
    assert!(w.holds_iter(&types));
    assert!(w.holds_fn(&types));
    assert!(w.holds_handle(&types));
}

#[test]
fn growing_types_cycles_and_unused_parameters() {
    let types = vec![
        // Grows without end, and holds what it is given
        decl(
            "m::G",
            &["T"],
            vec![
                Ty::option(st("m::G", vec![Ty::list(Ty::Param("T".into()))])),
                Ty::Param("T".into()),
            ],
        ),
        // Grows without end and never holds what it is given
        decl(
            "m::P",
            &["T"],
            vec![Ty::option(st(
                "m::P",
                vec![Ty::list(Ty::Param("T".into()))],
            ))],
        ),
        // A and B lead to each other; B also holds an iterator
        decl("m::A", &[], vec![Ty::option(st("m::B", vec![]))]),
        decl("m::B", &[], vec![Ty::list(st("m::A", vec![])), iter()]),
        // C holds itself through the parameter of a box; only D's second field holds an iterator
        decl("m::Box", &["T"], vec![Ty::Param("T".into())]),
        decl(
            "m::C",
            &[],
            vec![st("m::Box", vec![st("m::C", vec![])]), st("m::D", vec![])],
        ),
        decl("m::D", &[], vec![Ty::Int, st("m::Box", vec![iter()])]),
        decl("m::E", &[], vec![st("m::Box", vec![st("m::E", vec![])])]),
    ];
    assert!(st("m::G", vec![iter()]).holds_iter(&types));
    assert!(!st("m::G", vec![Ty::Int]).holds_iter(&types));
    // An iterator written as a type argument counts, even where the type does not use it
    assert!(st("m::P", vec![iter()]).holds_iter(&types));
    // One that only a type argument's own fields hold does not, where the type does not use it
    assert!(!st("m::P", vec![st("m::A", vec![])]).holds_iter(&types));
    assert!(st("m::G", vec![st("m::A", vec![])]).holds_iter(&types));
    assert!(st("m::A", vec![]).holds_iter(&types));
    assert!(st("m::C", vec![]).holds_iter(&types));
    assert!(st("m::Box", vec![st("m::C", vec![])]).holds_iter(&types));
    assert!(!st("m::E", vec![]).holds_iter(&types));
    assert!(!st("m::Box", vec![st("m::E", vec![])]).holds_iter(&types));
}

#[test]
fn keys_through_growing_and_recursive_types() {
    let types = vec![
        // Each level wraps the type argument in one more tuple
        decl(
            "m::L",
            &["T"],
            vec![
                Ty::Param("T".into()),
                st("m::L", vec![Ty::Tuple(vec![Ty::Param("T".into())].into())]),
            ],
        ),
        decl("m::Phantom", &["T"], vec![Ty::Int]),
        decl("m::R", &[], vec![Ty::Str, st("m::R", vec![])]),
    ];
    assert!(st("m::L", vec![Ty::Int]).is_key_in(&types));
    assert!(!st("m::L", vec![Ty::Float]).is_key_in(&types));
    assert!(st("m::Phantom", vec![Ty::Float]).is_key_in(&types));
    assert!(st("m::R", vec![]).is_key_in(&types));
    assert!(Ty::Tuple(vec![Ty::Int, Ty::Identity].into()).is_key_in(&types));
    assert!(!Ty::Param("T".into()).is_key_in(&types));
    assert!(!st("m::Missing", vec![]).is_key_in(&types));
    assert!(!st(FIBER_TYPE, vec![]).is_key_in(&types));
    assert!(!Ty::option(Ty::Int).is_key_in(&types));
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn name(i: u64) -> String {
    format!("m::T{i}")
}

const PARAMS: [&str; 2] = ["A", "B"];

/// A type argument that does not nest, so the types stay finite.
fn random_arg(r: &mut Rng, params: usize) -> Ty {
    match r.below(if params == 0 { 4 } else { 5 }) {
        0 => Ty::Int,
        1 => Ty::Str,
        2 => iter(),
        3 => Ty::Fn(Vec::new().into(), Shared::new(Ty::Int)),
        _ => Ty::Param(PARAMS[r.below(params as u64) as usize].into()),
    }
}

/// A type made of the declared types `0..n` (with `arity[i]` type parameters) and the parameters `params` has.
fn random_ty(r: &mut Rng, arity: &[usize], params: usize, room: u32) -> Ty {
    let leaf = room == 0;
    match r.below(if leaf { 2 } else { 8 }) {
        0 => random_arg(r, params),
        1 | 6 | 7 => {
            let i = r.below(arity.len() as u64);
            let args: Vec<Ty> = (0..arity[i as usize])
                .map(|_| random_arg(r, params))
                .collect();
            if r.below(2) == 0 {
                Ty::Struct(name(i).into(), args.into())
            } else {
                Ty::Enum(name(i).into(), args.into())
            }
        }
        2 => Ty::list(random_ty(r, arity, params, room - 1)),
        3 => Ty::option(random_ty(r, arity, params, room - 1)),
        4 => Ty::map(Ty::Str, random_ty(r, arity, params, room - 1)),
        _ => Ty::Tuple(
            (0..2)
                .map(|_| random_ty(r, arity, params, room - 1))
                .collect(),
        ),
    }
}

#[test]
fn holds_matches_the_plain_walk() {
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    for _ in 0..4000 {
        let n = 1 + r.below(7) as usize;
        let arity: Vec<usize> = (0..n).map(|_| r.below(3) as usize).collect();
        let types: Vec<TypeDecl> = (0..n)
            .map(|i| {
                let params: Vec<TypeParam> = PARAMS[..arity[i]]
                    .iter()
                    .map(|p| TypeParam {
                        name: (*p).into(),
                        constraints: Vec::new(),
                    })
                    .collect();
                let count = r.below(4);
                let tys: Vec<Ty> = (0..count)
                    .map(|_| random_ty(&mut r, &arity, arity[i], 3))
                    .collect();
                TypeDecl {
                    name: name(i as u64).into(),
                    params,
                    kind: if r.below(2) == 0 {
                        TypeKind::Struct {
                            fields: tys
                                .into_iter()
                                .enumerate()
                                .map(|(f, t)| (format!("f{f}").into(), t))
                                .collect(),
                        }
                    } else {
                        TypeKind::Enum {
                            variants: tys
                                .into_iter()
                                .enumerate()
                                .map(|(v, t)| VariantDecl {
                                    name: format!("V{v}").into(),
                                    args: vec![t],
                                    fields: None,
                                })
                                .collect(),
                        }
                    },
                    evolution: Default::default(),
                    projections: Vec::new(),
                }
            })
            .collect();
        for _ in 0..8 {
            let t = random_ty(&mut r, &arity, 0, 3);
            for here in [Ty::contains_iter as fn(&Ty) -> bool, Ty::contains_fn] {
                assert_eq!(
                    t.holds_in(&types, here),
                    holds_plain(&t, &types, here, &mut Vec::new()),
                    "{t:?} in {types:?}"
                );
            }
        }
    }
}
