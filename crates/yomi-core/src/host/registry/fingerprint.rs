//! The fingerprint of the declarations of a registry (put into compiled programs and compared when they are read).

use core::fmt::Write as _;

use super::*;

impl Registry {
    /// A number made from the declarations (commands, variables, types and packages with their sources; not the functions
    /// that run commands nor descriptions). The same for the same declarations, whatever the order of registration.
    pub(crate) fn fingerprint(&self) -> u64 {
        let command_name = |b: &Option<Binding>| match b {
            Some(Binding::Command(id)) => self
                .stops
                .get(id.0 as usize)
                .map_or_else(String::new, |s| s.name.clone()),
            Some(Binding::Ignored) => "_".to_string(),
            None => String::new(),
        };
        // Each declaration is hashed on its own and the hashes are sorted, so the order of registration does not matter
        let mut lines: Vec<u64> = Vec::new();
        macro_rules! line {
            ($($arg:tt)*) => {{
                let mut h = Fnv::new();
                let _ = write!(h, $($arg)*);
                h.0
            }};
        }
        for s in &self.stops {
            let mut h = Fnv::new();
            h.bytes(b"stop ");
            s.name.feed(&mut h);
            s.args.feed(&mut h);
            s.ret.feed(&mut h);
            s.package.feed(&mut h);
            s.params.feed(&mut h);
            feed_defaults(&s.defaults, &mut h);
            s.text_param.feed(&mut h);
            s.no_history.feed(&mut h);
            let _ = write!(h, "{:?}", s.type_param);
            lines.push(h.0);
            if !s.ranges.is_empty() || s.returns_range.is_some() {
                lines.push(line!(
                    "stop_ranges {} {:?} {:?}",
                    s.name,
                    s.ranges,
                    s.returns_range
                ));
            }
        }
        for n in &self.natives {
            let package = self.packages.get(n.package).map_or("", |p| p.name.as_str());
            let mut h = Fnv::new();
            h.bytes(b"native ");
            n.name.feed(&mut h);
            matches!(n.kind, NativeKind::Query).feed(&mut h);
            n.args.feed(&mut h);
            n.ret.feed(&mut h);
            n.params.feed(&mut h);
            package.feed(&mut h);
            feed_defaults(&n.defaults, &mut h);
            n.sized.feed(&mut h);
            n.infix.feed(&mut h);
            n.internal.feed(&mut h);
            n.muts.feed(&mut h);
            n.pure.is_some().feed(&mut h);
            lines.push(h.0);
            if !n.ranges.is_empty() || n.returns_range.is_some() {
                lines.push(line!(
                    "native_ranges {} {:?} {:?}",
                    n.name,
                    n.ranges,
                    n.returns_range
                ));
            }
        }
        for o in &self.operators {
            let package = self.packages.get(o.package).map_or("", |p| p.name.as_str());
            lines.push(line!(
                "operator {} {:?} {:?} {:?} {} {package}",
                o.op,
                o.lhs,
                o.rhs,
                o.ret,
                o.native
            ));
        }
        for p in &self.packages {
            let mut h = Fnv::new();
            let _ = write!(h, "package {} {:?} {:?} ", p.name, p.namespace, p.depends);
            // The source as it is (formatting it with `{:?}` escapes every character)
            match &p.source {
                Some(src) => {
                    h.bytes(&(src.len() as u64).to_le_bytes());
                    h.bytes(src.as_bytes());
                }
                None => h.bytes(b"-"),
            }
            lines.push(h.0);
        }
        for v in &self.vars {
            lines.push(line!(
                "var {} {:?} {:?} {:?} {}",
                v.name,
                v.ty,
                v.kind,
                v.init,
                v.read_only
            ));
        }
        for t in &self.types {
            lines.push(line!("type {} {}", t.name, t.signature()));
        }
        lines.push(line!("private {:?}", self.private_fields));
        let mut aliases = self.aliases.clone();
        aliases.sort();
        lines.push(line!("aliases {aliases:?}"));
        lines.push(line!("allowed {:?}", self.allowed));
        lines.push(line!("allowed_keys {:?}", self.allowed_keys));
        if !self.field_allowed.is_empty() {
            lines.push(line!("field_allowed {:?}", self.field_allowed));
        }
        if !self.field_ranges.is_empty() {
            lines.push(line!("field_ranges {:?}", self.field_ranges));
        }
        lines.push(line!("deprecated {:?}", self.deprecated));
        lines.push(line!(
            "bindings {} {} {}",
            command_name(&self.plain),
            command_name(&self.quote),
            command_name(&self.choice)
        ));
        lines.sort_unstable();
        let mut h = Fnv::new();
        for line in &lines {
            h.bytes(&line.to_le_bytes());
        }
        h.0
    }
}

