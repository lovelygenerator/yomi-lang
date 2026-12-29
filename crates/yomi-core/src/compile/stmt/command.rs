//! Compilation: `@` commands and calls of package functions.

use crate::compile::*;

impl Compiler<'_> {
    /// Checks the number and types of a command's arguments (emitting diagnostics). `true` if they match.
    pub(in crate::compile) fn check_command_args(
        &mut self,
        name: &str,
        want: &[Ty],
        args: &[Expr],
        types: &[Option<Ty>],
        pos: Pos,
    ) -> bool {
        if want.len() != args.len() {
            self.arg_count_error(name, want.len(), args.len(), pos);
            return false;
        }
        let params = self.registry.find_command(name).map(|i| i.params);
        for (i, ((want, got), a)) in want.iter().zip(types).zip(args).enumerate() {
            let param = params.as_ref().and_then(|p| p.get(i).cloned().flatten());
            self.check_arg_type((name, i, param.as_deref()), a, Some(want), got.as_ref());
        }
        self.check_allowed_values(name, args);
        self.check_arg_ranges(name, args);
        true
    }

    /// Checks integer literals written for parameters with ranges (`value_out_of_range`; other values are checked when
    /// the command is called).
    fn check_arg_ranges(&mut self, name: &str, args: &[Expr]) {
        let Some(info) = self.registry.find_command(name) else {
            return;
        };
        for (i, (r, a)) in info.ranges.iter().zip(args).enumerate() {
            if let (Some(r), Some(v)) = (r, int_literal(a)) {
                let param = info.params.get(i).cloned().flatten().unwrap_or_default();
                self.check_in_range((&info.name, &param), *r, v, a.pos());
            }
        }
    }

    /// Reports `value_out_of_range` when `v` is not in `r` (`owner` is the command and parameter, or the type and field).
    pub(in crate::compile) fn check_in_range(
        &mut self,
        owner: (&str, &str),
        r: crate::IntRange,
        v: i64,
        at: Pos,
    ) {
        if !r.contains(v) {
            self.error(
                at,
                DiagCode::ValueOutOfRange,
                vec![
                    ("value", DiagArg::Int(v)),
                    ("command", s(owner.0)),
                    ("param", s(owner.1)),
                    ("range", s(&r.to_string())),
                ],
            );
        }
    }

    /// Checks the arguments of parameters with allowed values and keys (`value_not_allowed`, `key_not_allowed`,
    /// `literal_required`).
    fn check_allowed_values(&mut self, name: &str, args: &[Expr]) {
        let registry = self.registry;
        if registry.allowed.is_empty() {
            return;
        }
        let Some(info) = registry.find_command(name) else {
            return;
        };
        let param_name = |i: usize| info.params.get(i).cloned().flatten().unwrap_or_default();
        let literal_required = |c: &mut Self, a: &Expr, i: usize| {
            c.error(
                a.pos(),
                DiagCode::LiteralRequired,
                vec![("command", s(&info.name)), ("param", s(&param_name(i)))],
            );
        };
        // The values written for parameters with allowed values (`None` when not allowed or not a literal)
        let mut chosen: Vec<Option<String>> = vec![None; args.len()];
        for (i, a) in args.iter().enumerate() {
            let Some(set) = registry.allowed(&info.name, i) else {
                continue;
            };
            match str_literal(a) {
                Some(v) if set.contains_key(&v) => chosen[i] = Some(v),
                Some(v) => {
                    let found = suggest(&v, set.keys().map(String::as_str));
                    let mut diag = vec![
                        ("value", s(&v)),
                        ("command", s(&info.name)),
                        ("param", s(&param_name(i))),
                    ];
                    if !found.is_empty() {
                        diag.push(("suggestions", DiagArg::List(found)));
                    }
                    self.error(a.pos(), DiagCode::ValueNotAllowed, diag);
                }
                None => literal_required(self, a, i),
            }
        }
        for (i, a) in args.iter().enumerate() {
            let Some(marked) = registry.allowed_keys_for(&info.name, i) else {
                continue;
            };
            let entries = match a {
                Expr::Default(..) => continue,
                Expr::Map(entries, _) => entries,
                _ => {
                    literal_required(self, a, i);
                    continue;
                }
            };
            let Some(value) = chosen.get(marked.by).cloned().flatten() else {
                continue;
            };
            let empty = Default::default();
            let keys = marked.keys.get(&value).unwrap_or(&empty);
            for (k, _) in entries {
                match str_literal(k) {
                    Some(key) if keys.contains_key(&key) => {}
                    Some(key) => {
                        let found = suggest(&key, keys.keys().map(String::as_str));
                        let mut diag = vec![
                            ("key", s(&key)),
                            ("value", s(&value)),
                            ("command", s(&info.name)),
                            ("param", s(&param_name(i))),
                        ];
                        if !found.is_empty() {
                            diag.push(("suggestions", DiagArg::List(found)));
                        }
                        self.error(k.pos(), DiagCode::KeyNotAllowed, diag);
                    }
                    None => literal_required(self, k, i),
                }
            }
        }
    }

    /// Checks the value written for a field with allowed values ([`crate::Registry::allowed_field_values`]); `value` is `None` for
    /// a compound assignment, which cannot write a literal.
    pub(in crate::compile) fn check_field_value(
        &mut self,
        ty: &str,
        field: &str,
        value: Option<&Expr>,
        pos: Pos,
    ) {
        if let Some(r) = self.registry.field_range_of(ty, field)
            && let Some(e) = value
            && let Some(v) = int_literal(e)
        {
            self.check_in_range((ty, field), r, v, e.pos());
        }
        if self.registry.allowed_field(ty, field).is_none() {
            return;
        }
        let at = value.map_or(pos, Expr::pos);
        match value.and_then(str_literal) {
            Some(v) => self.check_field_str(ty, field, &v, at),
            None => self.error(
                at,
                DiagCode::LiteralRequired,
                vec![("command", s(ty)), ("param", s(field))],
            ),
        }
    }

    /// Checks a string decided for a field with allowed values (a literal, or the value of a constant expression).
    pub(in crate::compile) fn check_field_str(&mut self, ty: &str, field: &str, v: &str, at: Pos) {
        let Some(set) = self.registry.allowed_field(ty, field) else {
            return;
        };
        if set.contains_key(v) {
            return;
        }
        let found = suggest(v, set.keys().map(String::as_str));
        let mut diag = vec![("value", s(v)), ("command", s(ty)), ("param", s(field))];
        if !found.is_empty() {
            diag.push(("suggestions", DiagArg::List(found)));
        }
        self.error(at, DiagCode::ValueNotAllowed, diag);
    }

    /// Reports `internal_command` when a command that only its package's source can call is called from elsewhere.
    pub(in crate::compile) fn check_internal(&mut self, name: &str, pos: Pos) {
        if let Some(p) = self.registry.internal_package(name)
            && self.cur_package() != Some(p)
        {
            self.name_error(pos, DiagCode::InternalCommand, name);
        }
    }

    /// When using a package's command, checks that the package is `use`d.
    pub(in crate::compile) fn check_package_imported(
        &mut self,
        package: &Option<String>,
        pos: Pos,
    ) {
        if let Some(p) = package {
            if self.package_through.as_ref() == Some(p) {
                return;
            }
            if self.md().pkg_imports.contains(p) {
                self.mark_import(p);
            } else {
                self.module_not_imported(pos, p);
            }
        }
    }

    /// A call of an effect command (`@package.command(args)`). If `bind` is false, it is a statement and the return value is
    /// discarded. If true, it is the right-hand side of `let` or `=`, and the return type is returned (commands returning `()`
    /// give `invalid_command_use`).
    pub(in crate::compile) fn effect_call(
        &mut self,
        info: &crate::host::registry::CommandInfo,
        call: &CommandCall,
        bind: bool,
    ) -> Typed {
        let (written, pos) = (call.name.as_str(), call.pos);
        let specs = Self::command_specs(&info.params, &info.defaults);
        let arranged = self.arrange_args(written, &call.args, &specs, pos);
        let args = arranged.as_slice();
        let name = info.name.as_str();
        // Only stop lines can have stable IDs
        if let Some(sid) = &call.id {
            self.error(
                sid.pos,
                DiagCode::StableIdNotAllowed,
                vec![("id", s(&sid.id)), ("reason", s("effect"))],
            );
        }
        let (types, ids) =
            self.command_args(written, args, (&info.args, &info.params, &info.muts), pos);
        self.check_package_imported(&info.package, pos);
        self.check_internal(name, pos);
        let unit = bind && info.ret == Ty::Unit;
        if !self.check_command_args(written, &info.args, args, &types, pos) {
            return (bind.then(|| info.ret.clone()), self.error_node());
        }
        self.record_call(
            name,
            (info.kind, &info.params, &info.args),
            &call.args,
            &call.spans,
            pos,
        );
        let native = self.native_index(name);
        // Even for functions that return values, an `@` statement discards the return value
        let id = self.node(ExprKind::CallEffect { native, args: ids }, pos.line);
        if unit {
            return self.unit_of_call(pos, written, id);
        }
        (bind.then(|| info.ret.clone()), id)
    }

    /// The sequential number of an effect or query command used (added on first use).
    pub(in crate::compile) fn native_index(&mut self, name: &str) -> u32 {
        match self.natives.iter().position(|c| c == name) {
            Some(i) => i as u32,
            None => {
                self.natives.push(name.to_string());
                (self.natives.len() - 1) as u32
            }
        }
    }

    /// A call of a query command (`package.command(args)` in an expression).
    pub(in crate::compile) fn query_call(
        &mut self,
        package: &str,
        member: &str,
        args: &[Expr],
        p: Pos,
        (spans, want_value): (Option<&CallSpans>, bool),
    ) -> Typed {
        let written_args = args;
        if (package, member) == ("text", "fill") {
            self.note_templates(args.iter());
        }
        if let Some(r) = self.qualified_trait_call((None, package), member, args, p) {
            return r;
        }
        if !self.var_exists(package)
            && let Some(f) = self.inherent_path(&Expr::Name(package.to_string(), p), member)
        {
            return self.inherent_path_call(f, args, p, want_value);
        }
        if let Some(r) = self.assoc_fn_call(
            &Expr::Name(package.to_string(), p),
            member,
            args,
            p,
            want_value,
        ) {
            return r;
        }
        if let Some(r) = self.std_constructor(package, member, args, p) {
            return r;
        }
        let name = format!("{package}::{member}");
        // A command of a package that modules pass on, written as a path (`facade::probe::get()`)
        if package.contains("::")
            && let Some((pkg, ..)) = self.passed_package_at(package)
        {
            let (head, _) = package.split_once("::").expect("2 語以上");
            self.mark_import(head);
            let outer = self.package_through.replace(pkg.clone());
            let r = self.query_call(&pkg, member, args, p, (spans, want_value));
            self.package_through = outer;
            return r;
        }
        // A `fn` of this module or an `use`d module (`module.name(...)`)
        if let Some(midx) = self.peek_module(package) {
            if let Some(&flat) = self.modules[midx].fn_map.get(member) {
                let (t, id) = self.fn_call(flat, &name, args, (p, true), spans);
                return (t, id);
            }
            let held = Expr::Qualified(package.to_string(), member.to_string(), p);
            if let Some(r) = self.held_fn_call((midx, held), member, args, p) {
                return r;
            }
            // A command of a package the module passes on by `pub use package::*` (`facade::len(…)`)
            if let Some((pkg, cmd)) = self.passed_package_command(midx, member) {
                self.mark_import(package);
                let outer = self.package_through.replace(pkg.clone());
                let r = self.query_call(&pkg, &cmd, args, p, (spans, want_value));
                self.package_through = outer;
                return r;
            }
            // A command the module brought in without `pub` (`use std::text::len` in `facade`)
            if let Some(r) = self
                .command_reexports
                .iter()
                .find(|r| r.owner == midx && r.local == member)
            {
                let decl = Some((r.owner, r.decl_at));
                self.discard_exprs(args);
                self.mark_import(package);
                self.private_item_error(p, &name, decl);
                return self.failed();
            }
            self.discard_exprs(args);
            self.unknown_function(midx, package, member, p);
            return self.failed();
        }
        // A `fn` of a package's source (`tween::from(…)`)
        if let Some(midx) = self.pkg_source(package)
            && let Some(&flat) = self.modules[midx].fn_map.get(member)
        {
            return self.fn_call(flat, &name, args, (p, true), spans);
        }
        if self.module_last.contains_key(package) && !self.registry.has_namespace(package) {
            self.discard_exprs(args);
            self.module_not_imported(p, package);
            return self.failed();
        }
        let found_info = self.registry.find_command(&name);
        // A constant query command can be called in a `const fn` body
        let constant = found_info.as_ref().is_some_and(|i| i.constant);
        if found_info.is_some()
            && (self.impure_use(p, "command")
                || (!constant && self.const_violation(p, "command", &name))
                || (!constant && self.contract_impure(p, "command", &name)))
        {
            self.discard_exprs(args);
            return self.failed();
        }
        if let Some(info) = &found_info
            && info.kind != CommandKind::Query
        {
            self.discard_exprs(args);
            self.invalid_command_use(p, &name, info.kind.name(), "needs_at");
            return self.failed();
        }
        if let Some(info) = found_info.clone()
            && info.type_param.is_some()
        {
            return self.generic_query_call(info, args, p, (spans, want_value));
        }
        let arranged = match &found_info {
            Some(i) => {
                let specs = Self::command_specs(&i.params, &i.defaults);
                self.arrange_args(&name, args, &specs, p)
            }
            None => args.to_vec(),
        };
        let args = arranged.as_slice();
        let (want, params, muts) = match &found_info {
            Some(i) => (i.args.clone(), i.params.clone(), i.muts.clone()),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        let (types, ids) = self.command_args(&name, args, (&want, &params, &muts), p);
        let Some(info) = self.registry.find_command(&name) else {
            if self.registry.has_namespace(package) {
                if self.package_through.as_deref() == Some(package) {
                    let found = self.suggest_command(&name);
                    self.error(p, DiagCode::UnknownCommand, name_args(&name, found));
                } else if self.md().pkg_imports.contains(package) {
                    self.mark_import(package);
                    if let Some(new) = name
                        .strip_prefix("math::")
                        .and_then(|n| crate::value::numeric::legacy_math(n, false))
                    {
                        self.error(
                            p,
                            DiagCode::LegacyMathFunction,
                            vec![("name", s(&name)), ("suggestion", s(new))],
                        );
                        return self.failed();
                    }
                    let found = self.suggest_command(&name);
                    self.error(p, DiagCode::UnknownCommand, name_args(&name, found));
                } else {
                    self.module_not_imported(p, package);
                }
            } else if self.module_last.contains_key(package) || self.is_import(package) {
                let found = self.suggest_command(&name);
                self.error(p, DiagCode::UnknownCommand, name_args(&name, found));
            } else {
                self.unknown_module(package, p, false, "module");
            }
            return self.failed();
        };
        self.warn_alias(&name, &info, p);
        self.check_package_imported(&info.package, p);
        self.check_internal(&info.name, p);
        if !self.check_command_args(&name, &info.args, args, &types, p) {
            return (Some(info.ret), self.error_node());
        }
        if let Some(spans) = spans {
            self.record_call(
                &info.name,
                (info.kind, &info.params, &info.args),
                written_args,
                spans,
                p,
            );
        }
        let native = self.native_index(&info.name);
        let id = self.node(ExprKind::CallQuery { native, args: ids }, p.line);
        if info.ret == Ty::Unit {
            if want_value {
                return self.unit_of_call(p, &name, id);
            }
            return (None, id);
        }
        (Some(info.ret), id)
    }

    /// A call of a generic query (`json::from_str(s)`): decides `T` like a generic `fn`, and passes the decided type as a
    /// hidden last argument.
    fn generic_query_call(
        &mut self,
        info: crate::host::registry::CommandInfo,
        args: &[Expr],
        p: Pos,
        (spans, want_value): (Option<&CallSpans>, bool),
    ) -> Typed {
        let name = info.name.clone();
        let specs = Self::command_specs(&info.params, &info.defaults);
        let arranged = self.arrange_args(&name, args, &specs, p);
        self.warn_alias(&name, &info, p);
        self.check_package_imported(&info.package, p);
        self.check_internal(&info.name, p);
        if let Some(spans) = spans {
            self.record_call(
                &info.name,
                (info.kind, &info.params, &info.args),
                args,
                spans,
                p,
            );
        }
        let tp = info.type_param.clone().expect("generic");
        let sig = Sig {
            params: info.args.iter().cloned().map(Some).collect(),
            names: info
                .params
                .iter()
                .map(|n| n.clone().unwrap_or_default())
                .collect(),
            defaults: info.defaults.clone(),
            ret: RetTy::Ty(info.ret.clone()),
            type_params: if info
                .args
                .iter()
                .any(|a| a.mentions_param(crate::host::package::INFERRED_PARAM))
            {
                vec![
                    tp.clone(),
                    crate::value::TypeParam {
                        name: crate::host::package::INFERRED_PARAM.into(),
                        constraints: Vec::new(),
                    },
                ]
            } else {
                vec![tp.clone()]
            },
            yields: None,
            muts: Vec::new(),
            type_defaults: Vec::new(),
            literal_defaults: Vec::new(),
        };
        let native = self.native_index(&info.name);
        let decided = core::cell::RefCell::new(None);
        let key = crate::compile::decl::generic::fresh_name(&tp.name);
        let (t, id) = self.call_with_sig(sig, &name, &arranged, p, want_value, &|_, s, ids| {
            *decided.borrow_mut() = s.get(&key).cloned();
            ExprKind::CallQuery { native, args: ids }
        });
        let Some(ty) = decided.into_inner() else {
            return (t, id);
        };
        if t.is_none() {
            return (t, id);
        }
        // In a generic `fn`, `T` may be that `fn`'s type parameter, which is not known until it runs
        if ty.contains_param() && info.ret.mentions_param(&tp.name) {
            self.error(p, DiagCode::CannotInferType, vec![]);
            return (None, id);
        }
        let map = [(tp.name.as_ref(), &ty)];
        let args: Vec<Ty> = info.args.iter().map(|a| a.put_params(&map)).collect();
        if !args.iter().all(|a| self.type_args_fit(a, p)) {
            return (None, id);
        }
        let arg = self.type_arg(ty).encode();
        let hidden = self.node(ExprKind::Const(arg), p.line);
        if let ExprKind::CallQuery { args, .. } = &mut self.ctx().ir.exprs[id].kind {
            args.push(hidden);
        }
        (t, id)
    }

    /// The type decided for a generic query, with the declarations it reaches and their fields' default values.
    fn type_arg(&mut self, ty: Ty) -> crate::value::TypeArg {
        let mut todo = vec![ty.clone()];
        let mut decls: Vec<TypeDecl> = Vec::new();
        while let Some(t) = todo.pop() {
            let mut uses = Vec::new();
            t.collect_uses(&mut uses);
            for u in uses {
                let (Ty::Struct(n, _) | Ty::Enum(n, _)) = u else {
                    continue;
                };
                if decls.iter().any(|d| *d.name == n[..]) {
                    continue;
                }
                let Some(d) = crate::value::find_type(&self.types, n) else {
                    continue;
                };
                todo.extend(d.kind.field_types().cloned());
                decls.push(d.clone());
            }
        }
        let mut defaults = Vec::new();
        for d in &decls {
            let TypeKind::Struct { fields } = &d.kind else {
                continue;
            };
            for (f, _) in fields {
                if let Some(Some(v)) = self.field_default(&d.name, f) {
                    defaults.push((d.name.to_string(), f.to_string(), v));
                }
            }
        }
        crate::value::TypeArg::new(ty, decls, defaults)
    }

    /// The arguments of a command call: `&mut` arguments for the parameters that rewrite a place, values for the others.
    fn command_args(
        &mut self,
        written: &str,
        args: &[Expr],
        (want, params, muts): (&[Ty], &[Option<String>], &[bool]),
        pos: Pos,
    ) -> (Vec<Option<Ty>>, Vec<ExprId>) {
        let start = self.ref_log.len();
        let mut direct = Vec::new();
        let out = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let is_mut = muts.get(i) == Some(&true);
                let name = params.get(i).and_then(Option::as_deref);
                let (t, id) = self.arg_ir((written, i, name), a, want.get(i), is_mut, &mut direct);
                let id = if is_mut {
                    id
                } else {
                    self.hoist_arg(args, i, t.as_ref(), id)
                };
                (t, id)
            })
            .unzip();
        self.check_ref_conflicts(start, &direct, pos);
        out
    }

    /// The command a written path names through modules that pass its package on (`facade::probe::get`,
    /// `facade::len`), with the package; `private_item` when the current module cannot reach the package.
    fn command_through(&mut self, written: &str, pos: Pos) -> Option<(String, String)> {
        if self.registry.find_command(written).is_some() || self.lookup_fn(written).is_some() {
            return None;
        }
        let (full, pkg) = self.passed_command(written)?;
        let (m, _) = written.rsplit_once("::").expect("パス");
        if let Some((_, false, decl, key)) = self.passed_package_at(m)
            && self.module_path_reports.insert((self.cur_mod, pos))
        {
            self.private_item_error(pos, &key, decl);
        }
        let head = written.split("::").next().unwrap_or(written);
        self.mark_import(head);
        Some((full, pkg))
    }

    /// An `@` statement.
    pub(in crate::compile) fn command(&mut self, call: &CommandCall, out: &mut Vec<StmtId>) {
        if let Some((full, pkg)) = self.command_through(&call.name, call.pos) {
            self.own_head_of_command(call);
            let full = CommandCall {
                name: full,
                ..call.clone()
            };
            let outer = self.package_through.replace(pkg);
            let outer_w = self.written_through.replace(call.name.clone());
            self.command(&full, out);
            self.written_through = outer_w;
            self.package_through = outer;
            return;
        }
        self.own_head_of_command(call);
        if call.question {
            if let Some(info) = self.registry.find_command(&call.name)
                && info.kind == CommandKind::Stop
            {
                self.warn_stop_without_at(call, &call.name);
            }
            let (_, expr) = self.question_command(call, None);
            self.push_stmt(out, StmtKind::Eval(expr), call.pos.line);
            return;
        }
        let found = if self.registry.find_command(&call.name).is_none() {
            self.fn_statement(call, false)
        } else {
            None
        };
        let (_, expr) = match found {
            Some(r) => r,
            None => self.command_call(call, false, None),
        };
        self.push_stmt(out, StmtKind::Eval(expr), call.pos.line);
    }

    /// Whether `name` is a built-in function that is called as a statement (`assert`, `todo`), not hidden by a declaration.
    pub(in crate::compile) fn is_statement_builtin(&self, name: &str) -> bool {
        (name == "todo" || crate::compile::expr::is_assert(name)) && self.is_builtin_generic(name)
    }

    /// A stop command called as a statement without `@` (a core language file): warns `stop_call_without_at`.
    fn warn_stop_without_at(&mut self, call: &CommandCall, written: &str) {
        if !call.spans.at {
            // The path as written, for a command reached through modules that pass its package on
            let written = self
                .written_through
                .clone()
                .unwrap_or_else(|| written.to_string());
            self.warn(
                call.pos,
                DiagCode::StopCallWithoutAt,
                vec![("name", DiagArg::Str(written))],
            );
        }
    }

    /// `@command(args)` on the right-hand side of `let` or `=`. Returns the return type (the type of the `let` variable). Any
    /// type a local variable can hold can be received, as from a `fn`.
    pub(in crate::compile) fn bound_command(
        &mut self,
        call: &CommandCall,
        hint: Option<&Ty>,
    ) -> Typed {
        self.command_call(call, true, hint)
    }

    /// An `@` call written where it cannot be (`invalid_command_use` with `reason`; `unknown_command` if no `fn` or command
    /// has the name).
    pub(in crate::compile) fn misplaced_command(&mut self, call: &CommandCall, reason: &str) {
        self.discard_exprs(&call.args);
        let kind = match self.registry.find_command(&call.name) {
            Some(info) => info.kind.name(),
            None if self.lookup_fn(&call.name).is_some()
                || self.is_statement_builtin(&call.name) =>
            {
                "fn"
            }
            None => {
                self.unknown_command(&call.name, call.pos);
                return;
            }
        };
        self.invalid_command_use(call.pos, &call.name, kind, reason);
    }

    pub(in crate::compile) fn invalid_command_use(
        &mut self,
        pos: Pos,
        name: &str,
        kind: &str,
        reason: &str,
    ) {
        self.error(
            pos,
            DiagCode::InvalidCommandUse,
            vec![("name", s(name)), ("kind", s(kind)), ("reason", s(reason))],
        );
    }

    /// The candidates for the command `name` (`package::command`).
    fn suggest_command(&self, name: &str) -> Vec<String> {
        suggest_call(name, &self.registry.command_names().collect::<Vec<_>>())
    }

    /// `unknown_command` for an `@` call. The suggestions are command names and the `fn`s callable with the written path.
    pub(in crate::compile) fn unknown_command(&mut self, written: &str, pos: Pos) {
        let fns: Vec<String> = match written.rsplit_once("::") {
            None => self.md().fn_map.keys().cloned().collect(),
            Some((m, _)) => self
                .peek_module(m)
                .or_else(|| self.pkg_source(m))
                .map(|midx| {
                    let keys = self.modules[midx].fn_map.keys();
                    keys.map(|f| format!("{m}::{f}")).collect()
                })
                .unwrap_or_default(),
        };
        let candidates: Vec<&str> = self
            .registry
            .command_names()
            .chain(fns.iter().map(String::as_str))
            .chain(["assert", "assert_eq", "assert_ne", "todo"])
            .collect();
        let found = suggest_call(written, &candidates);
        self.error(pos, DiagCode::UnknownCommand, name_args(written, found));
    }

    /// The warning for calling by an old name (alias) (`deprecated_command_name`).
    pub(in crate::compile) fn warn_alias(
        &mut self,
        written: &str,
        info: &crate::host::registry::CommandInfo,
        pos: Pos,
    ) {
        let new = match (&info.deprecated, info.via_alias) {
            (Some(instead), _) => instead,
            (None, true) => &info.name,
            (None, false) => return,
        };
        self.warn(
            pos,
            DiagCode::DeprecatedCommandName,
            vec![("name", s(written)), ("new", s(new))],
        );
    }

    /// `own_module_path` for `@main::f()` in `main` (the path starts right after `@`).
    fn own_head_of_command(&mut self, call: &CommandCall) {
        if call.name.contains("::") {
            let head = Pos {
                line: call.pos.line,
                col: call.pos.col + 1,
            };
            self.check_own_head(&call.name, head);
        }
    }

    /// A command call. If `bind` is true, the return value is received (the return type is returned).
    pub(in crate::compile) fn command_call(
        &mut self,
        call: &CommandCall,
        bind: bool,
        hint: Option<&Ty>,
    ) -> Typed {
        self.own_head_of_command(call);
        let (written, args, id, pos) = (call.name.as_str(), &call.args, call.id.as_ref(), call.pos);
        if let Some(sid) = id {
            self.reject_script_syntax("id", sid.pos);
        }
        let found = self.registry.find_command(written);
        if found.is_none()
            && let Some((full, pkg)) = self.command_through(written, pos)
        {
            let full = CommandCall {
                name: full,
                ..call.clone()
            };
            let outer = self.package_through.replace(pkg);
            let outer_w = self.written_through.replace(written.to_string());
            let r = self.command_call(&full, bind, hint);
            self.written_through = outer_w;
            self.package_through = outer;
            return r;
        }
        if found.is_none()
            && let Some((pkg, cmd)) = self.glob_command(written, pos)
        {
            if pkg.is_empty() {
                self.discard_exprs(args);
                return self.failed();
            }
            let full = CommandCall {
                name: format!("{pkg}::{cmd}"),
                ..call.clone()
            };
            let outer = self.package_through.replace(pkg);
            let r = self.command_call(&full, bind, hint);
            self.package_through = outer;
            return r;
        }
        if let Some(info) = &found
            && ((self.in_fn() && info.kind != CommandKind::Query)
                || (self.value_depth > 0 && info.kind == CommandKind::Stop))
        {
            // Effect and stop commands cannot be called inside a `fn` (errors in arguments are still found)
            self.discard_exprs(args);
            self.not_allowed_in_fn(&format!("@{written}"), pos);
            return self.failed();
        }
        if found.is_some() && self.const_violation(pos, "command", written) {
            self.discard_exprs(args);
            return self.failed();
        }
        // From here, `name` is the official name (if called by an old name, emit a warning)
        let name = found
            .as_ref()
            .map_or(written, |i| i.name.as_str())
            .to_string();
        let name = name.as_str();
        if let Some(info) = &found {
            self.warn_alias(written, info, pos);
            match info.kind {
                CommandKind::Effect => return self.effect_call(info, call, bind),
                // A query that only rewrites places given with `&mut` is a statement
                CommandKind::Query
                    if !bind && info.ret == Ty::Unit && info.muts.contains(&true) =>
                {
                    let (pkg, member) = info.name.split_once("::").unwrap_or(("", &info.name));
                    let (pkg, member) = (pkg.to_string(), member.to_string());
                    return self.query_call(&pkg, &member, args, pos, (Some(&call.spans), false));
                }
                CommandKind::Query => {
                    // Query commands are called inside expressions (without `@`)
                    self.discard_exprs(args);
                    self.invalid_command_use(pos, written, info.kind.name(), "query_with_at");
                    return self.failed();
                }
                CommandKind::Stop => {
                    if !bind {
                        self.warn_stop_without_at(call, written);
                    }
                }
            }
        }
        let arranged = match &found {
            Some(i) => {
                let specs = Self::command_specs(&i.params, &i.defaults);
                self.arrange_args(written, args, &specs, pos)
            }
            None => args.clone(),
        };
        let args = &arranged;
        let generic = found.as_ref().and_then(|i| i.type_param.clone());
        let want = self
            .registry
            .command_id(name)
            .map(|id| self.registry.command(id).args.clone());
        let mut decided = HashMap::default();
        let (types, stop_args): (Vec<Option<Ty>>, Vec<StopArg>) = match (&generic, &want) {
            (Some(tp), Some(w)) => {
                self.generic_stop_args(tp, w, (args, hint), &mut decided, found.as_ref())
            }
            _ => args
                .iter()
                .enumerate()
                .map(|(i, a)| self.stop_arg(a, want.as_ref().and_then(|w| w.get(i))))
                .unzip(),
        };
        let Some(cid) = self.registry.command_id(name) else {
            self.unknown_command(written, pos);
            return self.failed();
        };
        let mut decl = self.registry.command(cid).clone();
        let mut type_arg = None;
        if let Some(tp) = &generic {
            let key = crate::compile::decl::generic::fresh_name(&tp.name);
            let Some(t) = decided.get(&key).cloned() else {
                self.error(pos, DiagCode::CannotInferType, vec![]);
                return self.failed();
            };
            if !self.check_bounds(tp, &t, pos, &[(tp.name.to_string(), t.clone())]) {
                return self.failed();
            }
            let inferred = crate::host::package::INFERRED_PARAM;
            let u = decided
                .get(&crate::compile::decl::generic::fresh_name(inferred))
                .cloned();
            if u.is_none() && decl.args.iter().any(|a| a.mentions_param(inferred)) {
                self.error(pos, DiagCode::CannotInferType, vec![]);
                return self.failed();
            }
            let mut map = vec![(tp.name.as_ref(), &t)];
            if let Some(u) = &u {
                map.push((inferred, u));
            }
            decl.args = decl.args.iter().map(|a| a.put_params(&map)).collect();
            decl.ret = decl.ret.put_params(&map);
            let fit = decl.args.iter().all(|a| self.type_args_fit(a, pos));
            if !fit {
                return self.failed();
            }
            type_arg = Some(self.type_arg(t).to_bytes());
        }
        let package = found.as_ref().and_then(|i| i.package.clone());
        self.check_package_imported(&package, pos);
        let unit = bind && decl.ret == Ty::Unit;
        let bind = bind && !unit;
        if !self.check_command_args(written, &decl.args, args, &types, pos) {
            return (bind.then(|| decl.ret.clone()), self.error_node());
        }
        if let Some(info) = &found {
            let args_ty = decl.args.clone();
            self.record_call(
                name,
                (CommandKind::Stop, &info.params, &args_ty),
                &call.args,
                &call.spans,
                pos,
            );
        }
        let written_args = crate::syntax::canon::args(&call.args);
        let hash = fnv1a(&[name.as_bytes(), written_args.as_bytes()]);
        self.note_id_site(StopKind::Command, id, call.spans.end);
        // When a translatable argument (such as an input prompt) is written as a string literal, require an ID on that line
        // (`require_text_ids`) and keep the original text
        let text_arg = decl.text_param.and_then(|i| match args.get(i) {
            Some(Expr::Str(parts, p)) => Some((i, parts, *p)),
            _ => None,
        });
        if text_arg.is_some() {
            self.require_id(id, "command", pos);
        }
        let stop = self.make_stop(name, stop_args, id, hash, pos, bind);
        if type_arg.is_some() {
            self.stop_info_mut(stop).type_arg = type_arg;
        }
        if let Some((i, parts, at)) = text_arg {
            let values = args[..i]
                .iter()
                .filter(|a| matches!(a, Expr::Str(..)))
                .count() as u32;
            let text = text_parts_of(parts);
            let after_quote = Pos {
                line: at.line,
                col: at.col + 1,
            };
            let info = self.stop_info_mut(stop);
            info.map = Some(crate::compile::stmt::text::body_map(
                parts,
                after_quote,
                None,
            ));
            info.text = text;
            info.text_arg = Some(TextArg {
                arg: i as u32,
                values,
            });
        }
        if unit {
            return self.unit_of_call(pos, written, stop);
        }
        (bind.then(|| decl.ret.clone()), stop)
    }

    /// The arguments of a generic stop command, deciding `T` in `decided` (by [`fresh_name`]) from the type expected for
    /// the return value (`let x: list<Hero> = @db::find(…)`) and then from the arguments.
    ///
    /// [`fresh_name`]: crate::compile::decl::generic::fresh_name
    fn generic_stop_args(
        &mut self,
        tp: &crate::value::TypeParam,
        want: &[Ty],
        (args, hint): (&[Expr], Option<&Ty>),
        decided: &mut HashMap<String, Ty>,
        info: Option<&crate::host::registry::CommandInfo>,
    ) -> (Vec<Option<Ty>>, Vec<StopArg>) {
        use crate::compile::decl::generic::{bound, fresh, unify};
        let names = [tp.name.as_ref(), crate::host::package::INFERRED_PARAM];
        if let (Some(info), Some(h)) = (info, hint) {
            let mut tried = decided.clone();
            if unify(&fresh(&info.ret, &names), h, &mut tried) {
                *decided = tried;
            }
        }
        args.iter()
            .enumerate()
            .map(|(i, a)| {
                let Some(p) = want.get(i).map(|p| fresh(p, &names)) else {
                    return self.stop_arg(a, None);
                };
                let (got, arg) = self.stop_arg(a, bound(&p, decided).as_ref());
                if let Some(g) = &got
                    && !unify(&p, g, decided)
                {
                    self.type_mismatch(
                        a.pos(),
                        &crate::compile::decl::generic::shown(&p, decided),
                        &g.name(),
                    );
                    return (None, arg);
                }
                (got.and_then(|_| bound(&p, decided)), arg)
            })
            .unzip()
    }

    /// The sequential number of a command used (added on first use).
    pub(in crate::compile) fn command_index(&mut self, name: &str) -> u32 {
        match self.commands.iter().position(|c| c == name) {
            Some(i) => i as u32,
            None => {
                self.commands.push(name.to_string());
                (self.commands.len() - 1) as u32
            }
        }
    }

    /// Checks that the string literals of `seen` and `visited` point to existing stop points and labels (warnings).
    pub(in crate::compile) fn check_literals(
        &mut self,
        labels: &[Arc<LabelCode>],
        refs: &[LabelRefs],
    ) {
        let literals = core::mem::take(&mut self.literals);
        for lit in literals {
            let (target, id) = match lit.text.split_once('#') {
                Some((t, id)) if lit.seen => (t, Some(id)),
                _ => (lit.text.as_str(), None),
            };
            let (module, label) = match target.rsplit_once("::") {
                Some((m, l)) => (self.module_index.get(m).copied(), l),
                None => (Some(self.repl_name_module(lit.module)), target),
            };
            let found = module.and_then(|m| {
                labels
                    .iter()
                    .position(|l| l.module as usize == m && l.name == label)
            });
            let exists = match (found, id) {
                (Some(i), Some(id)) => refs[i].stop_ids.iter().any(|s| s == id),
                (Some(_), None) => !lit.seen,
                (None, _) => false,
            };
            if !exists {
                self.cur_mod = lit.module;
                if lit.seen {
                    self.warn(
                        lit.pos,
                        DiagCode::UnknownPosition,
                        vec![("position", s(&lit.text))],
                    );
                } else {
                    self.warn(
                        lit.pos,
                        DiagCode::UnknownLabelLiteral,
                        vec![("label", s(&lit.text))],
                    );
                }
            }
        }
    }
}

