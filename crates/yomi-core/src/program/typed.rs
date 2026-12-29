//! The typed form of `fn`s: instructions whose registers for numbers are plain 64-bit words. Other values (`str`, `list`,
//! `struct` and so on) stay in the registers of the ordinary frame, and the instructions on them that have no typed form of
//! their own run as in the ordinary form ([`TypedOp::Other`]).
//!
//! A small `struct` of numbers is a row of words ([`Kind::Row`]): its fields have registers of their own, and a value is made
//! only where it leaves them (into a `list`, or for an instruction of the ordinary form).
//!
//! It is derived from the register-based code, one instruction for one, so a position, the line of an error and the cost
//! are the same in both forms, and the VM can go from this form back to the ordinary one before any instruction. It is
//! made when a program is made or read, and is not part of its bytes.

mod keep;
mod others;
mod quick;
mod report;
mod rows;
mod step;
mod words;

use step::{Made, TypedStep};

use super::*;
use crate::base::ops::{BinOp, IterOp, ListOp, OrdOp, PathStep};
use crate::value::{Fixed, TypeKind};

/// The kind of a word in a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Unit,
    Int,
    Float,
    Fixed,
    Bool,
    Char,
    /// Not the same on every way to the instruction (a temporary no longer in use).
    Unknown,
    /// Not a word: a value in the ordinary frame, of the type with this number in [`TypedStep::types`].
    Val(u32),
    /// As `Unknown`, but the ordinary frame may still hold a value.
    Stale,
    /// A small `struct` of numbers, of the type with this number in [`TypedCode::rows`]. Its fields are words, past the
    /// registers of the ordinary form ([`Slot`]). What the ordinary frame holds is out of date, as for a word.
    Row(u8),
}

/// Which values are rows in the typed form of a `fn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rows {
    None,
    /// Small `struct`s of numbers.
    Structs,
    /// And `Option`s of numbers.
    All,
}

/// The number of a type that is not known.
const ANY: Kind = Kind::Val(0);

impl Kind {
    /// The kind of the values of a type, if they fit in a word.
    pub(crate) fn of_type(ty: &Ty) -> Option<Kind> {
        Some(match ty {
            Ty::Unit => Kind::Unit,
            Ty::Int => Kind::Int,
            Ty::Float => Kind::Float,
            Ty::Fixed => Kind::Fixed,
            Ty::Bool => Kind::Bool,
            Ty::Char => Kind::Char,
            _ => return None,
        })
    }

    /// The word of a value of this kind.
    pub(crate) fn encode(self, v: &Value) -> Option<i64> {
        match encode(v) {
            Some((kind, word)) if kind == self => Some(word),
            _ => None,
        }
    }

    /// The value of a word of this kind.
    pub(crate) fn decode(self, word: i64) -> Value {
        match self {
            Kind::Unit | Kind::Unknown | Kind::Val(_) | Kind::Stale | Kind::Row(_) => Value::Unit,
            Kind::Int => Value::Int(word),
            Kind::Float => Value::Float(f64::from_bits(word as u64)),
            Kind::Fixed => Value::Fixed(Fixed::from_bits(word)),
            Kind::Bool => Value::Bool(word != 0),
            Kind::Char => u32::try_from(word)
                .ok()
                .and_then(char::from_u32)
                .map_or(Value::Unit, Value::Char),
        }
    }

    /// Whether the register is a word.
    pub(crate) fn is_word(self) -> bool {
        !matches!(self, Kind::Val(_) | Kind::Stale | Kind::Row(_))
    }

    /// Whether what the ordinary frame holds for the register is not used.
    pub(crate) fn is_off_frame(self) -> bool {
        !matches!(self, Kind::Val(_) | Kind::Stale)
    }

    /// Read by the instructions on `int`s (a `char` counts as its code point).
    fn is_int(self) -> bool {
        matches!(self, Kind::Int | Kind::Char)
    }
}

/// The word of a number, boolean, `char` or `()`.
fn encode(v: &Value) -> Option<(Kind, i64)> {
    Some(match *v {
        Value::Unit => (Kind::Unit, 0),
        Value::Int(n) => (Kind::Int, n),
        Value::Float(x) => (Kind::Float, x.to_bits() as i64),
        Value::Fixed(x) => (Kind::Fixed, x.to_bits()),
        Value::Bool(b) => (Kind::Bool, i64::from(b)),
        Value::Char(c) => (Kind::Char, i64::from(u32::from(c))),
        _ => return None,
    })
}

/// The number of registers a frame can have: an 8-bit register number is always in range of an array of this length.
pub(crate) const FRAME: usize = 256;

type R = u8;

