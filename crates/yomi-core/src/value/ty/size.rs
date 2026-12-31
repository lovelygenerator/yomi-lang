//! How large types are: the parts of a type as written, and the values its default value holds. Both can double at every
//! declaration (`type B = (A, A)`), so the compiler limits them.

use super::*;
use crate::base::hash::HashMap;

/// The most parts of a type written out with its aliases and type arguments (`list<(int, str)>` has 4). It has to be more
/// than a tuple of the most elements that holds such tuples (157).
pub(crate) const MAX_TYPE_PARTS: usize = 256;

/// The most values the default value of a declared type may hold, those inside its fields included.
pub(crate) const MAX_DEFAULT_VALUES: u32 = 4096;

impl Ty {
    /// Whether it has more than [`MAX_TYPE_PARTS`] parts. Stops counting there.
    pub(crate) fn is_too_large(&self) -> bool {
        /// What is left of `most` after the parts of `t`.
        fn left(t: &Ty, most: usize) -> Option<usize> {
            t.inner()
                .try_fold(most.checked_sub(1)?, |n, part| left(part, n))
        }
        left(self, MAX_TYPE_PARTS).is_none()
    }

    /// How many values its default value holds, itself included. `seen` keeps those of `struct`s and `enum`s.
    pub(crate) fn default_values(&self, types: &[TypeDecl], seen: &mut HashMap<Ty, u32>) -> u32 {
        self.default_values_at(types, seen, 0)
    }

    fn default_values_at(
        &self,
        types: &[TypeDecl],
        seen: &mut HashMap<Ty, u32>,
        depth: u32,
    ) -> u32 {
        // A type that needs itself (reported apart), or whose arguments double at every step
        if depth > 2 * MAX_TYPE_DEPTH || self.is_too_large() {
            return u32::MAX;
        }
        let sum = |parts: &mut dyn Iterator<Item = &Ty>, seen: &mut HashMap<Ty, u32>| {
            parts.fold(1u32, |n, t| {
                n.saturating_add(t.default_values_at(types, seen, depth + 1))
            })
        };
        match self {
            Ty::Result(t, _) => sum(&mut core::iter::once(&**t), seen),
            Ty::Tuple(ts) => sum(&mut ts.iter(), seen),
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                if let Some(&known) = seen.get(self) {
                    return known;
                }
                let Some(d) = find_type(types, n) else {
                    return 1;
                };
                let n = match &*d.kind_with(args) {
                    TypeKind::Struct { fields } => sum(&mut fields.iter().map(|(_, t)| t), seen),
                    TypeKind::Enum { variants } => {
                        sum(&mut variants.iter().take(1).flat_map(|v| &v.args), seen)
                    }
                };
                seen.insert(self.clone(), n);
                n
            }
            _ => 1,
        }
    }
}