impl Compiler<'_> {
    /// Records a call of a host command written in a script (`Program::command_calls`). `args` are the arguments as written;
    /// `params` are the command's parameter names. Calls outside label and `fn` bodies (such as in `migrations`) are not
    /// recorded.
    fn record_call(
        &mut self,
        name: &str,
        (kind, params, types): (CommandKind, &[Option<String>], &[Ty]),
        args: &[Expr],
        spans: &CallSpans,
        pos: Pos,
    ) {
        let Some((unit, unit_kind)) = self.recorded_unit() else {
            return;
        };
        let types: Vec<Option<Ty>> = types.iter().cloned().map(Some).collect();
        let out = self.call_args((false, self.calls.len()), params, &types, args, spans);
        let module = self.md().name.clone();
        self.calls.push(crate::tooling::source_map::CommandCall {
            name: name.to_string(),
            kind,
            module,
            unit,
            unit_kind,
            range: crate::compile::stmt::text::src_range(pos, spans.end),
            args: out,
        });
    }

    /// Records a call of a label or `fn` written in a script (`Program::unit_calls`). `callee` is the module index, name
    /// and kind of the callee; `params` and `types` are its parameter names and types.
    pub(in crate::compile) fn record_unit_call(
        &mut self,
        callee: (usize, &str, crate::tooling::source_map::UnitKind),
        (params, types): (&[String], &[Option<Ty>]),
        args: &[Expr],
        spans: &CallSpans,
        pos: Pos,
    ) {
        let Some((unit, unit_kind)) = self.recorded_unit() else {
            return;
        };
        if self.pkg_modules.values().any(|&m| m == self.cur_mod) {
            return;
        }
        let params: Vec<Option<String>> = params.iter().cloned().map(Some).collect();
        let out = self.call_args((true, self.unit_calls.len()), &params, types, args, spans);
        let module = self.md().name.clone();
        // A package's source is named by the package (`tween`), not by the path written in `use` (`std::tween`)
        let callee_module = self
            .pkg_modules
            .iter()
            .find(|(_, m)| **m == callee.0)
            .map_or_else(|| self.modules[callee.0].name.clone(), |(n, _)| n.clone());
        self.unit_calls.push(crate::tooling::source_map::UnitCall {
            callee_module,
            callee: callee.1.to_string(),
            callee_kind: callee.2,
            module,
            unit,
            unit_kind,
            range: crate::compile::stmt::text::src_range(pos, spans.end),
            args: out,
        });
    }

    /// Records a `jump`, `call` or `spawn` targeting a named label (`Program::label_transitions`).
    pub(in crate::compile) fn record_label_transition(
        &mut self,
        callee_mod: usize,
        callee_name: &str,
        kind: crate::tooling::source_map::TransitionKind,
        pos: Pos,
    ) {
        let to_module = self.shown_module(callee_mod);
        if let Some(t) = self.label_transition(to_module, callee_name.to_string(), kind, pos) {
            self.label_transitions.push(t);
        }
    }

    /// Records a call of a label value of the type `ty` (its targets are filled in by
    /// [`Compiler::record_value_calls`]).
    pub(in crate::compile) fn record_value_call(
        &mut self,
        ty: &Ty,
        kind: crate::tooling::source_map::TransitionKind,
        pos: Pos,
    ) {
        if let Some(t) = self.label_transition(String::new(), String::new(), kind, pos) {
            self.value_calls.push((t, ty.clone()));
        }
    }

    /// Records each call of a label value as a transition to every label used as a value of that type.
    pub(in crate::compile) fn record_value_calls(
        &mut self,
        labels: &[alloc::sync::Arc<crate::program::LabelCode>],
    ) {
        let mut targets: Vec<u32> = self.value_labels.iter().copied().collect();
        targets.sort_unstable();
        for (t, ty) in core::mem::take(&mut self.value_calls) {
            for &l in &targets {
                if self.label_type(l).as_ref() != Some(&ty) {
                    continue;
                }
                let code = &labels[l as usize];
                self.label_transitions
                    .push(crate::tooling::source_map::LabelTransition {
                        to_module: self.shown_module(code.module as usize),
                        to_label: code.name.clone(),
                        ..t.clone()
                    });
            }
        }
    }

    /// The name of a module in the records (the package's for a package source).
    fn shown_module(&self, m: usize) -> String {
        self.pkg_modules
            .iter()
            .find(|(_, i)| **i == m)
            .map_or_else(|| self.modules[m].name.clone(), |(n, _)| n.clone())
    }

    /// The transition at `pos` of the label being compiled. `None` where they are not recorded.
    fn label_transition(
        &self,
        to_module: String,
        to_label: String,
        kind: crate::tooling::source_map::TransitionKind,
        pos: Pos,
    ) -> Option<crate::tooling::source_map::LabelTransition> {
        let Some((label, crate::tooling::source_map::UnitKind::Label)) = self.recorded_unit()
        else {
            return None;
        };
        if self.pkg_modules.values().any(|&m| m == self.cur_mod) {
            return None;
        }
        // Inline `spawn { ... }` compiles as a synthetic label `outer$spawnN`; attribute transitions inside it
        // to the enclosing declared label (`outer`).
        let label = label.split('$').next().unwrap_or(&label).to_string();
        Some(crate::tooling::source_map::LabelTransition {
            module: self.md().name.clone(),
            label,
            to_module,
            to_label,
            kind,
            at: crate::tooling::source_map::SourcePos {
                line: pos.line,
                col: pos.col,
            },
        })
    }

    /// The label or `fn` whose calls are recorded now. `None` outside bodies, in `migrations` and in the REPL.
    fn recorded_unit(&self) -> Option<(String, crate::tooling::source_map::UnitKind)> {
        if self.migrate_expr || self.repl.is_some() {
            return None;
        }
        self.unit.clone()
    }

    /// Whether the locals of the body itself are in scope (not inside lambdas and fused chains, which have their own).
    fn in_body_scope(&self) -> bool {
        self.cur
            .as_ref()
            .is_some_and(|c| c.name != crate::compile::expr::lambda::LAMBDA_NAME)
    }

    /// When `e` is a parameter of the body, or a `let` whose initial value is only one: the parameter and the slots that
    /// must not be assigned.
    pub(in crate::compile) fn param_source(&self, e: &Expr) -> Option<(u32, Vec<u32>)> {
        let Expr::Name(name, _) = e else {
            return None;
        };
        if !self.in_body_scope() || self.unit.is_none() {
            return None;
        }
        let (true, slot, _) = self.lookup(name)? else {
            return None;
        };
        let lets = &self.cur.as_ref()?.lets;
        if slot < lets.params {
            return Some((slot, vec![slot]));
        }
        lets.aliases.get(&slot).cloned()
    }

    /// The arguments of a recorded call (`call` is which list and the index the call will have).
    fn call_args(
        &mut self,
        (unit_call, call): (bool, usize),
        params: &[Option<String>],
        types: &[Option<Ty>],
        args: &[Expr],
        spans: &CallSpans,
    ) -> Vec<crate::tooling::source_map::CallArg> {
        let follow_lets = self.in_body_scope();
        let mut positional = 0u32;
        let mut out = Vec::with_capacity(args.len());
        for (a, &span) in args.iter().zip(&spans.args) {
            let (arg_name, value, param) = match a {
                Expr::Named(n, v, _) => {
                    let Some(i) = params.iter().position(|q| q.as_deref() == Some(n.as_str()))
                    else {
                        continue;
                    };
                    (Some(n.clone()), v.as_ref(), i as u32)
                }
                v => {
                    positional += 1;
                    (None, v, positional - 1)
                }
            };
            let hint = types.get(param as usize).and_then(Option::as_ref);
            let (v, trace) = self.traced_const(value, hint, follow_lets);
            if v.is_some() && !trace.slots.is_empty() {
                self.ctx().lets.pending.push(PendingArg {
                    unit_call,
                    call,
                    arg: out.len(),
                    slots: trace.slots,
                    unit_param: false,
                });
            }
            let origins = if v.is_some() {
                trace.origins
            } else {
                Vec::new()
            };
            let unit_param = match self.param_source(value) {
                Some((p, slots)) if v.is_none() => {
                    self.ctx().lets.pending.push(PendingArg {
                        unit_call,
                        call,
                        arg: out.len(),
                        slots,
                        unit_param: true,
                    });
                    Some(p)
                }
                _ => None,
            };
            out.push(crate::tooling::source_map::CallArg {
                name: arg_name,
                param,
                range: crate::compile::stmt::text::src_range(span.0, span.1),
                value: v,
                origins,
                unit_param,
            });
        }
        out
    }

    /// [`Self::quiet_const`], also returning the `let`s and `const`s it used. With `follow_lets`, the body's `let`s with
    /// constant values count as constants.
    pub(in crate::compile) fn traced_const(
        &mut self,
        e: &Expr,
        hint: Option<&Ty>,
        follow_lets: bool,
    ) -> (Option<Value>, ConstTrace) {
        let saved = self.const_trace.replace(ConstTrace {
            follow_lets,
            ..ConstTrace::default()
        });
        let v = self.quiet_const(e, hint);
        let trace = core::mem::replace(&mut self.const_trace, saved).unwrap_or_default();
        (v, trace)
    }

    /// The value of `e` if it is a constant expression, without leaving diagnostics (`Program::command_calls`).
    pub(in crate::compile) fn quiet_const(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let before = self.diags.len();
        let quiet = core::mem::replace(&mut self.const_quiet, true);
        let v = self.const_rec(e, hint);
        self.const_quiet = quiet;
        self.diags.truncate(before);
        v
    }
}

/// The value of a string literal without interpolation.
/// The value of an integer literal (`5`, `-5`).
fn int_literal(e: &Expr) -> Option<i64> {
    match e {
        Expr::Int(v, _, _) => Some(*v),
        Expr::Unary(UnOp::Neg, inner, _) => match &**inner {
            Expr::Int(v, _, _) => v.checked_neg(),
            _ => None,
        },
        _ => None,
    }
}

fn str_literal(e: &Expr) -> Option<String> {
    match e {
        Expr::Str(parts, _) => parts
            .iter()
            .map(|p| match p {
                StrPart::Text(v, _, _) => Some(v.as_str()),
                StrPart::Interp(..) => None,
            })
            .collect(),
        _ => None,
    }
}