/// Puts a part of a declaration into a hash without formatting it (formatting every command with `{:?}` cost more than
/// reading a small program). Lengths and tags go in first, so different declarations do not give the same bytes.
trait Feed {
    fn feed(&self, h: &mut Fnv);
}

impl Feed for bool {
    fn feed(&self, h: &mut Fnv) {
        h.bytes(&[u8::from(*self)]);
    }
}

impl Feed for usize {
    fn feed(&self, h: &mut Fnv) {
        // As 64 bits, so 32-bit and 64-bit targets agree
        h.bytes(&(*self as u64).to_le_bytes());
    }
}

impl Feed for str {
    fn feed(&self, h: &mut Fnv) {
        self.len().feed(h);
        h.bytes(self.as_bytes());
    }
}

impl Feed for String {
    fn feed(&self, h: &mut Fnv) {
        self.as_str().feed(h);
    }
}

impl<T: Feed + ?Sized> Feed for &T {
    fn feed(&self, h: &mut Fnv) {
        (**self).feed(h);
    }
}

impl<T: Feed> Feed for Option<T> {
    fn feed(&self, h: &mut Fnv) {
        self.is_some().feed(h);
        if let Some(v) = self {
            v.feed(h);
        }
    }
}

impl<T: Feed> Feed for [T] {
    fn feed(&self, h: &mut Fnv) {
        self.len().feed(h);
        for v in self {
            v.feed(h);
        }
    }
}

impl<T: Feed> Feed for Vec<T> {
    fn feed(&self, h: &mut Fnv) {
        self.as_slice().feed(h);
    }
}

impl Feed for Ty {
    fn feed(&self, h: &mut Fnv) {
        // The tags are part of the fingerprint: a new kind of type takes a new number
        let tag: u8 = match self {
            Ty::Unit => 0,
            Ty::Int => 1,
            Ty::Float => 2,
            Ty::Fixed => 3,
            Ty::Bool => 4,
            Ty::Char => 5,
            Ty::Str => 6,
            Ty::Identity => 7,
            Ty::List(_) => 8,
            Ty::Map(..) => 9,
            Ty::Option(_) => 10,
            Ty::Result(..) => 11,
            Ty::Struct(..) => 12,
            Ty::Enum(..) => 13,
            Ty::Tuple(_) => 14,
            Ty::Fn(..) => 15,
            Ty::Dyn(_) => 16,
            Ty::Param(_) => 17,
            Ty::MutRef(_) => 18,
            Ty::Label(..) => 19,
        };
        h.bytes(&[tag]);
        match self {
            Ty::Unit
            | Ty::Int
            | Ty::Float
            | Ty::Fixed
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::Identity => {}
            Ty::List(t) | Ty::Option(t) | Ty::MutRef(t) => t.feed(h),
            Ty::Map(a, b) | Ty::Result(a, b) => {
                a.feed(h);
                b.feed(h);
            }
            Ty::Struct(name, args) | Ty::Enum(name, args) => {
                name.feed(h);
                args.feed(h);
            }
            Ty::Tuple(items) => items.feed(h),
            Ty::Fn(params, ret) | Ty::Label(params, ret) => {
                params.feed(h);
                ret.feed(h);
            }
            Ty::Dyn(name) | Ty::Param(name) => name.feed(h),
        }
    }
}

/// Default values are few, so they are formatted (only when there is one).
fn feed_defaults(defaults: &[Option<Value>], h: &mut Fnv) {
    defaults.len().feed(h);
    if defaults.iter().any(Option::is_some) {
        let _ = write!(h, "{defaults:?}");
    }
}

/// FNV-1a (the same on every platform).
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

impl core::fmt::Write for Fnv {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.bytes(s.as_bytes());
        Ok(())
    }
}
