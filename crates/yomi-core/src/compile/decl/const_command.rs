//! Compilation: constant query commands and field reads in constant expressions.
//!
//! A constant query command (registered with `PackageReg::query_const`) takes no context, so its value depends only on its
//! arguments. A constant expression calls its function directly while compiling.

use crate::compile::*;
use crate::syntax::ast::Sep;
use crate::value::OptionValue;
use crate::vm::VmErrorKind;

impl Compiler<'_> {
    /// A call `package::name(args)` of a constant query command, as a constant. `None` when `e` is not such a call (and
    /// nothing was reported); `Some(None)` when it is one and evaluating it failed (a diagnostic was emitted).
    pub(super) fn const_command(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Option<Value>> {
        let (package, member, args, p, through) = match e {
            Expr::QueryCall(package, member, args, p, ..) if !self.var_exists(package) => {
                (package.clone(), member.clone(), args.as_slice(), *p, false)
            }
            Expr::Call(name, args, p, ..)
                if (!self.md().globs.packages.is_empty() || !self.md().command_uses.is_empty())
                    && !self.var_exists(name)
                    && !self.md().fn_map.contains_key(name)
                    && Builtin::from_name(name).is_none() =>
            {
                let (package, command) = self.glob_command(name, *p)?;
                if package.is_empty() {
                    return Some(None);
                }
                // A command brought in by name (`use std::text::len`) needs no `use` of its package
                let through = self.md().command_uses.contains_key(name);
                (package, command, args.as_slice(), *p, through)
            }
            _ => return None,
        };
        let _ = hint;
        if self.peek_module(&package).is_some() {
            return None;
        }
        let name = format!("{package}::{member}");
        let info = self.registry.find_command(&name)?;
        if !info.constant {
            return None;
        }
        let pure = self.registry.pure_fn(&info.name)?;
        if info.kind != CommandKind::Query || info.type_param.is_some() {
            return None;
        }
        self.warn_alias(&name, &info, p);
        if !through {
            self.check_package_imported(&info.package, p);
        }
        self.check_internal(&info.name, p);
        let specs = Self::command_specs(&info.params, &info.defaults);
        let before = self.diags.len();
        let arranged = self.arrange_args(&name, args, &specs, p);
        if self.diags.len() > before {
            return Some(None);
        }
        if arranged.len() != info.args.len() {
            self.arg_count_error(&name, info.args.len(), arranged.len(), p);
            return Some(None);
        }
        let mut values = Vec::new();
        for (a, want) in arranged.iter().zip(&info.args) {
            let Some(v) = self.const_rec(a, Some(want)) else {
                return Some(None);
            };
            if !v.matches_in(want, &self.types) {
                self.type_mismatch(a.pos(), &want.name(), &v.ty().name());
                return Some(None);
            }
            values.push(v);
        }
        if self.registry.is_unknown_constant(&info.name) {
            self.const_unknown = true;
            return Some(Some(any_of(&info.ret, &self.types)));
        }
        match pure(&values) {
            Ok(v) if !v.depth_within(crate::value::MAX_VALUE_DEPTH) => {
                Some(self.const_failed(p, VmErrorKind::too_deep(), any_of(&info.ret, &self.types)))
            }
            Ok(v) if v.approx_bytes() > crate::VmConfig::default().max_value_bytes => {
                Some(self.const_failed(
                    p,
                    VmErrorKind::ValueTooLarge,
                    any_of(&info.ret, &self.types),
                ))
            }
            Ok(v) => Some(Some(v)),
            Err(err) => {
                Some(self.const_failed(p, VmErrorKind::from(err), any_of(&info.ret, &self.types)))
            }
        }
    }

    /// The type of what the constant command that `e` calls gives, if `e` is such a call. No diagnostics.
    pub(super) fn const_command_ret(&mut self, e: &Expr) -> Option<Ty> {
        let before = self.diags.len();
        let (package, member) = match e {
            Expr::QueryCall(package, member, ..) => (package.clone(), member.clone()),
            Expr::Call(name, _, p, ..) => {
                let found = self.glob_command(name, *p);
                self.diags.truncate(before);
                found?
            }
            Expr::Method(base, name, _, _, Sep::Dot) => {
                let receiver = self.const_quietly(base)?;
                self.const_method_command(&receiver.ty(), name)?
            }
            _ => return None,
        };
        let info = self
            .registry
            .find_command(&format!("{package}::{member}"))?;
        info.constant.then(|| info.ret.clone())
    }

    /// A tuple struct value `Name(args)` or `module::Name(args)`, as a constant. `None` when `e` is not one.
    pub(super) fn const_tuple_struct(
        &mut self,
        e: &Expr,
        hint: Option<&Ty>,
    ) -> Option<Option<Value>> {
        let lit = match e {
            Expr::Call(name, args, p, ..)
                if !self.md().fn_map.contains_key(name) && !self.var_exists(name) =>
            {
                self.tuple_struct_lit(self.cur_mod, None, name, args, *p)?
            }
            Expr::QueryCall(module, member, args, p, ..) if !self.var_exists(module) => {
                let midx = self
                    .md()
                    .imports
                    .get(module)
                    .copied()
                    .or_else(|| self.pkg_modules.get(module).copied())?;
                self.tuple_struct_lit(midx, Some(&(module.clone(), *p)), member, args, *p)?
            }
            _ => return None,
        };
        Some(lit.and_then(|lit| self.const_rec(&lit, hint)))
    }

    /// A method call `value.name(args)` that calls a constant query command of a `use`d package whose first parameter has
    /// the receiver's type (`c.with_alpha(0.5)` for `color::with_alpha(c, 0.5)`). `None` when `e` is not such a call (and
    /// nothing was reported). Only when no `fn`, inherent method or trait method of that name could be meant.
    pub(super) fn const_method(&mut self, e: &Expr) -> Option<Option<Value>> {
        let Expr::Method(base, name, args, p, Sep::Dot) = e else {
            return None;
        };
        // The receiver is computed once, and passed on as a value: computing it again for the call would double the work at
        // each method of a chain. What it reports is kept only when the call means a command
        let before = self.diags.len();
        let quiet = self.const_quiet;
        let receiver = self.const_rec(base, None);
        let command = receiver
            .as_ref()
            .and_then(|v| self.const_method_command(&v.ty(), name));
        let (Some(receiver), Some((package, member))) = (receiver, command) else {
            self.diags.truncate(before);
            self.const_quiet = quiet;
            return None;
        };
        let mut call_args = vec![Expr::Default(receiver, base.pos())];
        call_args.extend(args.iter().cloned());
        let call = Expr::QueryCall(package, member, call_args, *p, Box::default());
        self.const_command(&call, None)
    }

    /// The package and the name of the command that a method `name` of a receiver of type `ty` means.
    #[inline(never)]
    fn const_method_command(&self, ty: &Ty, name: &str) -> Option<(String, String)> {
        let mut packages: Vec<String> = self.md().pkg_imports.iter().cloned().collect();
        packages.sort();
        let found: Vec<String> = packages
            .into_iter()
            .map(|pkg| format!("{pkg}::{name}"))
            .filter(|full| {
                self.registry
                    .find_command(full)
                    .is_some_and(|i| i.kind == CommandKind::Query && i.args.first() == Some(ty))
            })
            .collect();
        let [full] = found.as_slice() else {
            return None;
        };
        if !self.const_command_meant(ty, name) {
            return None;
        }
        let (package, member) = full.split_once("::").expect("pkg::name");
        Some((package.to_string(), member.to_string()))
    }

    /// Whether no `fn`, inherent method or trait method named `name` could take a receiver of type `ty` (so that the method
    /// syntax can only mean a package's command).
    fn const_command_meant(&self, ty: &Ty, name: &str) -> bool {
        if let Ty::Struct(n, _) | Ty::Enum(n, _) = ty
            && self.inherent_fn(n, name).is_some()
        {
            return false;
        }
        if self.md().fn_map.contains_key(name)
            || self
                .md()
                .imports
                .values()
                .any(|&i| self.modules[i].fn_map.contains_key(name))
            || self
                .source_imports()
                .iter()
                .any(|(_, i)| self.modules[*i].fn_map.contains_key(name))
        {
            return false;
        }
        !self
            .visible_traits()
            .into_iter()
            .any(|(_, t)| self.traits[t].methods.iter().any(|m| m.name == name))
            && name != "fmt"
            && name != "lerp"
    }

    /// A field read `value.name` (or `value.0` of a tuple), as a constant. `None` when `e` is not a field read.
    pub(super) fn const_field(&mut self, e: &Expr) -> Option<Option<Value>> {
        let Expr::Field(base, name, pos, Sep::Dot) = e else {
            return None;
        };
        let pos = *pos;
        let Some(v) = self.const_rec(base, None) else {
            return Some(None);
        };
        Some(match &v {
            Value::Struct(st) => {
                let ty = st.ty().to_string();
                if let Some(idx) = crate::value::type_index(&self.types, &ty)
                    && self.private_type_use(idx as u32, pos)
                {
                    return Some(None);
                }
                match st.get(name) {
                    Some(f) => {
                        if self.hidden_field(&ty, name) {
                            self.private_field_error(pos, &ty, name);
                        }
                        Some(f.clone())
                    }
                    None => {
                        let fields: Vec<String> = crate::value::type_index(&self.types, &ty)
                            .and_then(|i| match &self.types[i].kind {
                                TypeKind::Struct { fields } => {
                                    Some(fields.iter().map(|(f, _)| f.to_string()).collect())
                                }
                                _ => None,
                            })
                            .unwrap_or_default();
                        let found = suggest(name, fields.iter().map(|f| f.as_str()));
                        let mut args = vec![("name", s(name)), ("type", s(&ty))];
                        if !found.is_empty() {
                            args.push(("suggestions", DiagArg::List(found)));
                        }
                        self.error(pos, DiagCode::UnknownField, args);
                        None
                    }
                }
            }
            Value::Tuple(items) => {
                let ts: Vec<Ty> = items.values().iter().map(Value::ty).collect();
                let i = self.tuple_elem(&ts, name, pos)?;
                Some(items.values()[i].clone())
            }
            other => {
                self.error(
                    pos,
                    DiagCode::InvalidOperation,
                    vec![("op", s(".")), ("type", s(&other.ty().name()))],
                );
                None
            }
        })
    }
}

/// A value of the type `ty`, in place of one that is not known. Not an empty `list` or `None`, which do not tell their type.
fn any_of(ty: &Ty, types: &[TypeDecl]) -> Value {
    match ty {
        Ty::List(t) => Value::List(vec![any_of(t, types)].into()),
        Ty::Option(t) => Value::Option(OptionValue::some(any_of(t, types))),
        ty => ty.default_in(types),
    }
}