/// An instruction on words. The names follow [`RegOp`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TypedOp {
    Word {
        dst: R,
        word: i64,
    },
    Copy {
        dst: R,
        src: R,
    },
    Add {
        dst: R,
        a: R,
        b: R,
    },
    Sub {
        dst: R,
        a: R,
        b: R,
    },
    Mul {
        dst: R,
        a: R,
        b: R,
    },
    Div {
        dst: R,
        a: R,
        b: R,
    },
    Rem {
        dst: R,
        a: R,
        b: R,
    },
    AddK {
        dst: R,
        a: R,
        k: i64,
    },
    SubK {
        dst: R,
        a: R,
        k: i64,
    },
    MulK {
        dst: R,
        a: R,
        k: i64,
    },
    DivK {
        dst: R,
        a: R,
        k: i64,
    },
    RemK {
        dst: R,
        a: R,
        k: i64,
    },
    Lt {
        dst: R,
        a: R,
        b: R,
    },
    Le {
        dst: R,
        a: R,
        b: R,
    },
    LtK {
        dst: R,
        a: R,
        k: i64,
    },
    LeK {
        dst: R,
        a: R,
        k: i64,
    },
    GtK {
        dst: R,
        a: R,
        k: i64,
    },
    GeK {
        dst: R,
        a: R,
        k: i64,
    },
    EqK {
        dst: R,
        a: R,
        k: i64,
    },
    NeK {
        dst: R,
        a: R,
        k: i64,
    },
    /// The words are equal (floats are never `NaN` or `-0.0`, so this holds for every kind).
    Eq {
        dst: R,
        a: R,
        b: R,
    },
    Ne {
        dst: R,
        a: R,
        b: R,
    },
    ArithF {
        op: ArithOp,
        dst: R,
        a: R,
        b: R,
    },
    LtF {
        dst: R,
        a: R,
        b: R,
    },
    LeF {
        dst: R,
        a: R,
        b: R,
    },
    ArithX {
        op: ArithOp,
        dst: R,
        a: R,
        b: R,
    },
    /// Of an `int` or a `fixed`.
    Neg {
        dst: R,
        a: R,
    },
    NegF {
        dst: R,
        a: R,
    },
    And {
        dst: R,
        a: R,
        b: R,
    },
    Or {
        dst: R,
        a: R,
        b: R,
    },
    Xor {
        dst: R,
        a: R,
        b: R,
    },
    Shl {
        dst: R,
        a: R,
        b: R,
    },
    Shr {
        dst: R,
        a: R,
        b: R,
    },
    BitNot {
        dst: R,
        a: R,
    },
    Not {
        dst: R,
        a: R,
    },
    FloatToInt {
        dst: R,
        a: R,
    },
    FixedToInt {
        dst: R,
        a: R,
    },
    IntToFloat {
        dst: R,
        a: R,
    },
    FixedToFloat {
        dst: R,
        a: R,
    },
    IntToFixed {
        dst: R,
        a: R,
    },
    FloatToFixed {
        dst: R,
        a: R,
    },
    Jump {
        to: u32,
    },
    JumpIfFalse {
        cond: R,
        to: u32,
    },
    JumpIfTrue {
        cond: R,
        to: u32,
    },
    JumpUnlessLt {
        a: R,
        b: R,
        to: u32,
    },
    JumpUnlessLe {
        a: R,
        b: R,
        to: u32,
    },
    JumpUnlessLtK {
        a: R,
        to: u32,
        k: i64,
    },
    JumpUnlessLeK {
        a: R,
        to: u32,
        k: i64,
    },
    JumpUnlessGtK {
        a: R,
        to: u32,
        k: i64,
    },
    JumpUnlessGeK {
        a: R,
        to: u32,
        k: i64,
    },
    JumpUnlessEqK {
        a: R,
        to: u32,
        k: i64,
    },
    JumpUnlessNeK {
        a: R,
        to: u32,
        k: i64,
    },
    ForRange {
        idx: R,
        limit: R,
        var: R,
        end: u32,
    },
    ForRangeBack {
        idx: R,
        limit: R,
        var: R,
        body: u32,
    },
    Call {
        dst: R,
        start: R,
        /// The arguments and the value that are rows: 1 + a position in [`TypedCode::calls`], or 0.
        rows: u16,
        f: u32,
    },
    InlineCall {
        site: u32,
    },
    InlineReturn {
        site: u32,
        src: R,
    },
    Return {
        src: R,
        /// The register is a word (otherwise the value is in the ordinary frame, also a number whose type was not known).
        word: bool,
    },
    /// [`TypedOp::Call`] and [`TypedOp::Return`] with rows, apart from them so that calls on words alone stay short.
    RowCall {
        dst: R,
        start: R,
        rows: u16,
        f: u32,
    },
    RowReturn {
        src: R,
        word: bool,
        row: Option<Slot>,
    },
    /// The value of the field of a `struct` in the ordinary frame.
    Field {
        dst: R,
        src: R,
        kind: Kind8,
        field: u16,
    },
    FieldArith {
        op: ArithOp,
        dst: R,
        src: R,
        a: u16,
        b: u16,
    },
    CheckItem {
        list: R,
        index: R,
    },
    Item {
        dst: R,
        list: R,
        index: R,
        kind: Kind8,
    },
    ItemField {
        dst: R,
        list: R,
        index: R,
        kind: Kind8,
        field: u16,
    },
    /// Arithmetic on `int` fields of the elements `i` and `j`.
    ItemArith {
        op: ArithOp,
        dst: R,
        list: R,
        i: R,
        j: R,
        a: u16,
        b: u16,
    },
    Len {
        dst: R,
        a: R,
    },
    /// Appends to a `list` that is a local variable.
    Push {
        list: R,
        src: R,
        /// `None` for a value of the ordinary frame, which is moved out.
        kind: Option<Kind8>,
    },
    /// Runs the ordinary instruction at the same position, with the words it uses put in the ordinary frame
    /// ([`TypedCode::others`]).
    Other {
        i: u32,
    },
    /// One of [`TypedCode::others`] that is short enough to do without the ordinary form ([`Other::quick`]).
    Quick {
        i: u32,
    },
    /// The next element of a `for` over a `list`: goes to `to` when there is none, or with `back`, when there is one.
    Next {
        list: R,
        idx: R,
        var: R,
        /// `None` for a value of the ordinary frame.
        kind: Option<Kind8>,
        back: bool,
        to: u32,
    },
    /// Makes a `struct` ([`TypedCode::makes`]).
    Make {
        dst: R,
        i: u32,
    },
    /// Reads a number at the end of a path ([`TypedCode::loads`]).
    Load {
        dst: R,
        i: u32,
    },
    /// Writes a number at the end of a path ([`TypedCode::stores`]).
    Store {
        i: u32,
    },
    /// Takes the place of a `&mut` argument ([`TypedCode::takes`]).
    PushRef {
        i: u32,
    },
    /// `InlineCall` and `InlineReturn` of a `fn` with values.
    InlineCallReal {
        site: u32,
    },
    InlineReturnReal {
        site: u32,
        src: R,
        word: bool,
        /// Where the row at `src` goes, and its number of fields (0: not a row).
        to: R,
        n: u8,
    },
    /// Calls a `fn` that has values in an ordinary frame.
    CallReal {
        dst: R,
        start: R,
        rows: u16,
        f: u32,
    },
    /// Copies a value in the ordinary frame.
    Dup {
        dst: R,
        src: R,
    },
    /// Calls a function value ([`TypedCode::values`]).
    CallValue {
        i: u32,
    },
    /// Copies a row of `n` fields. For the instructions on rows, a register is that of the mark of the row ([`Slot::at`]).
    RowCopy {
        dst: R,
        src: R,
        n: u8,
    },
    /// The same into a variable, counting its size.
    RowSet {
        dst: R,
        src: R,
        n: u8,
    },
    /// Moves a row out of a variable.
    RowTake {
        dst: R,
        src: R,
        n: u8,
        counted: bool,
    },
    /// Makes a row ([`TypedCode::row_makes`]).
    RowMake {
        i: u32,
    },
    /// Makes the row of `None`.
    RowNone {
        dst: R,
    },
    /// [`TypedOp::Next`] and [`TypedOp::Item`] for elements that are rows (`t`: a position in [`TypedCode::rows`]).
    /// The index also goes to `key` (`idx` if there is no such variable).
    RowNext {
        list: R,
        idx: R,
        var: R,
        key: R,
        t: u8,
        back: bool,
        to: u32,
    },
    RowItem {
        dst: R,
        list: R,
        index: R,
        t: u8,
    },
    RowPush {
        list: R,
        src: R,
        t: u8,
        /// Makes a value of it instead of adding a row.
        whole: bool,
    },
    /// Goes back to the ordinary form, which runs the instruction (the end of the script with an error).
    Leave,
}

/// The variable that a `map` to change is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum MapAt {
    Local(R),
    /// A module variable.
    Global(u32),
}

impl Quick {
    fn is_on_map(&self) -> bool {
        matches!(
            self,
            Quick::MapWord { .. }
                | Quick::MapGet { .. }
                | Quick::MapOpt { .. }
                | Quick::MapHas { .. }
                | Quick::MapSet { .. }
                | Quick::Global { .. }
        )
    }

    fn is_on_numbers(&self) -> bool {
        matches!(self, Quick::Num { .. })
    }
}

/// A [`Kind`] of one byte for instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind8 {
    Unit,
    Int,
    Float,
    Fixed,
    Bool,
    Char,
}

