//! The instructions run as in the ordinary form that are short enough to do without it ([`Quick`]).

use super::*;

impl TypedStep<'_> {
    /// The form of an instruction on an `Option` in the ordinary frame, or on the content of a value there, which
    /// `other` is the ordinary form of.
    #[cold]
    #[inline(never)]
    pub(super) fn quick(
        &self,
        pc: usize,
        (s, base): (&State, Option<Kind>),
        other: &Other,
    ) -> Option<Quick> {
        use Quick as T;
        let r = |r: Reg| u8::try_from(r).ok();
        let on_frame = other.is_on_frame();
        // The kind of the key in `key`, if that is a word
        let key_of = |key: Reg| match other.spill.first() {
            Some(&(from, k @ (Kind::Int | Kind::Bool | Kind::Char))) if Reg::from(from) == key => {
                Some((r(key)?, Kind8::of(k)?))
            }
            _ => None,
        };
        // The `map` in a register, with whether that is a temporary, the kind of its key and the type of its values
        let map_of = |map: Reg, key: Reg| {
            let Ty::Map(_, value) = self.type_of(base?)? else {
                return None;
            };
            let (key, kind) = key_of(key)?;
            let take = u32::from(map) >= self.vars_at(pc);
            Some((r(map)?, key, kind, (*value).clone(), take))
        };
        if !other.spill_rows.is_empty() {
            return None;
        }
        if let [row] = other.load_rows[..] {
            // The row of an `Option` of a number
            let RegOp::MapGet { dst, map, key } = self.fc.reg.ops[pc] else {
                return None;
            };
            let fits = other.spill.len() == 1 && other.load.is_empty() && Reg::from(row.reg) == dst;
            let (map, key, key_kind, value, take) = map_of(map, key).filter(|_| fits)?;
            return Some(T::MapOpt {
                at: row.slot.at,
                map,
                key,
                key_kind,
                kind: Kind8::of(Kind::of_type(&value)?)?,
                take,
            });
        }
        if !other.load_rows.is_empty() {
            return None;
        }
        Some(match self.fc.reg.ops[pc] {
            RegOp::MatchSome { src, next } if on_frame => T::MatchOpt {
                src: r(src)?,
                some: true,
                to: next,
            },
            RegOp::MatchNone { src, next } if on_frame => T::MatchOpt {
                src: r(src)?,
                some: false,
                to: next,
            },
            RegOp::Payload { dst, src, i } if other.spill.is_empty() => {
                let (dst, src, i) = (r(dst)?, r(src)?, u8::try_from(i).ok()?);
                match other.load[..] {
                    [] => T::PayloadValue { dst, src, i },
                    [(to, k)] if to == dst => T::PayloadWord {
                        dst,
                        src,
                        i,
                        kind: Kind8::of(k)?,
                    },
                    _ => return None,
                }
            }
            RegOp::Num { op, dst, args } => {
                let n = crate::value::numeric::arity(op) + 1;
                let dst = r(dst)?;
                let kind = match other.load[..] {
                    [(to, k)] if to == dst => Kind8::of(k)?,
                    _ => return None,
                };
                let (mut regs, mut kinds) = ([0; 3], [Kind8::Unit; 3]);
                for (i, a) in args[..n].iter().enumerate() {
                    let (_, k) = other
                        .spill
                        .iter()
                        .find(|(from, _)| Reg::from(*from) == *a)?;
                    *regs.get_mut(i)? = r(*a)?;
                    kinds[i] = Kind8::of(*k)?;
                }
                T::Num {
                    op,
                    dst,
                    args: regs,
                    kinds,
                    kind,
                }
            }
            RegOp::MakeSome { dst, a } if other.load.is_empty() => match other.spill[..] {
                [(from, k)] if Reg::from(from) == a => T::SomeWord {
                    dst: r(dst)?,
                    a: from,
                    kind: Kind8::of(k)?,
                },
                _ => return None,
            },
            RegOp::Index { dst, base, index } if other.spill.len() == 1 => {
                let (map, key, key_kind, value, take) = map_of(base, index)?;
                let dst = r(dst)?;
                match other.load[..] {
                    [(to, k)] if to == dst && Kind::of_type(&value) == Some(k) => T::MapWord {
                        dst,
                        map,
                        key,
                        key_kind,
                        kind: Kind8::of(k)?,
                        take,
                    },
                    _ => return None,
                }
            }
            RegOp::MapGet { dst, map, key } if other.spill.len() == 1 && other.load.is_empty() => {
                let (map, key, key_kind, _, take) = map_of(map, key)?;
                T::MapGet {
                    dst: r(dst)?,
                    map,
                    key,
                    key_kind,
                    take,
                }
            }
            RegOp::MapHas { dst, map, key } if other.spill.len() == 1 => {
                let (map, key, key_kind, _, take) = map_of(map, key)?;
                let dst = r(dst)?;
                match other.load[..] {
                    [(to, Kind::Bool)] if to == dst => T::MapHas {
                        dst,
                        map,
                        key,
                        key_kind,
                        take,
                    },
                    _ => return None,
                }
            }
            RegOp::Mutate { place, plan, start } if other.load.is_empty() => {
                let (steps, action) = &self.fc.reg.plans[plan];
                let op = match (&steps[..], action) {
                    ([PathStep::Key], Action::Set) => None,
                    ([PathStep::Key], Action::Arith(op)) => Some(*op),
                    _ => return None,
                };
                let (map, ty) = match place {
                    PlaceRef::Local(map) if map < self.vars_at(pc) => {
                        let ty = self.type_of(*s.get(map as usize)?)?;
                        (MapAt::Local(u8::try_from(map).ok()?), ty)
                    }
                    PlaceRef::Global(g) => {
                        // The ordinary form notes the change of one that is kept
                        let global = self
                            .program
                            .globals
                            .get(g as usize)
                            .filter(|g| !g.persistent)?;
                        (MapAt::Global(g), global.ty.clone())
                    }
                    _ => return None,
                };
                let Ty::Map(_, value) = ty else {
                    return None;
                };
                let (key, key_kind) = key_of(start)?;
                let kind = Kind::of_type(&value)?;
                match (other.spill[..].get(1), other.spill.len()) {
                    (Some(&(from, k)), 2) if Reg::from(from) == start + 1 && k == kind => {}
                    _ => return None,
                }
                if op.is_some() && !matches!(kind, Kind::Int | Kind::Float) {
                    return None;
                }
                T::MapSet {
                    map,
                    key,
                    src: r(start + 1)?,
                    key_kind,
                    kind: Kind8::of(kind)?,
                    op,
                }
            }
            // A word has an instruction of its own
            RegOp::LoadGlobal { dst, g } if on_frame && u32::from(dst) >= self.vars_at(pc) => {
                T::Global { dst: r(dst)?, g }
            }
            RegOp::Clear { r: x } if on_frame => T::Clear { r: r(x)? },
            RegOp::Const { dst, k } if on_frame => match self.fc.reg.consts[k] {
                Value::Option(OptionValue(None)) => T::NoneValue { dst: r(dst)? },
                _ => return None,
            },
            _ => return None,
        })
    }
}
