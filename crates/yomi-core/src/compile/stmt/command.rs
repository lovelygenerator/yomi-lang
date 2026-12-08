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
        for ((want, got), a) in want.iter().zip(types).zip(args) {
            self.check_arg_type(a, Some(want), got.as_ref());
        }
        self.check_allowed_values(name, args);
        true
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

    /// Reports `internal_command` when a command that only its package's source can call is called from elsewhere.
    pub(super) fn check_internal(&mut self, name: &str, pos: Pos) {
        if let Some(p) = self.registry.internal_package(name)
            && self.pkg_modules.get(p) != Some(&self.cur_mod)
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
            if self.md().pkg_imports.contains(p) {
                self.mark_import(p);
            } else {
                self.name_error(pos, DiagCode::ModuleNotImported, p);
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
            self.error(sid.pos, DiagCode::InvalidStableId, vec![("id", s(&sid.id))]);
        }
        let (types, ids) =
            self.command_args(written, args, (&info.args, &info.params, &info.muts), pos);
        self.check_package_imported(&info.package, pos);
        self.check_internal(name, pos);
        if bind && info.ret == Ty::Unit {
            self.error(
                pos,
                DiagCode::InvalidCommandUse,
                vec![("name", s(written)), ("kind", s(info.kind.name()))],
            );
            return self.failed();
        }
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
        if let Some(r) = self.qualified_trait_call((None, package), member, args, p) {
            return r;
        }
        let name = format!("{package}::{member}");
        // A `fn` of this module or an `use`d module (`module.name(...)`)
        if let Some(midx) = self.peek_module(package) {
            if let Some(&flat) = self.modules[midx].fn_map.get(member) {
                let (t, id) = self.fn_call(flat, &name, args, p, true);
                return (t, id);
            }
            self.discard_exprs(args);
            self.unknown_function(midx, package, member, p);
            return self.failed();
        }
        if self.module_last.contains_key(package) && !self.registry.has_namespace(package) {
            self.discard_exprs(args);
            self.name_error(p, DiagCode::ModuleNotImported, package);
            return self.failed();
        }
        let found_info = self.registry.find_command(&name);
        if found_info.is_some() && self.impure_use(p, "command") {
            self.discard_exprs(args);
            return self.failed();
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
                if self.md().pkg_imports.contains(package) {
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
                    let found = suggest(&name, self.registry.command_names());
                    self.error(p, DiagCode::UnknownCommand, name_args(&name, found));
                } else {
                    self.name_error(p, DiagCode::ModuleNotImported, package);
                }
            } else if self.module_last.contains_key(package) || self.is_import(package) {
                let found = suggest(&name, self.registry.command_names());
                self.error(p, DiagCode::UnknownCommand, name_args(&name, found));
            } else {
                self.unknown_module(package, p, false);
            }
            return self.failed();
        };
        if info.kind != CommandKind::Query {
            self.error(
                p,
                DiagCode::InvalidCommandUse,
                vec![("name", s(&name)), ("kind", s(info.kind.name()))],
            );
            return self.failed();
        }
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
                self.name_error(p, DiagCode::CallWithoutValue, &name);
            }
            return (None, id);
        }
        (Some(info.ret), id)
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

    /// An `@` statement.
    pub(in crate::compile) fn command(&mut self, call: &CommandCall, out: &mut Vec<StmtId>) {
        let found = if self.registry.find_command(&call.name).is_none() {
            self.fn_statement(call, false)
        } else {
            None
        };
        let (_, expr) = match found {
            Some(r) => r,
            None => self.command_call(call, false),
        };
        self.push_stmt(out, StmtKind::Eval(expr), call.pos.line);
    }

    /// `@command(args)` on the right-hand side of `let` or `=`. Returns the return type (the type of the `let` variable). Only
    /// effect and stop commands whose return value is not `()` and whose type can be stored in script variables (`int`,
    /// `float`, `bool`, `str`, `Identity`, and `list`, `map` and `Option` of them) can be received.
    pub(in crate::compile) fn bound_command(&mut self, call: &CommandCall) -> Typed {
        let (t, id) = self.command_call(call, true);
        let Some(t) = t else {
            return (None, id);
        };
        if bindable(&t) {
            (Some(t), id)
        } else {
            self.error(
                call.pos,
                DiagCode::NotYetSupported,
                vec![("what", s(&t.name()))],
            );
            (None, id)
        }
    }

    /// `@command(args)` written in the middle of an expression (`invalid_command_use`; `unknown_command` if the command does
    /// not exist).
    pub(in crate::compile) fn misplaced_command(&mut self, call: &CommandCall) {
        self.discard_exprs(&call.args);
        match self.registry.find_command(&call.name) {
            Some(info) => self.error(
                call.pos,
                DiagCode::InvalidCommandUse,
                vec![("name", s(&call.name)), ("kind", s(info.kind.name()))],
            ),
            None => {
                let found = suggest(&call.name, self.registry.command_names());
                self.error(
                    call.pos,
                    DiagCode::UnknownCommand,
                    name_args(&call.name, found),
                );
            }
        }
    }

    /// The warning for calling by an old name (alias) (`deprecated_command_name`).
    pub(in crate::compile) fn warn_alias(
        &mut self,
        written: &str,
        info: &crate::host::registry::CommandInfo,
        pos: Pos,
    ) {
        if info.via_alias {
            self.warn(
                pos,
                DiagCode::DeprecatedCommandName,
                vec![("name", s(written)), ("new", s(&info.name))],
            );
        }
    }

    /// A command call. If `bind` is true, the return value is received (the return type is returned).
    pub(in crate::compile) fn command_call(&mut self, call: &CommandCall, bind: bool) -> Typed {
        let (written, args, id, pos) = (call.name.as_str(), &call.args, call.id.as_ref(), call.pos);
        if let Some(sid) = id {
            self.reject_script_syntax("id", sid.pos);
        }
        let found = self.registry.find_command(written);
        if let Some(info) = &found
            && ((self.in_fn() && info.kind != CommandKind::Query)
                || (self.value_depth > 0 && info.kind == CommandKind::Stop))
        {
            // Effect and stop commands cannot be called inside a `fn` (errors in arguments are still found)
            self.discard_exprs(args);
            self.not_allowed_in_fn(&format!("@{written}"), pos);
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
                    self.error(
                        pos,
                        DiagCode::InvalidCommandUse,
                        vec![("name", s(written)), ("kind", s(info.kind.name()))],
                    );
                    return self.failed();
                }
                CommandKind::Stop => {}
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
        let want = self
            .registry
            .command_id(name)
            .map(|id| self.registry.command(id).args.clone());
        let (types, stop_args): (Vec<Option<Ty>>, Vec<StopArg>) = args
            .iter()
            .enumerate()
            .map(|(i, a)| self.stop_arg(a, want.as_ref().and_then(|w| w.get(i))))
            .unzip();
        let Some(cid) = self.registry.command_id(name) else {
            let found = suggest(written, self.registry.command_names());
            self.error(pos, DiagCode::UnknownCommand, name_args(written, found));
            return self.failed();
        };
        let decl = self.registry.command(cid).clone();
        let package = found.as_ref().and_then(|i| i.package.clone());
        self.check_package_imported(&package, pos);
        if bind && decl.ret == Ty::Unit {
            self.error(
                pos,
                DiagCode::InvalidCommandUse,
                vec![("name", s(written)), ("kind", s(CommandKind::Stop.name()))],
            );
            return self.failed();
        }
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
        (bind.then(|| decl.ret.clone()), stop)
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
        let literals = std::mem::take(&mut self.literals);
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
        if self.migrate_expr || self.repl.is_some() {
            return;
        }
        let Some((unit, unit_kind)) = self.unit.clone() else {
            return;
        };
        // `let`s are followed only in the body itself: lambdas and fused chains have their own locals
        let follow_lets = self
            .cur
            .as_ref()
            .is_some_and(|c| c.name != crate::compile::expr::lambda::LAMBDA_NAME);
        let call = self.calls.len();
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
            let hint = types.get(param as usize);
            let (v, trace) = self.traced_const(value, hint, follow_lets);
            if v.is_some() && !trace.slots.is_empty() {
                self.ctx().lets.pending.push((call, out.len(), trace.slots));
            }
            let origins = if v.is_some() {
                trace.origins
            } else {
                Vec::new()
            };
            out.push(crate::tools::source_map::CallArg {
                name: arg_name,
                param,
                range: crate::compile::stmt::text::src_range(span.0, span.1),
                value: v,
                origins,
            });
        }
        let module = self.md().name.clone();
        self.calls.push(crate::tools::source_map::CommandCall {
            name: name.to_string(),
            kind,
            module,
            unit,
            unit_kind,
            range: crate::compile::stmt::text::src_range(pos, spans.end),
            args: out,
        });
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
        let trace = std::mem::replace(&mut self.const_trace, saved).unwrap_or_default();
        (v, trace)
    }

    /// The value of `e` if it is a constant expression, without leaving diagnostics (`Program::command_calls`).
    pub(in crate::compile) fn quiet_const(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let before = self.diags.len();
        let quiet = std::mem::replace(&mut self.const_quiet, true);
        let v = self.const_rec(e, hint);
        self.const_quiet = quiet;
        self.diags.truncate(before);
        v
    }
}

/// The value of a string literal without interpolation.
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
