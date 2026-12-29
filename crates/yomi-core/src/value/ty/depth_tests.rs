//! Unit tests that the remembered nesting depths of types match a plain walk without the memory.

use super::*;

/// The walk without remembered depths, to compare with.
fn depth_plain(t: &Ty, types: &[TypeDecl], from: u32, path: &mut Vec<Ty>) -> u32 {
    if from > MAX_TYPE_DEPTH {
        return from;
    }
    match t {
        Ty::Struct(..) | Ty::Enum(..) => {
            if path.contains(t) {
                return 1;
            }
            path.push(t.clone());
            let inner = t
                .parts_in(types)
                .iter()
                .map(|p| depth_plain(p, types, from + 1, path))
                .max()
                .unwrap_or(0);
            path.pop();
            1 + inner
        }
        Ty::List(_)
        | Ty::Option(_)
        | Ty::Map(..)
        | Ty::Result(..)
        | Ty::Tuple(_)
        | Ty::Fn(..)
        | Ty::Label(..) => {
            1 + t
                .inner()
                .map(|p| depth_plain(p, types, from + 1, path))
                .max()
                .unwrap_or(0)
        }
        _ => 1,
    }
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

/// A type made of the declared types `0..n` (each with one type parameter when `generic`) and the parameter `T`.
fn random_ty(r: &mut Rng, n: u64, generic: bool, room: u32) -> Ty {
    let leaf = room == 0;
    match r.below(if leaf { 3 } else { 9 }) {
        0 => Ty::Int,
        1 => Ty::Param("T".into()),
        2 => {
            let i = r.below(n);
            let args = if generic { vec![Ty::Int] } else { Vec::new() };
            Ty::Struct(name(i).into(), args.into())
        }
        3 => Ty::list(random_ty(r, n, generic, room - 1)),
        4 => Ty::option(random_ty(r, n, generic, room - 1)),
        5 => Ty::map(Ty::Str, random_ty(r, n, generic, room - 1)),
        6 => Ty::Tuple((0..2).map(|_| random_ty(r, n, generic, room - 1)).collect()),
        _ => {
            let i = r.below(n);
            // Arguments do not nest, so the types stay finite (a type that grows without end is cut only at the
            // depth limit, which the plain walk takes too long to reach)
            let args = if generic {
                vec![[Ty::Int, Ty::Str, Ty::Param("T".into())][r.below(3) as usize].clone()]
            } else {
                Vec::new()
            };
            Ty::Struct(name(i).into(), args.into())
        }
    }
}

#[test]
fn remembered_depths_match_the_plain_walk() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for round in 0..4000 {
        let n = 1 + r.below(7);
        let generic = round % 2 == 1;
        let types: Vec<TypeDecl> = (0..n)
            .map(|i| TypeDecl {
                name: name(i).into(),
                params: if generic {
                    vec![TypeParam {
                        name: "T".into(),
                        constraints: Vec::new(),
                    }]
                } else {
                    Vec::new()
                },
                kind: TypeKind::Struct {
                    fields: (0..r.below(4))
                        .map(|f| (format!("f{f}").into(), random_ty(&mut r, n, generic, 3)))
                        .collect(),
                },
                evolution: Default::default(),
                projections: Vec::new(),
            })
            .collect();
        // Depths kept from earlier types (as the registry keeps them) give the same answers
        let mut kept = crate::base::hash::HashMap::default();
        for _ in 0..8 {
            let t = random_ty(&mut r, n, generic, 3);
            let plain = depth_plain(&t, &types, 0, &mut Vec::new());
            assert_eq!(t.depth_in(&types), plain, "{t:?} in {types:?}");
            assert_eq!(
                t.depth_in_with(&types, &mut kept),
                plain,
                "{t:?} in {types:?}"
            );
        }
    }
}

#[test]
fn remembered_depths_follow_cycles_and_growing_types() {
    let st = |n: &str, args: Vec<Ty>| Ty::Struct(n.into(), args.into());
    let decl = |n: &str, params: &[&str], fields: Vec<Ty>| TypeDecl {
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
    };
    let types = vec![
        // U and V lead to each other; W holds both, U first
        decl("m::U", &[], vec![Ty::option(st("m::V", vec![]))]),
        decl("m::V", &[], vec![Ty::list(st("m::U", vec![]))]),
        decl("m::W", &[], vec![st("m::U", vec![]), st("m::V", vec![])]),
        // Grows without end
        decl(
            "m::G",
            &["T"],
            vec![Ty::option(st(
                "m::G",
                vec![Ty::list(Ty::Param("T".into()))],
            ))],
        ),
        decl(
            "m::H",
            &[],
            vec![st("m::G", vec![Ty::Int]), st("m::W", vec![])],
        ),
    ];
    for t in [
        st("m::U", vec![]),
        st("m::V", vec![]),
        st("m::W", vec![]),
        st("m::G", vec![Ty::Int]),
        st("m::H", vec![]),
        Ty::Tuple(vec![st("m::W", vec![]), st("m::V", vec![])].into()),
    ] {
        assert_eq!(
            t.depth_in(&types),
            depth_plain(&t, &types, 0, &mut Vec::new()),
            "{t:?}"
        );
    }
    // Kept across calls, in both orders
    for order in [false, true] {
        let mut ts = vec![
            st("m::H", vec![]),
            Ty::list(st("m::W", vec![])),
            st("m::U", vec![]),
            st("m::G", vec![Ty::Int]),
            Ty::option(st("m::V", vec![])),
        ];
        if order {
            ts.reverse();
        }
        let mut kept = crate::base::hash::HashMap::default();
        for t in ts {
            assert_eq!(
                t.depth_in_with(&types, &mut kept),
                depth_plain(&t, &types, 0, &mut Vec::new()),
                "{t:?}"
            );
        }
    }
    assert!(st("m::G", vec![Ty::Int]).depth_in(&types) > MAX_TYPE_DEPTH);
}
