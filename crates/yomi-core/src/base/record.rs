//! Records of saves and persistent data: written as the number of fields and the fields in order, so that a field added at
//! the end does not make older bytes unreadable (`spec/host/04-save/03-body.md`, "記録").

/// Declares a record. The fields of `struct` are in every save of this format version. `added` fields came with a later
/// revision, each with the value it has in the saves without it. `held` ones are not in the bytes.
///
/// Fields are only ever appended (to `added`): never removed, reordered or given another type. See
/// `REVISION` in `vm/save.rs` and `vm/save/persistent.rs`.
macro_rules! record {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $($(#[$fmeta:meta])* $fvis:vis $field:ident: $ty:ty,)*
        }
        $(added {
            $($(#[$ameta:meta])* $avis:vis $added:ident: $aty:ty = $missing:expr,)*
        })?
        $(held {
            $($(#[$hmeta:meta])* $hvis:vis $held:ident: $hty:ty,)*
        })?
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $($(#[$fmeta])* $fvis $field: $ty,)*
            $($($(#[$ameta])* $avis $added: $aty,)*)?
            $($($(#[$hmeta])* $hvis $held: $hty,)*)?
        }

        const _: () = {
            const BASE: usize = <[&str]>::len(&[$(stringify!($field)),*]);
            const ADDED: usize = <[&str]>::len(&[$($(stringify!($added)),*)?]);

            impl serde::Serialize for $name {
                fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                    use serde::ser::SerializeSeq;
                    let mut seq = s.serialize_seq(Some(BASE + ADDED))?;
                    $(seq.serialize_element(&self.$field)?;)*
                    $($(seq.serialize_element(&self.$added)?;)*)?
                    seq.end()
                }
            }

            impl<'de> serde::Deserialize<'de> for $name {
                fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                    struct Fields;
                    impl<'de> serde::de::Visitor<'de> for Fields {
                        type Value = $name;

                        fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                            f.write_str(stringify!($name))
                        }

                        fn visit_seq<A: serde::de::SeqAccess<'de>>(
                            self,
                            mut seq: A,
                        ) -> Result<$name, A::Error> {
                            use serde::de::Error;
                            // More fields than are known are refused: the revision in the header covers them
                            if seq.size_hint().is_some_and(|n| n > BASE + ADDED) {
                                return Err(A::Error::custom("too many fields"));
                            }
                            $(let Some($field) = seq.next_element::<$ty>()? else {
                                return Err(A::Error::missing_field(stringify!($field)));
                            };)*
                            $($(let $added = match seq.next_element::<$aty>()? {
                                Some(v) => v,
                                None => $missing,
                            };)*)?
                            Ok($name {
                                $($field,)*
                                $($($added,)*)?
                                $($($held: Default::default(),)*)?
                            })
                        }
                    }
                    d.deserialize_seq(Fields)
                }
            }
        };
    };
}
pub(crate) use record;
