//! The built-in traits and what the compiler makes of them (interpolation, `==`, ordering).

use super::*;

impl Compiler<'_> {
    /// Adds the built-in traits `Eq` and `Ord` (their `impl`s are checked like those of other traits) and the `enum`
    /// `Ordering` and `JoinError`. Called before the traits of the modules are declared.
    pub(in crate::compile) fn declare_builtin_traits(&mut self) {
        let ordering = Ty::Enum(ORDERING.into(), Shared::default());
        self.types.push(TypeDecl {
            name: ORDERING.into(),
            params: Vec::new(),
            kind: TypeKind::Enum {
                variants: ["Less", "Equal", "Greater"]
                    .iter()
                    .map(|v| VariantDecl::positional(*v, Vec::new()))
                    .collect(),
            },
            evolution: Default::default(),
            projections: Vec::new(),
        });
        self.types.push(TypeDecl {
            name: crate::value::JOIN_ERROR_TYPE.into(),
            params: Vec::new(),
            kind: TypeKind::Enum {
                variants: vec![
                    VariantDecl::positional("Cancelled", Vec::new()),
                    VariantDecl::positional("Failed", vec![Ty::Str]),
                ],
            },
            evolution: Default::default(),
            projections: Vec::new(),
        });
        self.types.push(TypeDecl {
            name: RANGE.into(),
            params: Vec::new(),
            kind: TypeKind::Struct {
                fields: vec![
                    ("start".to_string().into(), Ty::Int),
                    ("end".to_string().into(), Ty::Int),
                ],
            },
            evolution: Default::default(),
            projections: Vec::new(),
        });
        // A `dyn` value of a trait whose methods take tables: the value and the function values of the methods
        let param = |n: &str| Ty::Param(n.into());
        self.types.push(TypeDecl {
            name: crate::value::DYN_TABLE_TYPE.into(),
            params: ["T", "F"]
                .iter()
                .map(|n| crate::value::TypeParam {
                    name: n.to_string().into(),
                    constraints: Vec::new(),
                })
                .collect(),
            kind: TypeKind::Struct {
                fields: vec![
                    ("value".to_string().into(), param("T")),
                    ("table".to_string().into(), param("F")),
                ],
            },
            evolution: Default::default(),
            projections: Vec::new(),
        });
        self.types.push(TypeDecl {
            name: crate::value::ITER_TYPE.into(),
            params: vec![crate::value::TypeParam {
                name: "T".to_string().into(),
                constraints: Vec::new(),
            }],
            kind: TypeKind::Struct { fields: Vec::new() },
            evolution: Default::default(),
            projections: Vec::new(),
        });
        for name in [
            crate::value::FIBER_TYPE,
            crate::value::SENDER_TYPE,
            crate::value::RECEIVER_TYPE,
        ] {
            self.types.push(TypeDecl {
                name: name.into(),
                params: vec![crate::value::TypeParam {
                    name: "T".to_string().into(),
                    constraints: Vec::new(),
                }],
                kind: TypeKind::Struct { fields: Vec::new() },
                evolution: Default::default(),
                projections: Vec::new(),
            });
        }
        let me = Ty::Param("Self".into());
        for (name, method, ret, base) in [
            ("Eq", "eq", Ty::Bool, Constraint::Eq),
            ("Ord", "cmp", ordering, Constraint::Ord),
            (
                "Lerp",
                "lerp",
                me.clone(),
                Constraint::Trait(LERP.to_string()),
            ),
            (
                DISPLAY,
                "fmt",
                Ty::Str,
                Constraint::Trait(DISPLAY.to_string()),
            ),
        ] {
            let mut params = vec![Some(me.clone()), Some(me.clone())];
            let mut names = vec!["self".to_string(), "other".to_string()];
            if name == LERP {
                params.push(Some(Ty::Float));
                names.push("x".to_string());
            }
            if name == DISPLAY {
                params.truncate(1);
                names.truncate(1);
            }
            let sig = Sig {
                defaults: vec![None; params.len()],
                params,
                names,
                ret: RetTy::Ty(ret),
                type_params: vec![TypeParam {
                    name: "Self".to_string().into(),
                    constraints: vec![base],
                }],
                yields: None,
                muts: Vec::new(),
                type_defaults: Vec::new(),
                literal_defaults: Vec::new(),
            };
            self.traits.push(TraitInfo {
                name: name.to_string(),
                module: usize::MAX,
                methods: vec![TraitMethod {
                    name: method.to_string(),
                    sig,
                    has_self: true,
                    default: None,
                    slot: self.trait_slots,
                    is_const: false,
                }],
                dyn_ok: name == DISPLAY,
                assoc: false,
                params: Vec::new(),
                base: None,
                supers: Vec::new(),
                param_bounds: Vec::new(),
                bound: None,
                generic: false,
                assoc_types: Vec::new(),
            });
            self.trait_slots += 1;
        }
        self.traits.push(TraitInfo {
            name: DEFAULT.to_string(),
            module: usize::MAX,
            methods: vec![TraitMethod {
                name: "default".to_string(),
                sig: Sig {
                    defaults: Vec::new(),
                    params: Vec::new(),
                    names: Vec::new(),
                    ret: RetTy::Ty(me.clone()),
                    type_params: vec![TypeParam {
                        name: "Self".to_string().into(),
                        constraints: vec![Constraint::Trait(DEFAULT.to_string())],
                    }],
                    yields: None,
                    muts: Vec::new(),
                    type_defaults: Vec::new(),
                    literal_defaults: Vec::new(),
                },
                has_self: false,
                default: None,
                slot: self.trait_slots,
                is_const: false,
            }],
            dyn_ok: false,
            assoc: true,
            params: Vec::new(),
            base: None,
            supers: Vec::new(),
            param_bounds: Vec::new(),
            bound: None,
            generic: false,
            assoc_types: Vec::new(),
        });
        self.trait_slots += 1;
        self.traits.push(TraitInfo {
            name: LERP_FIXED.to_string(),
            module: usize::MAX,
            methods: vec![TraitMethod {
                name: "lerp".to_string(),
                sig: Sig {
                    defaults: vec![None; 3],
                    params: vec![Some(me.clone()), Some(me.clone()), Some(Ty::Fixed)],
                    names: vec!["self".to_string(), "other".to_string(), "x".to_string()],
                    ret: RetTy::Ty(me.clone()),
                    type_params: vec![TypeParam {
                        name: "Self".to_string().into(),
                        constraints: vec![Constraint::Trait(LERP_FIXED.to_string())],
                    }],
                    yields: None,
                    muts: Vec::new(),
                    type_defaults: Vec::new(),
                    literal_defaults: Vec::new(),
                },
                has_self: true,
                default: None,
                slot: self.trait_slots,
                is_const: false,
            }],
            dyn_ok: false,
            assoc: false,
            params: Vec::new(),
            base: None,
            supers: Vec::new(),
            param_bounds: Vec::new(),
            bound: None,
            generic: false,
            assoc_types: Vec::new(),
        });
        self.trait_slots += 1;
        let item = Ty::Param("Self::Item".into());
        self.traits.push(TraitInfo {
            name: ITERATOR.to_string(),
            module: usize::MAX,
            methods: vec![TraitMethod {
                name: "next".to_string(),
                sig: Sig {
                    defaults: vec![None],
                    params: vec![Some(me.clone())],
                    names: vec!["self".to_string()],
                    ret: RetTy::Ty(Ty::option(item)),
                    type_params: vec![
                        TypeParam {
                            name: "Self".to_string().into(),
                            constraints: vec![Constraint::Trait(ITERATOR.to_string())],
                        },
                        TypeParam {
                            name: "Self::Item".to_string().into(),
                            constraints: Vec::new(),
                        },
                    ],
                    yields: None,
                    muts: vec![true],
                    type_defaults: Vec::new(),
                    literal_defaults: Vec::new(),
                },
                has_self: true,
                default: None,
                slot: self.trait_slots,
                is_const: false,
            }],
            // As `dyn Iterator<Item = int>`
            dyn_ok: true,
            assoc: false,
            params: Vec::new(),
            base: None,
            supers: Vec::new(),
            param_bounds: Vec::new(),
            bound: None,
            generic: false,
            assoc_types: vec![("Item".to_string(), Vec::new())],
        });
        self.trait_slots += 1;
        // `From<T>` and `Into<T>`: used through their instances (`From<int>`)
        let t = Ty::Param("T".into());
        for (name, method, has_self) in [(FROM, "from", false), (INTO, "into", true)] {
            let (params, names, ret) = if has_self {
                (vec![Some(me.clone())], vec!["self".to_string()], t.clone())
            } else {
                (vec![Some(t.clone())], vec!["value".to_string()], me.clone())
            };
            self.traits.push(TraitInfo {
                name: name.to_string(),
                module: usize::MAX,
                methods: vec![TraitMethod {
                    name: method.to_string(),
                    sig: Sig {
                        defaults: vec![None],
                        params,
                        names,
                        ret: RetTy::Ty(ret),
                        type_params: vec![TypeParam {
                            name: "Self".to_string().into(),
                            constraints: vec![Constraint::Trait(name.to_string())],
                        }],
                        yields: None,
                        muts: Vec::new(),
                        type_defaults: Vec::new(),
                        literal_defaults: Vec::new(),
                    },
                    has_self,
                    default: None,
                    slot: self.trait_slots,
                    is_const: false,
                }],
                dyn_ok: has_self,
                assoc: !has_self,
                params: vec!["T".to_string()],
                base: None,
                supers: Vec::new(),
                param_bounds: Vec::new(),
                bound: None,
                generic: false,
                assoc_types: Vec::new(),
            });
            self.trait_slots += 1;
        }
        debug_assert_eq!(
            self.traits[self.lerp_trait()].methods[0].slot,
            crate::program::LERP_SLOT
        );
        debug_assert_eq!(
            self.traits[self.lerp_fixed_trait()].methods[0].slot,
            crate::program::LERP_FIXED_SLOT
        );
    }

    /// Whether an `impl` of the instance `t` for `target` overlaps the built-in conversions: `From` of a type for itself,
    /// `impl Into<B> for A` beside `impl From<A> for B`, and the other way round.
    pub(super) fn conflicts_with_from(&self, t: usize, target: &Ty) -> bool {
        let Some((base, args)) = &self.traits[t].base else {
            return false;
        };
        let (Some(arg), true) = (args.first(), self.traits[*base].module == usize::MAX) else {
            return false;
        };
        let other = match self.traits[*base].name.as_str() {
            FROM if arg == target => return true,
            FROM => INTO,
            INTO => FROM,
            _ => return false,
        };
        self.trait_index(&format!("{other}<{}>", target.name()))
            .zip(type_key(arg))
            .is_some_and(|(inst, key)| self.impl_for(inst, &key).is_some())
    }

    /// The index of the built-in trait `Lerp<fixed>`.
    pub(in crate::compile) fn lerp_fixed_trait(&self) -> usize {
        self.trait_index(LERP_FIXED)
            .expect("組み込みのトレイト Lerp<fixed> は最初に宣言してある")
    }

    /// The built-in trait `Lerp<R>` written with the arguments `args`: `Lerp` and `Lerp<float>` interpolate by a
    /// `float` ratio, `Lerp<fixed>` by a `fixed` one. Any other argument is a type mismatch (`report`: report it).
    pub(in crate::compile) fn builtin_lerp(
        &mut self,
        args: &[TyName],
        pos: Pos,
        report: bool,
    ) -> Option<&'static str> {
        match args {
            [] => Some(LERP),
            [a] => match self.ty_from_name(a)? {
                Ty::Float => Some(LERP),
                Ty::Fixed => Some(LERP_FIXED),
                other => {
                    if report {
                        self.type_mismatch(a.pos, "float", &other.name());
                    }
                    None
                }
            },
            _ => {
                if report {
                    self.arg_count_error(LERP, 1, args.len(), pos);
                }
                None
            }
        }
    }

    /// The index of the built-in trait `Lerp`.
    pub(in crate::compile) fn lerp_trait(&self) -> usize {
        self.trait_index(LERP)
            .expect("組み込みのトレイト Lerp は最初に宣言してある")
    }

    /// Whether `name` is a type that the host registered for the package whose source is the current module (the source
    /// counts as the module that declares the package's types: `spec/host/03-packages.md` 3.1a).
    pub(in crate::compile) fn own_package_type(&self, name: &str) -> bool {
        name.rsplit_once("::").is_some_and(|(ns, _)| {
            self.cur_package() == Some(ns)
                && self.types[..self.registry_types]
                    .iter()
                    .any(|t| *t.name == *name)
        })
    }

    /// Makes the built-in types (`Ordering`, `Range` and the like) visible in the modules that do not declare a type of that name.
    pub(in crate::compile) fn show_ordering(&mut self) {
        for name in [
            ORDERING,
            RANGE,
            crate::value::ITER_TYPE,
            crate::value::FIBER_TYPE,
            crate::value::JOIN_ERROR_TYPE,
            crate::value::SENDER_TYPE,
            crate::value::RECEIVER_TYPE,
        ] {
            let Some(idx) = crate::value::type_index(&self.types, name) else {
                continue;
            };
            for m in &mut self.modules {
                m.type_map.entry(name.to_string()).or_insert(idx as u32);
            }
        }
    }

    /// The `eq`, `cmp` and `fmt` of the kinds of values that implement `Eq`, `Ord` and `Display`.
    pub(in crate::compile) fn builtin_impls(&self) -> [HashMap<String, u32>; 3] {
        let mut out: [HashMap<String, u32>; 3] = Default::default();
        for im in &self.impls {
            let (i, method) = match self.traits[im.trait_idx].name.as_str() {
                "Eq" => (0, "eq"),
                "Ord" => (1, "cmp"),
                DISPLAY => (2, "fmt"),
                _ => continue,
            };
            out[i].extend(im.methods.get(method).map(|&f| (im.key.clone(), f)));
        }
        out
    }

    /// Whether comparing values of `ty` can call an `eq` of a script (`ty` or a type inside it implements `Eq`).
    pub(in crate::compile) fn has_custom_eq(&self, ty: &Ty) -> bool {
        self.custom_eq_rec(ty, &mut Vec::new())
    }

    /// Whether the text of a value of `ty` can come from a `fmt` of a script (`ty` or a type inside it implements `Display`).
    pub(in crate::compile) fn has_custom_display(&self, ty: &Ty) -> bool {
        self.custom_impl_rec(ty, "Display", &mut Vec::new())
    }

    /// Whether a `dyn` value can be inside values of `ty` (also through the fields of `struct`s and `enum`s).
    pub(in crate::compile) fn reaches_dyn(&self, ty: &Ty) -> bool {
        self.inner_rec(ty, &mut Vec::new(), &|_, t| matches!(t, Ty::Dyn(_)))
    }

    fn custom_eq_rec(&self, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
        self.custom_impl_rec(ty, "Eq", seen)
    }

    /// Whether comparing values of `ty` with `==` (`eq`) or an ordering (`!eq`) can call a `fn` of a script.
    pub(in crate::compile) fn has_custom_cmp(&self, ty: &Ty, eq: bool) -> bool {
        self.custom_impl_rec(ty, if eq { "Eq" } else { "Ord" }, &mut Vec::new())
    }

    fn custom_impl_rec(&self, ty: &Ty, trait_name: &str, seen: &mut Vec<Ty>) -> bool {
        self.inner_rec(ty, seen, &|this, t| match t {
            Ty::Struct(n, _) | Ty::Enum(n, _) => this
                .trait_index(trait_name)
                .is_some_and(|tr| this.impl_index.contains_key(&(tr, n.to_string()))),
            _ => false,
        })
    }

    /// Whether `hit` holds for `ty` or a type inside its values (through `list`, `map`, `Option`, `Result` and the fields
    /// of `struct`s and `enum`s).
    fn inner_rec(&self, ty: &Ty, seen: &mut Vec<Ty>, hit: &dyn Fn(&Self, &Ty) -> bool) -> bool {
        if hit(self, ty) {
            return true;
        }
        match ty {
            Ty::Struct(..) | Ty::Enum(..) => {
                if seen.contains(ty) {
                    return false;
                }
                seen.push(ty.clone());
                let inner: Vec<Ty> = match self.kind_of(ty) {
                    Some(TypeKind::Struct { fields }) => {
                        fields.into_iter().map(|(_, t)| t).collect()
                    }
                    Some(TypeKind::Enum { variants }) => {
                        variants.into_iter().flat_map(|v| v.args).collect()
                    }
                    None => Vec::new(),
                };
                inner.iter().any(|t| self.inner_rec(t, seen, hit))
            }
            Ty::List(t) | Ty::Option(t) => self.inner_rec(t, seen, hit),
            Ty::Map(k, v) | Ty::Result(k, v) => {
                self.inner_rec(k, seen, hit) || self.inner_rec(v, seen, hit)
            }
            Ty::Tuple(ts) => ts.iter().any(|t| self.inner_rec(t, seen, hit)),
            _ => false,
        }
    }
}