impl Kind8 {
    fn of(k: Kind) -> Option<Kind8> {
        Some(match k {
            Kind::Unit => Kind8::Unit,
            Kind::Int => Kind8::Int,
            Kind::Float => Kind8::Float,
            Kind::Fixed => Kind8::Fixed,
            Kind::Bool => Kind8::Bool,
            Kind::Char => Kind8::Char,
            _ => return None,
        })
    }

    pub(crate) fn kind(self) -> Kind {
        match self {
            Kind8::Unit => Kind::Unit,
            Kind8::Int => Kind::Int,
            Kind8::Float => Kind::Float,
            Kind8::Fixed => Kind::Fixed,
            Kind8::Bool => Kind::Bool,
            Kind8::Char => Kind::Char,
        }
    }

    /// The word of a value of this kind.
    #[inline(always)]
    pub(crate) fn encode(self, v: &Value) -> Option<i64> {
        Some(match (self, v) {
            (Kind8::Int, Value::Int(n)) => *n,
            (Kind8::Float, Value::Float(x)) => x.to_bits() as i64,
            (Kind8::Fixed, Value::Fixed(x)) => x.to_bits(),
            (Kind8::Bool, Value::Bool(b)) => i64::from(*b),
            (Kind8::Char, Value::Char(c)) => i64::from(u32::from(*c)),
            (Kind8::Unit, Value::Unit) => 0,
            _ => return None,
        })
    }
}

/// Where a row is: a mark (1, or 0 for a variable whose value was moved out), then its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Slot {
    pub at: u8,
    /// A position in [`TypedCode::rows`].
    pub t: u8,
}

/// A type whose values are rows: a `struct` with at most [`RowType::MAX_FIELDS`] fields, all numbers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowType {
    pub ty: Ty,
    /// The position of its declaration.
    pub decl: u32,
    pub kinds: Box<[Kind8]>,
    /// A value that stands for an argument in the ordinary frame of a call (it has the same size).
    pub zero: Value,
    /// An `Option` of a number: the mark is 1 for `Some`, with the number as its one field. For `None` the mark and the
    /// field are 0, and for a variable whose value was moved out the mark is 0 and the field is 1.
    pub opt: bool,
}

impl RowType {
    const MAX_FIELDS: usize = 8;

    /// The most that a value of such a type counts.
    pub(crate) const MAX_BYTES: usize = 24 + 8 * Self::MAX_FIELDS;

    /// Makes the value of a row. `None` if the type has no shape.
    pub(crate) fn value(&self, program: &Program, row: &[i64]) -> Option<Value> {
        if self.opt {
            return Some(match row {
                [0, 0, ..] => Value::Option(OptionValue::NONE),
                [0, ..] => Value::Unit,
                [_, word, ..] => {
                    let v = self.kinds.first()?.kind().decode(*word);
                    Value::Option(OptionValue(Some(crate::prelude::Shared::new(v))))
                }
                _ => return None,
            });
        }
        if *row.first()? == 0 {
            return Some(Value::Unit);
        }
        let shape = program.value_names.get(self.decl as usize)?.shape.clone()?;
        let st = crate::value::StructValue::new_typed(shape, self.fields(row).collect());
        Some(Value::Struct(crate::prelude::Shared::new(st)))
    }

    /// Takes the fields of a value of the type as a row.
    #[inline(always)]
    pub(crate) fn load_fields(&self, row: &mut [i64], values: &[Value]) -> Option<()> {
        let (mark, fields) = row.split_first_mut()?;
        for ((slot, k), v) in fields.iter_mut().zip(&self.kinds).zip(values) {
            *slot = k.encode(v)?;
        }
        *mark = 1;
        Some(())
    }

    /// The fields of a row as values.
    #[inline(always)]
    pub(crate) fn fields(&self, row: &[i64]) -> impl ExactSizeIterator<Item = Value> {
        (self.kinds.iter().zip(&row[1..])).map(|(k, w)| k.kind().decode(*w))
    }

    /// Takes the row of a value. `None` if it is not of the type.
    #[inline(always)]
    pub(crate) fn load(&self, row: &mut [i64], v: &Value) -> Option<()> {
        match v {
            Value::Struct(st) if !self.opt => self.load_fields(row, st.values()),
            Value::Option(o) if self.opt => {
                let word = match o.get() {
                    Some(v) => self.kinds.first()?.encode(v)?,
                    None => 0,
                };
                *row.first_mut()? = i64::from(o.get().is_some());
                *row.get_mut(1)? = word;
                Some(())
            }
            Value::Unit => {
                *row.first_mut()? = 0;
                if self.opt {
                    *row.get_mut(1)? = 1;
                }
                Some(())
            }
            _ => None,
        }
    }
}

/// The size of a `struct` of `n` numbers.
#[inline(always)]
pub(crate) fn row_bytes(n: usize) -> usize {
    24 + 8 * n
}

/// With the number of fields in an instruction on a row: the row is an `Option` ([`RowType::opt`]).
pub(crate) const OPT: u8 = 0x80;

/// How much more a row with a value counts than one without: a `struct` of `n` fields than `()`, or `Some` of a number
/// than `None` (`n` with [`OPT`]).
#[inline(always)]
pub(crate) fn row_grow(n: u8) -> usize {
    if n & OPT != 0 {
        Value::Unit.approx_bytes()
    } else {
        row_bytes(n.into()) - Value::Unit.approx_bytes()
    }
}

/// A row in a register of the ordinary form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowAt {
    pub reg: u8,
    pub slot: Slot,
}

/// The rows of a [`TypedOp::CallReal`] or a [`ValueCall`].
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct CallRows {
    pub args: Box<[RowAt]>,
    pub ret: Option<Slot>,
}

/// The row that [`TypedOp::RowMake`] makes, and the words copied into it (to, from).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowMake {
    pub dst: u8,
    pub words: Box<[(u8, u8)]>,
}

/// A variable that is a row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowVar {
    pub reg: u8,
    pub slot: Slot,
    pub n: u8,
    /// Its size is counted.
    pub counted: bool,
    /// [`RowType::opt`].
    pub opt: bool,
}

/// What an instruction run as in the ordinary form ([`TypedOp::Other`]) needs.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Other {
    /// The words to put in the ordinary frame before it.
    pub spill: Box<[(u8, Kind)]>,
    /// The words to take from the ordinary frame after it.
    pub load: Box<[(u8, Kind)]>,
    /// The same for rows.
    pub spill_rows: Box<[RowAt]>,
    pub load_rows: Box<[RowAt]>,
    /// See [`crate::vm::Vm::vars_of`].
    pub vars: u16,
    /// What it does, if that is short enough to do without the ordinary form.
    pub quick: Option<Quick>,
}

