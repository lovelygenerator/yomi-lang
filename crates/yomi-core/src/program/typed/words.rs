//! The instructions that work on words ([`super::TypedStep`]).

use super::step::{all_words, item};
use super::*;

impl TypedStep<'_> {
    /// The form of the instruction at `pc` that works on words by itself. `None`, with `s` left in between, if it has none.
    pub(super) fn word_step(&self, pc: usize, s: &mut State) -> Option<(TypedOp, Next)> {
        use TypedOp as T;
        let r = |r: Reg| u8::try_from(r).ok();
        let kind = |s: &State, r: Reg| s.get(r as usize).copied();
        // The number of a register that holds an `int`, and of one that holds the kind
        let int = |s: &State, x: Reg| kind(s, x)?.is_int().then(|| r(x))?;
        let is = |s: &State, x: Reg, k: Kind| (kind(s, x)? == k).then(|| r(x))?;
        // The ordinary frame must not keep a value where the word is written
        let set = |s: &mut State, x: Reg, k: Kind| {
            let slot = s.get_mut(x as usize).filter(|k| k.is_off_frame())?;
            *slot = k;
            r(x)
        };
        // The number of a register that holds a value of the ordinary frame
        let val = |s: &State, x: Reg| matches!(kind(s, x)?, Kind::Val(_)).then(|| r(x))?;
        let type_of = |s: &State, x: Reg| self.type_of(kind(s, x)?);
        let own_vars = |x: Reg| {
            // A temporary is used up by the ordinary instruction
            self.declared.get(x as usize).is_some_and(Option::is_some)
        };
        let field = |path: &[u32]| match path {
            [f] => u16::try_from(*f).ok(),
            _ => None,
        };
        macro_rules! int_op {
            ($t:ident, $dst:expr, $a:expr, $b:expr, $k:ident) => {{
                let (a, b) = (int(s, *$a)?, int(s, *$b)?);
                let dst = set(s, *$dst, Kind::$k)?;
                T::$t { dst, a, b }
            }};
        }
        macro_rules! int_k {
            ($t:ident, $dst:expr, $a:expr, $n:expr, $k:ident) => {{
                let a = int(s, *$a)?;
                let dst = set(s, *$dst, Kind::$k)?;
                T::$t { dst, a, k: *$n }
            }};
        }
        macro_rules! pair {
            ($t:ident, $of:ident, $dst:expr, $a:expr, $b:expr, $k:ident $(, $op:ident)?) => {{
                let (a, b) = (is(s, *$a, Kind::$of)?, is(s, *$b, Kind::$of)?);
                let dst = set(s, *$dst, Kind::$k)?;
                T::$t { $($op: *$op,)? dst, a, b }
            }};
        }
        macro_rules! branch {
            ($t:expr, $to:expr) => {
                return Some((
                    $t,
                    Next {
                        fall: true,
                        to: Some(*$to),
                    },
                ))
            };
        }
        macro_rules! ends {
            ($t:expr) => {
                return Some((
                    $t,
                    Next {
                        fall: false,
                        to: None,
                    },
                ))
            };
        }
        let op = match self.fc.reg.ops.get(pc)? {
            RegOp::Int { dst, n } => T::Word {
                dst: set(s, *dst, Kind::Int)?,
                word: *n,
            },
            RegOp::Const { dst, k } => {
                let (kind, word) = encode(&self.fc.reg.consts[*k])?;
                T::Word {
                    dst: set(s, *dst, kind)?,
                    word,
                }
            }
            RegOp::Clear { r } => T::Word {
                dst: set(s, *r, Kind::Unit)?,
                word: 0,
            },
            RegOp::Move { dst, src }
            | RegOp::Dup { dst, src }
            | RegOp::Set { dst, src }
            | RegOp::SetMove { dst, src } => {
                let k = kind(s, *src).filter(|k| k.is_word() && *k != Kind::Unknown)?;
                T::Copy {
                    src: r(*src)?,
                    dst: set(s, *dst, k)?,
                }
            }
            RegOp::AddI { dst, a, b } => int_op!(Add, dst, a, b, Int),
            RegOp::SubI { dst, a, b } => int_op!(Sub, dst, a, b, Int),
            RegOp::MulI { dst, a, b } => int_op!(Mul, dst, a, b, Int),
            RegOp::DivI { dst, a, b } => int_op!(Div, dst, a, b, Int),
            RegOp::RemI { dst, a, b } => int_op!(Rem, dst, a, b, Int),
            RegOp::AddIK { dst, a, k } => int_k!(AddK, dst, a, k, Int),
            RegOp::SubIK { dst, a, k } => int_k!(SubK, dst, a, k, Int),
            RegOp::MulIK { dst, a, k } => int_k!(MulK, dst, a, k, Int),
            RegOp::DivIK { dst, a, k } => int_k!(DivK, dst, a, k, Int),
            RegOp::RemIK { dst, a, k } => int_k!(RemK, dst, a, k, Int),
            RegOp::LtI { dst, a, b } => int_op!(Lt, dst, a, b, Bool),
            RegOp::LeI { dst, a, b } => int_op!(Le, dst, a, b, Bool),
            RegOp::LtIK { dst, a, k } => int_k!(LtK, dst, a, k, Bool),
            RegOp::LeIK { dst, a, k } => int_k!(LeK, dst, a, k, Bool),
            RegOp::GtIK { dst, a, k } => int_k!(GtK, dst, a, k, Bool),
            RegOp::GeIK { dst, a, k } => int_k!(GeK, dst, a, k, Bool),
            RegOp::EqIK { dst, a, k } => int_k!(EqK, dst, a, k, Bool),
            RegOp::NeIK { dst, a, k } => int_k!(NeK, dst, a, k, Bool),
            RegOp::ArithF { op, dst, a, b } => pair!(ArithF, Float, dst, a, b, Float, op),
            RegOp::LtF { dst, a, b } => pair!(LtF, Float, dst, a, b, Bool),
            RegOp::LeF { dst, a, b } => pair!(LeF, Float, dst, a, b, Bool),
            RegOp::ArithX { op, dst, a, b } => pair!(ArithX, Fixed, dst, a, b, Fixed, op),
            // The order of `fixed`s is that of their words
            RegOp::LtX { dst, a, b } => pair!(Lt, Fixed, dst, a, b, Bool),
            RegOp::LeX { dst, a, b } => pair!(Le, Fixed, dst, a, b, Bool),
            RegOp::Eq { dst, a, b } => self.equality(s, (*dst, *a, *b), false)?,
            RegOp::Ne { dst, a, b } => self.equality(s, (*dst, *a, *b), true)?,
            RegOp::Neg { dst, a } => {
                let (k, a) = (kind(s, *a)?, r(*a)?);
                let dst = set(s, *dst, k)?;
                match k {
                    Kind::Int | Kind::Fixed => T::Neg { dst, a },
                    Kind::Float => T::NegF { dst, a },
                    _ => return None,
                }
            }
            RegOp::Bits { op, dst, a, b } => {
                let k = kind(s, *a)?;
                let (a, b) = (is(s, *a, k)?, is(s, *b, k)?);
                let dst = set(s, *dst, k)?;
                match (op, k) {
                    (BinOp::BitAnd, Kind::Int | Kind::Bool) => T::And { dst, a, b },
                    (BinOp::BitOr, Kind::Int | Kind::Bool) => T::Or { dst, a, b },
                    (BinOp::BitXor, Kind::Int | Kind::Bool) => T::Xor { dst, a, b },
                    (BinOp::Shl, Kind::Int) => T::Shl { dst, a, b },
                    (BinOp::Shr, Kind::Int) => T::Shr { dst, a, b },
                    _ => return None,
                }
            }
            RegOp::BitNot { dst, a } => T::BitNot {
                a: int(s, *a)?,
                dst: set(s, *dst, Kind::Int)?,
            },
            RegOp::Not { dst, a } => T::Not {
                a: is(s, *a, Kind::Bool)?,
                dst: set(s, *dst, Kind::Bool)?,
            },
            RegOp::ToInt { dst, a } => {
                let (k, a) = (kind(s, *a)?, r(*a)?);
                let dst = set(s, *dst, Kind::Int)?;
                match k {
                    Kind::Char => T::Copy { dst, src: a },
                    Kind::Fixed => T::FixedToInt { dst, a },
                    Kind::Float => T::FloatToInt { dst, a },
                    _ => return None,
                }
            }
            RegOp::ToFloat { dst, a } => {
                let (k, a) = (kind(s, *a)?, r(*a)?);
                let dst = set(s, *dst, Kind::Float)?;
                match k {
                    Kind::Fixed => T::FixedToFloat { dst, a },
                    k if k.is_int() => T::IntToFloat { dst, a },
                    _ => return None,
                }
            }
            RegOp::ToFixed { dst, a } => {
                let (k, a) = (kind(s, *a)?, r(*a)?);
                let dst = set(s, *dst, Kind::Fixed)?;
                match k {
                    Kind::Float => T::FloatToFixed { dst, a },
                    k if k.is_int() => T::IntToFixed { dst, a },
                    _ => return None,
                }
            }
            RegOp::Jump { to } => {
                return Some((
                    T::Jump { to: *to },
                    Next {
                        fall: false,
                        to: Some(*to),
                    },
                ));
            }
            RegOp::JumpIfFalse { cond, to } => {
                let cond = is(s, *cond, Kind::Bool)?;
                branch!(T::JumpIfFalse { cond, to: *to }, to)
            }
            RegOp::JumpIfTrue { cond, to } => {
                let cond = is(s, *cond, Kind::Bool)?;
                branch!(T::JumpIfTrue { cond, to: *to }, to)
            }
            RegOp::JumpUnlessLtI { a, b, to } => {
                let (a, b) = (int(s, *a)?, int(s, *b)?);
                branch!(T::JumpUnlessLt { a, b, to: *to }, to)
            }
            RegOp::JumpUnlessLeI { a, b, to } => {
                let (a, b) = (int(s, *a)?, int(s, *b)?);
                branch!(T::JumpUnlessLe { a, b, to: *to }, to)
            }
            RegOp::JumpUnlessLtIK { a, k, to } => {
                let a = int(s, *a)?;
                branch!(T::JumpUnlessLtK { a, k: *k, to: *to }, to)
            }
            RegOp::JumpUnlessLeIK { a, k, to } => {
                let a = int(s, *a)?;
                branch!(T::JumpUnlessLeK { a, k: *k, to: *to }, to)
            }
            RegOp::JumpUnlessGtIK { a, k, to } => {
                let a = int(s, *a)?;
                branch!(T::JumpUnlessGtK { a, k: *k, to: *to }, to)
            }
            RegOp::JumpUnlessGeIK { a, k, to } => {
                let a = int(s, *a)?;
                branch!(T::JumpUnlessGeK { a, k: *k, to: *to }, to)
            }
            RegOp::JumpUnlessEqIK { a, k, to } => {
                let a = int(s, *a)?;
                branch!(T::JumpUnlessEqK { a, k: *k, to: *to }, to)
            }
            RegOp::JumpUnlessNeIK { a, k, to } => {
                let a = int(s, *a)?;
                branch!(T::JumpUnlessNeK { a, k: *k, to: *to }, to)
            }
            RegOp::ForRange {
                idx,
                limit,
                var,
                end,
            } => {
                let (idx, limit) = (int(s, *idx)?, int(s, *limit)?);
                let (var, end_at) = (set(s, *var, Kind::Int)?, *end);
                branch!(
                    T::ForRange {
                        idx,
                        limit,
                        var,
                        end: end_at,
                    },
                    end
                )
            }
            RegOp::ForRangeBack {
                idx,
                limit,
                var,
                body,
            } => {
                let (idx, limit) = (int(s, *idx)?, int(s, *limit)?);
                let (var, body_at) = (set(s, *var, Kind::Int)?, *body);
                branch!(
                    T::ForRangeBack {
                        idx,
                        limit,
                        var,
                        body: body_at,
                    },
                    body
                )
            }
            RegOp::InlineCall { site } => {
                let at = &self.fc.reg.inlines[*site as usize];
                let fc = &*self.program.fns[at.f as usize];
                if !self.typed_call(at) {
                    return None;
                }
                self.args_fit(s, fc, at.args, at.n)?;
                let words = all_words(&fc.locals) && at.places.is_empty();
                for i in 0..fc.locals.len() {
                    let (from, to) = (at.args as usize + i, at.base as Reg + i as Reg);
                    if fc.refs.contains(&(i as u32)) {
                        // What the ordinary frame holds is counted as a word
                        let slot = s.get_mut(to as usize).filter(|k| k.is_off_frame())?;
                        *slot = Kind::Unknown;
                        continue;
                    }
                    let k = self.declared[to as usize]?;
                    if let Kind::Row(_) = k {
                        if i < at.n as usize {
                            (s[from] == k).then_some(())?;
                            s[from] = Kind::Unit;
                        }
                        set(s, to, k)?;
                    } else if k.is_word() {
                        set(s, to, k)?;
                    } else {
                        matches!(s[from], Kind::Val(_)).then_some(())?;
                        s[from] = Kind::Unit;
                        *s.get_mut(to as usize)? = k;
                    }
                }
                return Some((
                    if words {
                        T::InlineCall { site: *site }
                    } else {
                        T::InlineCallReal { site: *site }
                    },
                    Next {
                        fall: false,
                        to: Some(at.start),
                    },
                ));
            }
            RegOp::InlineReturn { site, src } => {
                let at = &self.fc.reg.inlines[*site as usize];
                let fc = &*self.program.fns[at.f as usize];
                let ret = self.ret_kind(fc);
                // Counts the sizes only as the typed form of the call does
                if !self.typed_call(at) {
                    return None;
                }
                let regs = at.base as usize..(at.base + fc.reg.regs) as usize;
                // A value moved out on its last read leaves a word, but the variable still has a size of its own
                let words = all_words(&fc.locals)
                    && at.places.is_empty()
                    && ret.is_word()
                    && s.get(regs.clone())?.iter().all(|k| k.is_word());
                let (mut to, mut n) = (0, 0);
                let src = match src {
                    // Never reached, as at `ReturnFn`
                    Some(src) if ret != Kind::Unit && kind(s, *src)? == Kind::Unit => {
                        ends!(T::Leave)
                    }
                    Some(src) if ret.is_word() => is(s, *src, ret)?,
                    Some(src) if let Kind::Row(t) = ret => {
                        is(s, *src, ret)?;
                        s.get(at.dst as usize).filter(|k| k.is_off_frame())?;
                        (to, n) = (self.slot(at.dst, t)?.at, self.row_len(t));
                        self.slot(*src, t)?.at
                    }
                    Some(src) => val(s, *src)?,
                    // The end of a `fn` whose ways all return a value before it: never reached
                    None if ret != Kind::Unit => ends!(T::Leave),
                    // The word goes to `dst`, whose kind stays: keep what it holds
                    None if kind(s, at.dst)?.is_word() => r(at.dst)?,
                    None => return None,
                };
                let site = *site;
                let op = if words {
                    T::InlineReturn { site, src }
                } else {
                    T::InlineReturnReal {
                        site,
                        src,
                        word: ret.is_word(),
                        to,
                        n,
                    }
                };
                for k in s.get_mut(regs)? {
                    if !k.is_word() {
                        *k = Kind::Unit;
                    }
                }
                if ret.is_word() && ret != Kind::Unit {
                    set(s, at.dst, ret)?;
                } else if !ret.is_word() {
                    *s.get_mut(at.dst as usize)? = ret;
                }
                return Some((
                    op,
                    Next {
                        fall: false,
                        to: Some(at.call + 1),
                    },
                ));
            }
            RegOp::ReturnFn { src } => {
                let ret = self.ret_kind(self.fc);
                let mut row = None;
                let (src, word) = match src {
                    // The checker lets no `()` go here: never reached
                    Some(src) if ret != Kind::Unit && kind(s, *src)? == Kind::Unit => {
                        ends!(T::Leave)
                    }
                    Some(src) if let Kind::Row(t) = kind(s, *src)? => {
                        row = Some(self.slot(*src, t)?);
                        (is(s, *src, ret)?, false)
                    }
                    Some(src) if kind(s, *src)?.is_word() => (is(s, *src, ret)?, true),
                    Some(src) => (val(s, *src)?, false),
                    None if ret == Kind::Unit => (0, true),
                    // Never reached, as above
                    None => ends!(T::Leave),
                };
                if row.is_some() || !self.row_vars(self.fc, 0).is_empty() {
                    ends!(T::RowReturn { src, word, row })
                }
                ends!(T::Return { src, word })
            }
            RegOp::Todo { .. } | RegOp::AssertFail(_) | RegOp::ContractFail { .. } => {
                ends!(T::Leave)
            }
            RegOp::LoadField {
                dst,
                place: PlaceRef::Local(src),
                path,
            } => {
                let src = *src as Reg;
                let field = field(&self.fc.reg.paths[*path])?;
                let t = self.field_type(&type_of(s, src)?, field.into())?;
                let k = Kind::of_type(&t)?;
                T::Field {
                    src: val(s, src)?,
                    dst: set(s, *dst, k)?,
                    kind: Kind8::of(k)?,
                    field,
                }
            }
            RegOp::ArithFieldsI { op, dst, src, a, b } => {
                let paths = &self.fc.reg.paths;
                T::FieldArith {
                    op: *op,
                    src: val(s, *src)?,
                    dst: set(s, *dst, Kind::Int)?,
                    a: field(&paths[*a])?,
                    b: field(&paths[*b])?,
                }
            }
            RegOp::CheckIndex { list, index } => T::CheckItem {
                list: val(s, *list)?,
                index: int(s, *index)?,
            },
            RegOp::Index { dst, base, index } if own_vars(*base) => {
                let t = item(type_of(s, *base))?;
                let k = Kind::of_type(&t)?;
                T::Item {
                    list: val(s, *base)?,
                    index: int(s, *index)?,
                    dst: set(s, *dst, k)?,
                    kind: Kind8::of(k)?,
                }
            }
            RegOp::LoadIndexField {
                dst,
                list,
                index,
                path,
            }
            | RegOp::IndexField {
                dst,
                list,
                index,
                path,
            } => {
                let field = field(&self.fc.reg.paths[*path])?;
                let t = self.field_type(&item(type_of(s, *list))?, field.into())?;
                let k = Kind::of_type(&t)?;
                T::ItemField {
                    list: val(s, *list)?,
                    index: int(s, *index)?,
                    dst: set(s, *dst, k)?,
                    kind: Kind8::of(k)?,
                    field,
                }
            }
            RegOp::ArithIndexFieldsI {
                op,
                dst,
                list,
                i,
                j,
                a,
                b,
            }
            | RegOp::CheckedArithIndexFieldsI {
                op,
                dst,
                list,
                i,
                j,
                a,
                b,
            } => T::ItemArith {
                op: *op,
                list: val(s, *list)?,
                i: int(s, *i)?,
                j: int(s, *j)?,
                dst: set(s, *dst, Kind::Int)?,
                a: *a,
                b: *b,
            },
            RegOp::ForNext {
                list,
                idx,
                var,
                end: to,
            }
            | RegOp::ForNextBack {
                list,
                idx,
                var,
                body: to,
            } => {
                let k = self.kind_of(&item(type_of(s, *list))?);
                let var = if k.is_word() {
                    is(s, *var, k)?
                } else if let Kind::Row(_) = k {
                    return None;
                } else {
                    // The variable has a declared type
                    let declared = self.declared.get(*var as usize).copied().flatten()?;
                    *s.get_mut(*var as usize)? = declared;
                    val(s, *var)?
                };
                let op = T::Next {
                    list: val(s, *list)?,
                    idx: int(s, *idx)?,
                    var,
                    kind: Kind8::of(k),
                    back: matches!(self.fc.reg.ops[pc], RegOp::ForNextBack { .. }),
                    to: *to,
                };
                branch!(op, to)
            }
            RegOp::Len { dst, a } if own_vars(*a) => T::Len {
                a: val(s, *a)?,
                dst: set(s, *dst, Kind::Int)?,
            },
            _ => return None,
        };
        Some((op, FALL))
    }

    /// Whether the arguments of a call are of the kinds of the parameters.
    pub(super) fn args_fit(&self, s: &State, fc: &FnCode, start: Reg, n: u16) -> Option<()> {
        let at = start as usize;
        let given = s.get(at..at + n as usize)?;
        let fits = given
            .iter()
            .enumerate()
            .all(|(i, k)| match self.local_kind(fc, i) {
                Kind::Unknown => k.is_word(),
                Kind::Val(_) | Kind::Row(_) => matches!(k, Kind::Val(_) | Kind::Row(_)),
                p => *k == p,
            });
        (fc.captures == 0 && u32::from(n) == fc.params && fits).then_some(())
    }

    pub(super) fn equality(
        &self,
        s: &mut State,
        (dst, a, b): (Reg, Reg, Reg),
        ne: bool,
    ) -> Option<TypedOp> {
        let k = *s.get(a as usize)?;
        // The word of a `()` can be anything
        if matches!(k, Kind::Unit | Kind::Unknown) || !k.is_word() || *s.get(b as usize)? != k {
            return None;
        }
        // An `impl Eq` of the script decides
        if dispatch_key(&k.decode(0)).is_some_and(|key| self.program.eq_impls.contains_key(key)) {
            return None;
        }
        *s.get_mut(dst as usize).filter(|k| k.is_word())? = Kind::Bool;
        let (dst, a, b) = (dst.try_into().ok()?, a.try_into().ok()?, b.try_into().ok()?);
        Some(if ne {
            TypedOp::Ne { dst, a, b }
        } else {
            TypedOp::Eq { dst, a, b }
        })
    }
}