/// An instruction on an `Option` in the ordinary frame, or on the content of a value there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Quick {
    /// Jumps unless the value is `Some` (`some`) or `None`.
    MatchOpt {
        src: R,
        some: bool,
        to: u32,
    },
    /// The content `i` of a value, which is a number.
    PayloadWord {
        dst: R,
        src: R,
        i: u8,
        kind: Kind8,
    },
    PayloadValue {
        dst: R,
        src: R,
        i: u8,
    },
    /// `Some` of a number.
    SomeWord {
        dst: R,
        a: R,
        kind: Kind8,
    },
    NoneValue {
        dst: R,
    },
    /// The number at a key of a `map` in a variable (`m[k]`).
    MapWord {
        dst: R,
        map: R,
        key: R,
        key_kind: Kind8,
        kind: Kind8,
        /// The `map` is in a temporary, which it leaves.
        take: bool,
    },
    /// Empties a register.
    Clear {
        r: R,
    },
    /// A method of a number on up to three numbers (`x.sqrt()`).
    Num {
        op: crate::value::numeric::NumMethod,
        dst: R,
        args: [R; 3],
        kinds: [Kind8; 3],
        kind: Kind8,
    },
    /// The value of a module variable, into a temporary.
    Global {
        dst: R,
        g: u32,
    },
    /// `m.get(k)`.
    MapGet {
        dst: R,
        map: R,
        key: R,
        key_kind: Kind8,
        take: bool,
    },
    /// `m.get(k)` into the row at `at`, for values that are numbers.
    MapOpt {
        at: R,
        map: R,
        key: R,
        key_kind: Kind8,
        kind: Kind8,
        take: bool,
    },
    /// `m.contains_key(k)`.
    MapHas {
        dst: R,
        map: R,
        key: R,
        key_kind: Kind8,
        take: bool,
    },
    /// `m[k] = v` and `m[k] += v` for a number `v`.
    MapSet {
        map: MapAt,
        key: R,
        src: R,
        key_kind: Kind8,
        kind: Kind8,
        op: Option<ArithOp>,
    },
}

impl Other {
    /// Whether it reads and writes only values in the ordinary frame.
    fn is_on_frame(&self) -> bool {
        self.spill.is_empty()
            && self.load.is_empty()
            && self.spill_rows.is_empty()
            && self.load_rows.is_empty()
    }
}

/// The call of a function value ([`TypedOp::CallValue`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueCall {
    pub dst: u8,
    pub callee: u8,
    pub start: u8,
    pub n: u8,
    /// The kinds of the arguments and of the return value, if none is in the ordinary frame.
    pub kinds: Option<(Box<[Kind]>, Kind)>,
    pub rows: CallRows,
    /// What a call by way of an ordinary frame needs.
    pub other: Other,
}

/// The `struct` that [`TypedOp::Make`] makes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Make {
    pub ty: u32,
    pub order: Idx<Vec<u32>>,
    /// The registers of the fields as written, and whether a value is moved out.
    pub items: Box<[(u8, Kind, bool)]>,
}

/// The number that [`TypedOp::Load`] reads.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Load {
    pub place: PlaceRef,
    pub path: Box<[u32]>,
    pub kind: Kind8,
    /// Where the number is kept to read it again ([`keep`]).
    pub keep: Option<u8>,
}

/// The number that [`TypedOp::Store`] writes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Store {
    pub place: PlaceRef,
    /// The steps from the place, with the registers of the indices.
    pub path: Box<[(PathStep, u8)]>,
    /// The operator of `+=` and the like.
    pub op: Option<ArithOp>,
    pub src: u8,
    pub kind: Kind,
    /// The copies it makes are part of the cost.
    pub charged: bool,
    /// As in [`Load`].
    pub keep: Option<u8>,
}

/// The place that [`TypedOp::PushRef`] takes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TakenPlace {
    pub place: PlaceRef,
    /// The steps from the place (fields and indices), with the registers of the indices.
    pub path: Box<[(PathStep, u8)]>,
}

/// The typed form of one `fn`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypedCode {
    pub ops: Vec<TypedOp>,
    pub inlines: Vec<TypedInline>,
    pub others: Vec<Other>,
    pub makes: Vec<Make>,
    pub loads: Vec<Load>,
    pub stores: Vec<Store>,
    pub takes: Vec<TakenPlace>,
    pub values: Vec<ValueCall>,
    pub rows: Vec<RowType>,
    pub row_makes: Vec<RowMake>,
    pub calls: Vec<CallRows>,
    /// The local variables that are rows.
    pub row_vars: Box<[RowVar]>,
    /// It has values in an ordinary frame, so that a call makes one.
    pub real: bool,
    /// It needs no ordinary frame if what it captures are words and rows.
    pub bare: bool,
    /// It, or a `fn` that it calls, has values or rows.
    pub full: bool,
    /// The kind of each local variable.
    pub locals: Box<[Kind]>,
    pub params: Box<[Kind]>,
    pub ret: Kind,
    /// The number of registers, with those of the rows.
    pub regs: u16,
    /// The number of local variables.
    pub declared: u16,
    /// The size counted for the local variables ([`crate::vm::VmConfig::max_total_bytes`]).
    pub bytes: usize,
    /// It has a loop or calls a `fn`, and gains from this form ([`RegCode::is_worth_starting`]), so that starting it is worth
    /// a conversion of the frame.
    pub long: bool,
    /// Of a label: where its typed form is entered.
    pub loops: Option<Box<Loops>>,
}

/// The loops of a label that run in the typed form. The ordinary loop enters typed code where such a loop jumps back, and
/// typed code leaves at the first instruction that has no typed form.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Loops {
    /// Where typed code is entered, in the order of the instructions.
    pub heads: Box<[Head]>,
    regs: usize,
    /// For each instruction, where its kinds start in `kinds`, plus one (`0` if typed code does not reach it).
    rows: Box<[u32]>,
    /// For each register, the kind of the word that the ordinary frame takes when typed code leaves (`None` for a register
    /// that keeps what it holds).
    kinds: Box<[Option<Kind8>]>,
}

/// The first instruction of a loop that runs in the typed form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Head {
    pub pc: u32,
    /// The first temporary that is free there. Typed code writes words for those up to `end` without looking at the
    /// ordinary frame, which is as the ordinary form does it only where they hold nothing larger than a word.
    pub free: Reg,
    /// The registers from this one on are not written by the loop.
    pub end: Reg,
    /// The loop has instructions on values ([`TypedCode::full`]).
    pub full: bool,
}

impl Loops {
    /// The kinds of the words to put in the ordinary frame before the instruction at `pc`.
    pub(crate) fn at(&self, pc: usize) -> &[Option<Kind8>] {
        let row = self.rows.get(pc).and_then(|r| (*r as usize).checked_sub(1));
        row.and_then(|r| self.kinds.get(r..r + self.regs))
            .unwrap_or_default()
    }
}

/// The typed forms of the labels. With `std`, each is made when one of its loops first jumps back, so that compiling
/// and loading do not take the time; without, when the program is made.
#[derive(Debug, Default)]
pub(crate) struct LabelForms {
    /// None is made or used (to compare with the ordinary form).
    #[cfg(test)]
    pub(crate) off: bool,
    #[cfg(feature = "std")]
    made: Vec<std::sync::OnceLock<Option<Box<TypedCode>>>>,
    #[cfg(not(feature = "std"))]
    made: Vec<Option<Box<TypedCode>>>,
}

impl Clone for LabelForms {
    fn clone(&self) -> Self {
        Self {
            #[cfg(test)]
            off: self.off,
            made: self.made.clone(),
        }
    }
}

// Made from the rest of the program
impl PartialEq for LabelForms {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl TypedCode {
    /// The rows of a call (`rows` of [`TypedOp::Call`]).
    #[inline(always)]
    pub(crate) fn call_rows(&self, rows: u16) -> Option<&CallRows> {
        self.calls.get(usize::from(rows).checked_sub(1)?)
    }

    /// Whether the parameters and the return value that are rows are those of a call with its arguments from `start`.
    fn takes_rows(&self, call: Option<&CallRows>, start: u8) -> bool {
        let given = call.map_or(&[][..], |c| &c.args[..]);
        let params = self.params.len();
        let taken = self.row_vars.iter().map(|v| usize::from(v.reg));
        taken
            .take_while(|&r| r < params)
            .eq(given.iter().map(|a| usize::from(a.reg - start)))
            && matches!(self.ret, Kind::Row(_)) == call.is_some_and(|c| c.ret.is_some())
    }
}

/// The body of a `fn` expanded into typed code ([`InlineSite`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypedInline {
    pub start: u32,
    /// The instruction after the call.
    pub ret: u32,
    pub base: u8,
    pub dst: u8,
    pub args: u8,
    pub n: u8,
    pub declared: u8,
    /// The size counted for the variables that are words or rows.
    pub bytes: usize,
    /// The arguments that are rows (from, to and the number of fields).
    pub row_args: Box<[(u8, u8, u8)]>,
    /// All the variables that are rows, the arguments first.
    pub row_vars: Box<[RowVar]>,
    /// The arguments that are values: from, to, and whether the size is counted.
    pub values: Box<[(u8, u8, bool)]>,
    /// The registers of the body that can hold a value.
    pub clear: Box<[u8]>,
    /// If it has `&mut` parameters: the number of places there are without those the body takes.
    pub refs: Option<u32>,
}

/// The kinds of the registers before an instruction.
type State = [Kind];

/// What is known of each instruction of a `fn`.
pub(crate) struct States {
    /// The number of registers.
    regs: usize,
    /// The states of all the instructions, one after another.
    kinds: Vec<Kind>,
    /// The typed form. `None` for an instruction that is never run.
    made: Vec<Option<Made>>,
    nexts: Vec<Next>,
    /// The rows of the registers, and their types.
    slots: Vec<RowAt>,
    rows: Vec<RowType>,
    /// Of a label: the instructions that have no typed form.
    lost: Vec<bool>,
    /// In a label, for each instruction, the registers from this one on hold nothing known after it.
    wrote: Vec<Reg>,
}

impl States {
    fn range(&self, pc: usize) -> core::ops::Range<usize> {
        pc * self.regs..(pc + 1) * self.regs
    }

    /// The kinds of the registers before the instruction at `pc` (`None` if it is never run).
    pub(crate) fn at(&self, pc: usize) -> Option<&[Kind]> {
        self.made.get(pc)?.as_ref()?;
        self.kinds.get(self.range(pc))
    }

    /// Where the row of type `t` in the register is.
    pub(crate) fn row(&self, reg: usize, t: u8) -> Option<(RowAt, &RowType)> {
        let at = |r: &&RowAt| usize::from(r.reg) == reg && r.slot.t == t;
        Some((*self.slots.iter().find(at)?, self.rows.get(t as usize)?))
    }
}

/// Where control goes after an instruction.
#[derive(Clone, Copy)]
struct Next {
    /// To the next instruction.
    fall: bool,
    to: Option<u32>,
}

const FALL: Next = Next {
    fall: true,
    to: None,
};

const ENDS: Next = Next {
    fall: false,
    to: None,
};

impl Program {
    /// The typed form of each `fn` that has one.
    pub(crate) fn make_typed(&self) -> Vec<Option<Box<TypedCode>>> {
        let mut called = alloc::vec![false; self.fns.len()];
        let codes = (self.fns.iter().map(|f| &f.reg)).chain(self.labels.iter().map(|l| &l.reg));
        for op in codes.flat_map(|c| &c.ops) {
            if let RegOp::CallFn { f, .. } = op {
                called[*f as usize] = true;
            }
        }
        // Typed code goes on with the function values it calls
        let mut ops = self.fns.iter().flat_map(|f| &f.reg.ops);
        if ops.any(|op| matches!(op, RegOp::CallValue { .. })) {
            let codes = (self.fns.iter().map(|f| &f.reg)).chain(self.labels.iter().map(|l| &l.reg));
            for code in codes {
                for op in &code.ops {
                    if let RegOp::MakeFn { f, .. } = op {
                        called[*f as usize] = true;
                    }
                }
                // One that captures nothing
                for k in code.consts.items() {
                    if let Value::Fn(fv) = k {
                        called[fv.f as usize] = true;
                    }
                }
            }
        }
        let mut typed: Vec<_> = (0..self.fns.len())
            .map(|f| {
                // A lambda that only instructions such as `sort_by` call runs in the ordinary form. The one of a chain of methods
                // (`xs.filter(…).map(…)`) is the loop over the list, called directly. Another that no code calls is started
                // by the host or as a value, which is worth it only if it runs for long
                let fc = &self.fns[f];
                let used = called[f] || fc.name != LAMBDA_NAME && fc.reg.runs_long();
                used.then(|| self.typed_fn(f).map(Box::new)).flatten()
            })
            .collect();
        // A `fn` that calls one without a typed form has none either
        loop {
            let lost: Vec<usize> = (0..typed.len())
                .filter(|&f| {
                    typed[f].as_ref().is_some_and(|t| {
                        t.ops.iter().any(
                            |op| matches!(op, TypedOp::Call { f, .. } if typed[*f as usize].is_none()),
                        )
                    })
                })
                .collect();
            if lost.is_empty() {
                break;
            }
            for f in lost {
                typed[f] = None;
            }
        }
        // Whether both sides of a call have the same rows, as a call in words alone needs
        let same_rows: Vec<Vec<bool>> = typed
            .iter()
            .map(|t| {
                let Some(t) = t else { return Vec::new() };
                let same = |op: &TypedOp| match *op {
                    TypedOp::Call { start, rows, f, .. } => {
                        let to = typed[f as usize].as_ref();
                        to.is_some_and(|to| to.takes_rows(t.call_rows(rows), start))
                    }
                    _ => true,
                };
                t.ops.iter().map(same).collect()
            })
            .collect();
        // A `fn` that calls one with an ordinary frame has one too
        loop {
            let real: Vec<bool> = typed
                .iter()
                .map(|t| t.as_ref().is_some_and(|t| t.real))
                .collect();
            let mut changed = false;
            for (t, same_rows) in typed.iter_mut().zip(&same_rows) {
                let Some(t) = t else { continue };
                for (op, same_rows) in t.ops.iter_mut().zip(same_rows) {
                    if let TypedOp::Call {
                        dst,
                        start,
                        rows,
                        f,
                    } = *op
                        && (real[f as usize] || !same_rows)
                    {
                        *op = TypedOp::CallReal {
                            dst,
                            start,
                            rows,
                            f,
                        };
                        t.real = true;
                        t.bare = false;
                        t.full = true;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let takes_rows: Vec<bool> = typed
            .iter()
            .map(|t| t.as_ref().is_some_and(|t| !t.row_vars.is_empty()))
            .collect();
        for op in typed.iter_mut().flatten().flat_map(|t| &mut t.ops) {
            if let TypedOp::Call {
                dst,
                start,
                rows,
                f,
            } = *op
                && (rows > 0 || takes_rows[f as usize])
            {
                *op = TypedOp::RowCall {
                    dst,
                    start,
                    rows,
                    f,
                };
            }
        }
        loop {
            let full: Vec<bool> = typed
                .iter()
                .map(|t| t.as_ref().is_some_and(|t| t.full))
                .collect();
            let calls_full = |op: &TypedOp| matches!(op, TypedOp::Call { f, .. } | TypedOp::RowCall { f, .. } if full[*f as usize]);
            let mut changed = false;
            for t in typed.iter_mut().flatten().filter(|t| !t.full) {
                t.full = t.ops.iter().any(calls_full);
                changed |= t.full;
            }
            if !changed {
                break;
            }
        }
        typed
    }

    fn typed_fn(&self, f: usize) -> Option<TypedCode> {
        let fc = &*self.fns[f];
        let long = fc.reg.runs_long();
        let (step, states) = self.typed_steps(f)?;
        let long = long && fc.reg.is_worth_starting(&states.made);
        self.typed_from(fc, &step, states, (long, &[0]))
    }

    /// The typed form of a label that has loops to run in it. Its number in typed code is after those of the `fn`s.
    fn typed_loops(&self, l: usize) -> Option<TypedCode> {
        let lc = &self.labels[l];
        let reg = &*lc.reg;
        if reg.frees.is_empty() {
            return None;
        }
        let n = reg.ops.len();
        let mut free_at = alloc::vec![Reg::MAX; n];
        for at in &reg.frees {
            if let Some(free) = free_at.get_mut(at.pc as usize) {
                *free = at.free.min(*free);
            }
        }
        // Each loop: the instructions it is made of, the first of them where it is entered
        let mut sites: Vec<Vec<core::ops::Range<usize>>> = Vec::new();
        for (pc, op) in reg.ops.iter().enumerate() {
            let head = match op {
                RegOp::Jump { to } if *to as usize <= pc => *to,
                RegOp::ForRangeBack { body, .. } | RegOp::ForNextBack { body, .. } => *body,
                _ => continue,
            } as usize;
            let free = free_at.get(head).copied().unwrap_or(Reg::MAX) as usize;
            if reg.inline_at(pc).is_some() || free < lc.locals.len() || free > reg.regs as usize {
                continue;
            }
            match sites.iter_mut().find(|s| s[0].start == head) {
                Some(s) => s[0].end = pc + 1,
                None => sites.push(alloc::vec![head..pc + 1]),
            }
        }
        for site in &mut sites {
            // With the bodies that it runs
            for op in &reg.ops[site[0].clone()] {
                if let RegOp::InlineCall { site: at } = op {
                    let at = reg.inlines.get(*at as usize)?;
                    site.push(at.start as usize..at.end as usize);
                }
            }
        }
        if sites.is_empty() {
            return None;
        }
        let fc = FnCode {
            module: lc.module,
            name: String::new(),
            reg: lc.reg.clone(),
            lines: Vec::new(),
            locals: lc.locals.clone(),
            params: 0,
            captures: 0,
            refs: Vec::new(),
            fixed: 0,
            ret: None,
            site: None,
        };
        let step = TypedStep::new(self, &fc, Rows::None)?;
        let label = InLabel {
            free_at: &free_at,
            inside: &[],
        };
        let (mut states, sites) = step.loop_states(sites, &label)?;
        let wrote = core::mem::take(&mut states.wrote);
        let regs = states.regs;
        let mut rows = alloc::vec![0; n];
        let mut kinds = Vec::new();
        for (pc, row) in rows.iter_mut().enumerate() {
            if let Some(at) = states.at(pc) {
                *row = kinds.len() as u32 + 1;
                kinds.extend(at.iter().map(|k| Kind8::of(*k)));
            }
        }
        let starts: Vec<usize> = sites.iter().map(|s| s[0].start).collect();
        let mut code = self.typed_from(&fc, &step, states, (true, &starts))?;
        code.real = true;
        let mut heads: Box<[Head]> = (sites.iter())
            .map(|site| {
                let pc = site[0].start;
                Head {
                    pc: pc as u32,
                    free: free_at[pc],
                    end: (site.iter().flat_map(|r| &wrote[r.clone()]).copied())
                        .max()
                        .unwrap_or(0),
                    full: (site.iter()).any(|r| !code.ops[r.clone()].iter().all(on_words)),
                }
            })
            .collect();
        heads.sort_unstable_by_key(|h| h.pc);
        code.full = heads.iter().any(|h| h.full);
        code.loops = Some(Box::new(Loops {
            heads,
            regs,
            rows: rows.into(),
            kinds: kinds.into(),
        }));
        Some(code)
    }

    /// The typed forms of the labels, to be made.
    pub(crate) fn label_forms(&self) -> LabelForms {
        LabelForms {
            #[cfg(test)]
            off: false,
            #[cfg(feature = "std")]
            made: (0..self.labels.len()).map(|_| Default::default()).collect(),
            #[cfg(not(feature = "std"))]
            made: (0..self.labels.len())
                .map(|l| self.typed_loops(l).map(Box::new))
                .collect(),
        }
    }

    /// The typed form of the loops of the label `l`, if it has one.
    pub(crate) fn label_form(&self, l: usize) -> Option<&TypedCode> {
        let forms = &self.typed_labels;
        #[cfg(test)]
        if forms.off {
            return None;
        }
        #[cfg(feature = "std")]
        let form = (forms.made.get(l)?)
            .get_or_init(|| self.typed_loops(l).map(Box::new))
            .as_deref();
        #[cfg(not(feature = "std"))]
        let form = forms.made.get(l)?.as_deref();
        if form.is_none() {
            self.labels[l].reg.typed_loops.set(false);
        }
        form
    }

    /// The typed form of the `fn`, or of the label, that has the number `f` in typed code.
    #[inline(always)]
    pub(crate) fn typed_code(&self, f: usize) -> Option<&TypedCode> {
        match self.typed.get(f) {
            Some(code) => code.as_deref(),
            None => self.label_code(f),
        }
    }

    #[cold]
    #[inline(never)]
    fn label_code(&self, f: usize) -> Option<&TypedCode> {
        self.label_form(f.wrapping_sub(self.fns.len()))
    }

    fn typed_from(
        &self,
        fc: &FnCode,
        step: &TypedStep<'_>,
        mut states: States,
        (long, starts): (bool, &[usize]),
    ) -> Option<TypedCode> {
        let made = core::mem::take(&mut states.made);
        let run: Vec<bool> = made.iter().map(Option::is_some).collect();
        let mut others = Vec::new();
        let mut makes = Vec::new();
        let mut loads = Vec::new();
        let mut stores = Vec::new();
        let mut takes = Vec::new();
        let mut values = Vec::new();
        let mut row_makes = Vec::new();
        let mut calls = Vec::new();
        let mut ops: Vec<TypedOp> = made
            .into_iter()
            .map(|op| {
                Some(match op.unwrap_or(Made::Op(TypedOp::Leave)) {
                    Made::Op(op) => op,
                    Made::Make(dst, make) => {
                        makes.push(make);
                        TypedOp::Make {
                            dst,
                            i: makes.len() as u32 - 1,
                        }
                    }
                    Made::Load(dst, load) => {
                        loads.push(load);
                        TypedOp::Load {
                            dst,
                            i: loads.len() as u32 - 1,
                        }
                    }
                    Made::RowMake(make) => {
                        row_makes.push(make);
                        TypedOp::RowMake {
                            i: row_makes.len() as u32 - 1,
                        }
                    }
                    Made::Call {
                        dst,
                        start,
                        f,
                        rows,
                    } => {
                        let mut at = 0;
                        if !rows.args.is_empty() || rows.ret.is_some() {
                            calls.push(rows);
                            at = u16::try_from(calls.len()).ok()?;
                        }
                        TypedOp::Call {
                            dst,
                            start,
                            rows: at,
                            f,
                        }
                    }
                    Made::Store(store) => {
                        stores.push(store);
                        TypedOp::Store {
                            i: stores.len() as u32 - 1,
                        }
                    }
                    Made::PushRef(place) => {
                        takes.push(place);
                        TypedOp::PushRef {
                            i: takes.len() as u32 - 1,
                        }
                    }
                    Made::CallValue(call) => {
                        values.push(call);
                        TypedOp::CallValue {
                            i: values.len() as u32 - 1,
                        }
                    }
                    Made::Other(o) => {
                        let quick = o.quick.is_some();
                        others.push(o);
                        let i = others.len() as u32 - 1;
                        if quick {
                            TypedOp::Quick { i }
                        } else {
                            TypedOp::Other { i }
                        }
                    }
                })
            })
            .collect::<Option<_>>()?;
        let inlines = fc
            .reg
            .inlines
            .iter()
            .map(|s| {
                let inner = &self.fns[s.f as usize];
                Some(TypedInline {
                    start: s.start,
                    ret: s.call + 1,
                    base: s.base.try_into().ok()?,
                    dst: s.dst.try_into().ok()?,
                    args: s.args.try_into().ok()?,
                    n: s.n.try_into().ok()?,
                    declared: inner.locals.len().try_into().ok()?,
                    bytes: counted_bytes(inner)
                        + ref_bytes(inner)
                        + rows_bytes(&step.row_vars(inner, s.base)),
                    refs: (!s.places.is_empty()).then_some(s.refs),
                    row_args: (0..s.n as Reg)
                        .filter_map(|i| {
                            let to = step.var_slot(s.base as Reg + i)?;
                            let from = step.slot(s.args + i, to.t)?;
                            Some((from.at, to.at, step.row_len(to.t)))
                        })
                        .collect(),
                    row_vars: step.row_vars(inner, s.base).into(),
                    values: inner.locals[..s.n as usize]
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            let k = step.declared[s.base as usize + i];
                            k.is_some_and(|k| !k.is_off_frame())
                        })
                        .map(|(i, _)| {
                            let (from, to) = (s.args as usize + i, s.base as usize + i);
                            let counted = !FnCode::is_fixed(inner.fixed, i);
                            Some((from.try_into().ok()?, to.try_into().ok()?, counted))
                        })
                        .collect::<Option<_>>()?,
                    clear: (s.base..s.base + inner.reg.regs)
                        .filter(|&r| {
                            (s.start as usize..s.end as usize).any(|pc| {
                                run[pc]
                                    && !states.kinds[pc * states.regs + r as usize].is_off_frame()
                            })
                        })
                        .map(|r| r.try_into().ok())
                        .collect::<Option<_>>()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        // After the last row has its registers, which are the same each time the kinds are followed
        keep::Keep {
            ops: &mut ops,
            loads: &mut loads,
            stores: &mut stores,
            nexts: &states.nexts,
            refs: fc.refs.len() as u32,
        }
        .run(starts, || step.word());
        let locals: Box<[Kind]> = (0..fc.locals.len())
            .map(|i| step.declared[i].unwrap_or(Kind::Unknown))
            .collect();
        let ret = step.ret_kind(fc);
        let real = !fc.refs.is_empty()
            || !ret.is_off_frame()
            || !step.declared.iter().flatten().all(|k| k.is_off_frame())
            || !ops.iter().all(|op| {
                on_words(op)
                    || matches!(
                        op,
                        TypedOp::CallReal { .. }
                            | TypedOp::RowCall { .. }
                            | TypedOp::InlineCallReal { .. }
                            | TypedOp::InlineReturnReal { .. }
                    )
            });
        let bare = !real;
        let real = real || fc.captures > 0;
        Some(TypedCode {
            ops,
            inlines,
            others,
            makes,
            loads,
            stores,
            takes,
            values,
            row_makes,
            calls,
            row_vars: step.row_vars(fc, 0).into(),
            real,
            bare,
            full: real || !states.rows.is_empty(),
            params: locals[..fc.params as usize].into(),
            locals,
            ret,
            regs: step.regs(),
            rows: states.rows,
            declared: fc.locals.len() as u16,
            bytes: counted_bytes(fc) + rows_bytes(&step.row_vars(fc, 0)),
            long,
            loops: None,
        })
    }

    /// The kinds of the registers before each instruction of the `fn` (`None` for one that is never run). `None` if it
    /// has no typed form by itself (it may still call a `fn` without one).
    pub(crate) fn typed_states(&self, f: usize) -> Option<States> {
        self.typed_steps(f).map(|(_, states)| states)
    }

    /// The code of the `fn`, or of the label, that has the number `f` in typed code.
    #[inline(always)]
    pub(crate) fn typed_reg(&self, f: usize) -> &RegCode {
        match self.fns.get(f) {
            Some(fc) => &fc.reg,
            None => self.label_reg(f),
        }
    }

    #[cold]
    #[inline(never)]
    fn label_reg(&self, f: usize) -> &RegCode {
        &self.labels[f - self.fns.len()].reg
    }

    /// Marks the labels that may have loops to run in the typed form.
    pub(crate) fn mark_typed_loops(&self) {
        for lc in &self.labels {
            lc.reg.typed_loops.set(!lc.reg.frees.is_empty());
        }
    }

    /// With `struct`s as rows if that works, otherwise without.
    fn typed_steps(&self, f: usize) -> Option<(TypedStep<'_>, States)> {
        let with = |rows: Rows| {
            let step = TypedStep::new(self, &self.fns[f], rows)?;
            let states = step.states(f)?;
            Some((step, states, rows))
        };
        let (step, states, rows) = with(Rows::All)
            .or_else(|| with(Rows::Structs))
            .or_else(|| with(Rows::None))?;
        debug_assert!(rows != Rows::None || states.rows.is_empty());
        Some((step, states))
    }

    /// The words of the local variables start at 0, which has to be that of their default values.
    fn zero_defaults(&self, f: usize) -> bool {
        self.fn_defaults[f]
            .iter()
            .all(|v| encode(v).is_none_or(|(_, word)| word == 0))
    }
}

impl RegCode {
    /// Whether it has a jump back.
    pub(crate) fn has_loop(&self) -> bool {
        (0..self.ops.len()).any(|pc| self.jumps_back(pc).is_some())
    }

    /// Whether it has a loop or calls a `fn`.
    pub(crate) fn runs_long(&self) -> bool {
        self.has_loop()
            || (self.ops.iter())
                .any(|op| matches!(op, RegOp::CallFn { .. } | RegOp::CallValue { .. }))
    }

    /// Where the instruction jumps back to.
    fn jumps_back(&self, pc: usize) -> Option<usize> {
        match &self.ops[pc] {
            RegOp::ForRangeBack { body, .. } | RegOp::ForNextBack { body, .. } => {
                Some(*body as usize)
            }
            RegOp::Jump { to } if *to as usize <= pc => Some(*to as usize),
            _ => None,
        }
    }

    /// Whether the typed form gains more than it loses, by a guess from the instructions. One that is run as in the ordinary
    /// form takes longer there, because the numbers it uses are moved from and to the words, by about what a few
    /// instructions on words gain.
    fn is_worth_starting(&self, made: &[Option<Made>]) -> bool {
        let mut depth = alloc::vec![0u8; made.len()];
        for pc in 0..self.ops.len() {
            let body = self.jumps_back(pc).and_then(|to| depth.get_mut(to..=pc));
            for d in body.into_iter().flatten() {
                *d = (*d + 1).min(3);
            }
        }
        // The code of an expanded `fn` is outside the loop of its call
        for pc in 0..depth.len() {
            if let Some(site) = self.inline_at(pc) {
                depth[pc] = (depth[pc] + depth[site.call as usize]).min(3);
            }
        }
        let gain = |m: &Made| match m {
            // One on a `map` takes about as long as in the ordinary form
            Made::Other(o) if o.quick.is_some_and(|q| q.is_on_map()) => 0,
            Made::Other(o) if o.quick.is_some_and(|q| q.is_on_numbers()) => 1,
            Made::Other(o) if o.quick.is_some() => -2,
            Made::Other(_) => -6,
            // One by way of an ordinary frame takes longer than the ordinary call
            Made::CallValue(call) if call.kinds.is_none() => -6,
            Made::Call { .. } | Made::CallValue(_) => 12,
            Made::Op(op) if on_words(op) => 1,
            _ => 3,
        };
        let gains = made.iter().zip(depth);
        let total: i64 = gains
            .filter_map(|(m, d)| Some(gain(m.as_ref()?) << (3 * d)))
            .sum();
        total >= 0
    }
}

/// Whether the instruction is on words alone, and so in the loop that runs only those ([`TypedCode::full`]).
fn on_words(op: &TypedOp) -> bool {
    !matches!(
        op,
        TypedOp::Field { .. }
            | TypedOp::FieldArith { .. }
            | TypedOp::CheckItem { .. }
            | TypedOp::Item { .. }
            | TypedOp::ItemField { .. }
            | TypedOp::ItemArith { .. }
            | TypedOp::Len { .. }
            | TypedOp::Push { .. }
            | TypedOp::Other { .. }
            | TypedOp::Quick { .. }
            | TypedOp::Next { .. }
            | TypedOp::Make { .. }
            | TypedOp::Load { .. }
            | TypedOp::Store { .. }
            | TypedOp::PushRef { .. }
            | TypedOp::Dup { .. }
            | TypedOp::CallValue { .. }
            | TypedOp::RowItem { .. }
            | TypedOp::RowNext { .. }
            | TypedOp::RowPush { .. }
            | TypedOp::CallReal { .. }
            | TypedOp::RowCall { .. }
            | TypedOp::InlineCallReal { .. }
            | TypedOp::InlineReturnReal { .. }
    )
}

/// What the typed form of a label needs to know.
struct InLabel<'a> {
    /// For each instruction, the first temporary that is free there (`Reg::MAX` if not known).
    free_at: &'a [Reg],
    /// Which instructions are of a loop to run in the typed form. Typed code leaves at the others.
    inside: &'a [bool],
}

/// Makes the kinds that differ `Unknown`. Whether anything changed.
fn merge(old: &mut State, new: &State) -> bool {
    let mut changed = false;
    for (o, n) in old.iter_mut().zip(new) {
        let k = match (*o, *n) {
            (o, n) if o == n => o,
            (Kind::Val(_), Kind::Val(_)) => ANY,
            (o, n) if o.is_off_frame() && n.is_off_frame() => Kind::Unknown,
            _ => Kind::Stale,
        };
        if *o != k {
            *o = k;
            changed = true;
        }
    }
    changed
}

/// The kind of a register of a label that two ways reach with the kinds `a` and `b`.
///
/// Typed code leaves a label where an instruction has no typed form, and the ordinary loop may read any register after
/// that, so what a register holds must not be forgotten. Here `Unknown` is a temporary that holds nothing to read, and
/// nothing larger than a word in the ordinary frame; `Stale` is one that holds nothing to read, and anything in the
/// ordinary frame. Against these the other kind stays: the way with nothing to read does not read it. `None` if one way
/// has a word that the other has not: the ordinary frame cannot take it then.
fn join(a: Kind, b: Kind) -> Option<Kind> {
    Some(match (a, b) {
        (a, b) if a == b => a,
        (Kind::Unknown, k) | (k, Kind::Unknown) => k,
        (Kind::Stale, k) | (k, Kind::Stale) if !k.is_off_frame() => k,
        (Kind::Val(_), Kind::Val(_)) => ANY,
        // Moved out of the ordinary frame
        (Kind::Unit, k) | (k, Kind::Unit) if !k.is_off_frame() => k,
        _ => return None,
    })
}

/// [`merge`] in a label. `None`, with nothing changed, if a word would be forgotten ([`join`]).
fn merge_kept(old: &mut State, new: &State) -> Option<bool> {
    let mut changed = false;
    for (o, n) in old.iter().zip(new) {
        changed |= join(*o, *n)? != *o;
    }
    if changed {
        for (o, n) in old.iter_mut().zip(new) {
            *o = join(*o, *n)?;
        }
    }
    Some(changed)
}

/// The size of variables that are rows, each with a value, that a call of the `fn` counts.
fn rows_bytes(vars: &[RowVar]) -> usize {
    // An `Option` starts as `None`
    (vars.iter().filter(|v| v.counted))
        .map(|v| match v.opt {
            true => Value::Unit.approx_bytes(),
            false => row_bytes(v.n.into()),
        })
        .sum()
}

/// The size of the local variables, that are numbers, that a call of the `fn` counts.
fn counted_bytes(fc: &FnCode) -> usize {
    (0..fc.locals.len())
        .filter(|&i| !FnCode::is_fixed(fc.fixed, i) && Kind::of_type(&fc.locals[i].ty).is_some())
        .count()
        * Value::Unit.approx_bytes()
}

/// The size that a call counts for the `&mut` parameters that [`counted_bytes`] leaves out: the ordinary frame holds `()`
/// for them.
fn ref_bytes(fc: &FnCode) -> usize {
    let counted =
        |i: usize| !FnCode::is_fixed(fc.fixed, i) && Kind::of_type(&fc.locals[i].ty).is_none();
    fc.refs.iter().filter(|&&i| counted(i as usize)).count() * Value::Unit.approx_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_fit_in_16_bytes() {
        assert!(core::mem::size_of::<TypedOp>() <= 16);
    }
}
