//! Compilation: bodies (plain lines, quote lines), identities, options, stop points.

use crate::value::OptionValue;

use crate::compile::*;

impl Compiler<'_> {
    /// Compiles a line read by a DSL: resolves the sugar it calls through the registry's binding.
    pub(in crate::compile) fn sugar_line(&mut self, line: &SugarLine, out: &mut Vec<StmtId>) {
        let what = match line.kind {
            SugarLineKind::Plain { .. } => "plain",
            SugarLineKind::Quote { .. } => "quote",
        };
        if self.restricted() {
            self.not_allowed_in_fn(what, line.pos);
            if let SugarLineKind::Plain { raw, .. } = &line.kind {
                self.warn_missing_at(raw, line.pos);
            }
            return;
        }
        if line.dsl == "script" {
            self.reject_script_syntax(what, line.pos);
        }
        let id_site = (line.id.as_ref(), line.id_at);
        match &line.kind {
            SugarLineKind::Plain { raw, typo } => {
                if let Some((name, tpos)) = typo {
                    self.warn_identity_typo(name, *tpos);
                }
                self.warn_missing_at(raw, line.pos);
                self.warn_mistyped_statement(raw, line.pos);
                self.plain(&line.parts, raw, id_site, line.pos, out)
            }
            SugarLineKind::Quote { identity } => {
                self.quote(identity.as_ref(), &line.parts, id_site, line.pos, out)
            }
        }
    }

    /// Compiles a plain line. It becomes an instruction that calls the stop command bound to plain lines with the body as the
    /// argument (an error if not bound).
    pub(in crate::compile) fn plain(
        &mut self,
        parts: &[StrPart],
        raw: &str,
        id_site: (Option<&StableId>, Pos),
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let (id, id_at) = id_site;
        let Some(binding) = self.registry.plain_binding() else {
            self.error(pos, DiagCode::UnboundSugar, vec![("kind", s("plain"))]);
            return;
        };
        self.note_id_site(StopKind::Plain, id, id_at);
        self.require_id(id, "plain", pos);
        let text = self.text_parts(parts, pos.line, true);
        // For an ignored sugar, only syntax and types are checked; no code is made
        let Binding::Command(cid) = binding else {
            return;
        };
        let name = self.registry.command(cid).name.clone();
        let body = plain_body(parts, raw);
        let hash = fnv1a(&[name.as_bytes(), body.as_bytes()]);
        let args = vec![StopArg {
            expr: text,
            text: true,
        }];
        let stop = self.make_stop(&name, args, id, hash, pos, false);
        self.mark_text_stop(stop, StopKind::Plain, parts);
        self.stop_info_mut(stop).map = Some(body_map(parts, pos, None));
        self.push_stmt(out, StmtKind::Eval(stop), pos.line);
    }

    /// `possible_missing_at`: the whole plain line is `name(…)` or `path::name(…)`, and the name is a callable `fn`, an
    /// effect or stop command, or a built-in function called as a statement.
    fn warn_missing_at(&mut self, raw: &str, pos: Pos) {
        let Some(name) = call_shaped(raw.trim_end()) else {
            return;
        };
        // A command written through modules that pass its package on (`facade::probe::run(…)`) counts too
        let command = self
            .passed_command(name)
            .map_or_else(|| name.to_string(), |(full, _)| full);
        let callable = self.lookup_fn(name).is_some()
            || self.is_statement_builtin(name)
            || self
                .registry
                .find_command(&command)
                .is_some_and(|i| i.kind != CommandKind::Query);
        if callable {
            self.warn(pos, DiagCode::PossibleMissingAt, vec![("name", s(name))]);
        }
    }

    /// `possible_mistyped_statement`: the plain line starts with a variable followed by an operator (`gold + = 1`), or
    /// with a word close to a reserved word of a statement that stands alone or before a variable, a label or a `fn`
    /// (`retrun`, `jmup shop`).
    fn warn_mistyped_statement(&mut self, raw: &str, pos: Pos) {
        const OPERATORS: &str = "+-*/%=<>!&|^";
        let text = raw.trim_end();
        let (word, rest) = leading_word(text);
        if word.is_empty() {
            return;
        }
        let rest = rest.trim_start();
        if self.names_value(word) {
            if rest.starts_with(|c| OPERATORS.contains(c)) {
                // Meant to be used: `unused_variable` would point away from the mistake
                if let Some((true, slot, _)) =
                    self.cur.is_some().then(|| self.lookup(word)).flatten()
                {
                    self.mark_read(slot);
                }
                self.warn(
                    pos,
                    DiagCode::PossibleMistypedStatement,
                    name_args(word, Vec::new()),
                );
            }
            return;
        }
        let next = leading_word(rest).0;
        let follows =
            rest.is_empty() || self.names_value(next) || self.md().early_code(next).is_some();
        if !follows || !word.is_ascii() || crate::syntax::keywords::is_reserved(word) {
            return;
        }
        let statements = crate::syntax::keywords::KEYWORDS
            .iter()
            .filter(|k| k.kind == crate::syntax::keywords::KeywordKind::Statement)
            .map(|k| k.word);
        let mut found = suggest(word, statements.clone());
        // Two neighbouring letters in the wrong order (`edn`, `jmup`) are too far for short words
        if found.is_empty() {
            found.extend(statements.filter(|k| swapped(word, k)).map(String::from));
        }
        if !found.is_empty() {
            self.warn(
                pos,
                DiagCode::PossibleMistypedStatement,
                name_args(word, found),
            );
        }
    }

    /// Whether `name` is a variable or a constant that can be read here.
    fn names_value(&self, name: &str) -> bool {
        !name.is_empty()
            && (self.cur.is_some() && self.lookup(name).is_some()
                || self.md().consts.contains_key(name))
    }

    /// The names of usable identities (this module's and those of `use`d modules).
    pub(in crate::compile) fn usable_identities(&self) -> Vec<String> {
        let mut names: Vec<String> = self.md().identities.keys().cloned().collect();
        for &i in self.md().imports.values() {
            let m = &self.modules[i];
            names.extend(
                m.identities
                    .keys()
                    .filter(|n| !self.item_hidden(i, n))
                    .cloned(),
            );
        }
        names.sort();
        names.dedup();
        names
    }

    /// Reports script syntax written in a core language file (`script_syntax_in_core`; `what` is `plain`, `quote`, `id`,
    /// `choice_text` or `jump`).
    pub(in crate::compile) fn reject_script_syntax(&mut self, what: &str, pos: Pos) {
        if !self.script_allowed(pos) {
            self.error(pos, DiagCode::ScriptSyntaxInCore, vec![("what", s(what))]);
        }
    }

    /// Whether script syntax can be written at `pos` of the current module: in a script DSL file, and in the `script { }`
    /// embeddings of a core language file.
    pub(in crate::compile) fn script_allowed(&self, pos: Pos) -> bool {
        self.script_modules
            .contains(&self.modules[self.cur_mod].name)
            || self
                .script_lines
                .get(&self.cur_mod)
                .is_some_and(|l| l.iter().any(|&(a, b)| (a..b).contains(&pos.line)))
    }

    /// If the name in `name「` at the start of a plain line has a spelling close to an identity, warns
    /// (section 13.4 of `spec/language/13-diagnostics/`).
    pub(in crate::compile) fn warn_identity_typo(&mut self, name: &str, pos: Pos) {
        let names = self.usable_identities();
        let found = suggest(name, names.iter().map(String::as_str));
        if !found.is_empty() {
            self.warn(pos, DiagCode::IdentityTypo, name_args(name, found));
        }
    }

    /// Resolves the identity of a quote line. If it cannot be resolved, emits a diagnostic and returns `None`.
    pub(in crate::compile) fn resolve_identity(&mut self, r: &IdentRef) -> Option<Identity> {
        self.resolve_identity_with(r, false)
    }

    /// Resolves the name of an identity in an expression (an `Identity` constant). Searches all declarations regardless of
    /// declaration order.
    pub(in crate::compile) fn resolve_identity_const(&mut self, r: &IdentRef) -> Option<Identity> {
        self.resolve_identity_with(r, true)
    }

    /// Resolves an identity. If `early`, searches the table of declarations picked up first.
    pub(in crate::compile) fn resolve_identity_with(
        &mut self,
        r: &IdentRef,
        early: bool,
    ) -> Option<Identity> {
        let make = |display: &String| Identity {
            id: r.name.clone(),
            name: display.clone(),
        };
        let lookup = |this: &Self, midx: usize, name: &str| -> Option<String> {
            let m = &this.modules[midx];
            if early {
                m.early_identities.get(name).cloned()
            } else {
                m.identities.get(name).cloned()
            }
        };
        if let Some((m, mpos)) = &r.module {
            let midx = self.resolve_module(m, *mpos)?;
            let found = lookup(self, midx, &r.name)?;
            if self.private_use(midx, &r.name, r.pos) {
                return None;
            }
            return Some(make(&found));
        }
        // Identities declared in the same module come before those of `use`d modules
        if let Some(display) = lookup(self, self.cur_mod, &r.name) {
            return Some(make(&display));
        }
        let mut found: Vec<(String, String)> = self
            .md()
            .imports
            .iter()
            .filter(|(_, i)| !self.item_hidden(**i, &r.name))
            .filter_map(|(m, &i)| lookup(self, i, &r.name).map(|d| (m.clone(), d)))
            .collect();
        found.sort();
        for (m, _) in &found {
            self.mark_import(m);
        }
        match found.len() {
            0 => {
                // A private identity of a `use`d module: says so (instead of reading the line as a plain line)
                let hidden = self
                    .md()
                    .imports
                    .iter()
                    .filter(|(_, i)| lookup(self, **i, &r.name).is_some())
                    .min_by(|a, b| a.0.cmp(b.0))
                    .map(|(m, &i)| (m.clone(), i));
                if let Some((m, i)) = hidden {
                    self.mark_import(&m);
                    self.private_use(i, &r.name, r.pos);
                }
                None
            }
            1 => Some(make(&found[0].1)),
            _ => {
                let candidates = found
                    .iter()
                    .map(|(m, _)| format!("{m}::{}", r.name))
                    .collect();
                self.error(
                    r.pos,
                    DiagCode::AmbiguousIdentity,
                    vec![
                        ("name", s(&r.name)),
                        ("candidates", DiagArg::List(candidates)),
                    ],
                );
                None
            }
        }
    }

    /// Compiles a quote line (`speaker「line」`). Calls what quote lines are bound to, with the speaker (identity) and the body
    /// as arguments.
    pub(in crate::compile) fn quote(
        &mut self,
        identity: Option<&IdentRef>,
        parts: &[StrPart],
        id_site: (Option<&StableId>, Pos),
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let (id, id_at) = id_site;
        let resolved = identity.and_then(|r| self.resolve_identity(r));
        let Some(binding) = self.registry.quote_binding() else {
            self.error(pos, DiagCode::UnboundSugar, vec![("kind", s("quote"))]);
            return;
        };
        self.note_id_site(StopKind::Quote, id, id_at);
        self.require_id(id, "quote", pos);
        let ident_value = Value::Option(OptionValue(
            resolved
                .clone()
                .map(|i| Shared::new(Value::Identity(i.into()))),
        ));
        let who_arg = self.node(ExprKind::Const(ident_value), pos.line);
        let text = self.text_parts(parts, pos.line, true);
        // For an ignored sugar, only syntax and types are checked; no code is made
        let Binding::Command(cid) = binding else {
            return;
        };
        let name = self.registry.command(cid).name.clone();
        let who = resolved.as_ref().map_or("", |i| i.id.as_str());
        let body = quoted_body(parts);
        let hash = fnv1a(&[name.as_bytes(), who.as_bytes(), body.as_bytes()]);
        let args = vec![
            StopArg {
                expr: who_arg,
                text: false,
            },
            StopArg {
                expr: text,
                text: true,
            },
        ];
        let stop = self.make_stop(&name, args, id, hash, pos, false);
        self.mark_text_stop(stop, StopKind::Quote, parts);
        let identity = resolved.as_ref().map(|i| i.id.clone());
        self.stop_info_mut(stop).map = Some(body_map(parts, pos, identity));
        self.push_stmt(out, StmtKind::Eval(stop), pos.line);
    }

    /// `choice { ... }`. Builds the list of options, stops, and moves to the body of the chosen option.
    ///
    /// Only the part that reads the bodies (which may nest) is here. The rest is separated from the recursive path because
    /// its frame is large ([`Compiler::choice_prepare`], [`Compiler::choice_finish`]).
    pub(in crate::compile) fn choice(
        &mut self,
        options: &[ChoiceOpt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let Some(mut st) = self.choice_prepare(options, pos) else {
            return;
        };
        for (o, ir) in options.iter().zip(&mut st.options) {
            ir.body = self.block(&o.body);
        }
        self.choice_finish(st, pos, out);
    }

    /// The part of `choice` before the bodies (the list of options, the stop, the branch table). `None` if there is no sugar.
    #[inline(never)]
    pub(in crate::compile) fn choice_prepare(
        &mut self,
        options: &[ChoiceOpt],
        pos: Pos,
    ) -> Option<ChoiceState> {
        let Some(binding) = self.registry.choice_binding() else {
            self.error(pos, DiagCode::UnboundSugar, vec![("kind", s("choice"))]);
            return None;
        };
        let refs_before = {
            let r = &self.ctx().refs;
            (r.stop_ids.len(), r.targets.len())
        };
        let mut infos = Vec::new();
        let mut opts = Vec::new();
        for o in options {
            let line = o.pos.line;
            if let Some(op) = o.once {
                if !self.script_allowed(op) {
                    self.reject_script_syntax("once", op);
                } else if o.id.is_none() {
                    self.error(op, DiagCode::OnceWithoutId, vec![]);
                }
            }
            // Stable IDs of an ignored sugar are not checked for duplicates (same as plain lines and quote lines)
            if !matches!(binding, Binding::Ignored)
                && let Some(sid) = &o.id
                && !self.ctx().ids.insert(sid.id.clone())
            {
                self.error(
                    sid.pos,
                    DiagCode::DuplicateStableId,
                    vec![("id", s(&sid.id))],
                );
            }
            if o.expr_text {
                if let Some(sid) = &o.id {
                    self.reject_script_syntax("id", sid.pos);
                }
            } else {
                self.reject_script_syntax("choice_text", o.pos);
                self.require_id(o.id.as_ref(), "choice", o.pos);
                self.note_id_site(StopKind::Choice, o.id.as_ref(), o.id_at);
            }
            // The condition to include in the list: `once` not already chosen, and `if` is true
            let once = o.once.and(o.id.as_ref()).map(|i| i.id.clone());
            let cond = o.cond.as_ref().map(|c| self.condition(c));
            let text = match (o.expr_text, o.parts.as_slice()) {
                (true, [StrPart::Interp(e, _)]) => {
                    let (t, ir) = self.expr_ir(e, Some(&Ty::Str));
                    if let Some(t) = t
                        && t != Ty::Str
                    {
                        self.type_mismatch(e.pos(), "str", &t.name());
                    }
                    ir
                }
                _ => self.text_parts(&o.parts, line, true),
            };
            let id = Value::Option(OptionValue(
                o.id.as_ref()
                    .map(|i| Shared::new(Value::Str(i.id.clone().into()))),
            ));
            opts.push(IrChoiceOpt {
                once,
                cond,
                text,
                id,
                body: Vec::new(),
                line,
            });
            infos.push(ChoiceOptInfo {
                id: o.id.as_ref().map(|i| i.id.clone()),
                text: text_parts_of(&o.parts),
                line,
                map: Some(body_map(&o.parts, o.pos, None)),
                translatable: !o.expr_text,
            });
        }
        // Stop
        let name = match binding {
            Binding::Command(cid) => self.registry.command(cid).name.clone(),
            Binding::Ignored => String::new(),
        };
        let cmd = if name.is_empty() {
            0
        } else {
            self.command_index(&name)
        };
        let raws: Vec<String> = options.iter().map(|o| quoted_body(&o.parts)).collect();
        let mut parts: Vec<&[u8]> = vec![name.as_bytes()];
        parts.extend(raws.iter().map(|r| r.as_bytes()));
        let hash = fnv1a(&parts);
        let ids = infos.iter().filter_map(|o: &ChoiceOptInfo| o.id.clone());
        self.ctx().refs.stop_ids.extend(ids);
        let (fn_args, fn_seq) = self.fn_stop(pos);
        let info = StopInfo {
            kind: StopKind::Choice,
            text: Vec::new(),
            text_arg: None,
            args_pc: 0,
            pc: 0,
            id: None,
            hash,
            nth: 0,
            line: pos.line,
            col: pos.col,
            choice: Some(ChoiceInfo { options: infos }),
            binds: false,
            type_arg: None,
            map: None,
            fn_args: fn_args || self.stmt_rewrites(),
            fn_live: fn_args,
            fn_seq,
            locals: Default::default(),
        };
        Some(ChoiceState {
            ignored: matches!(binding, Binding::Ignored),
            cmd,
            options: opts,
            info,
            refs_before,
        })
    }

    /// The part of `choice` after the bodies (makes it an IR statement).
    #[inline(never)]
    pub(in crate::compile) fn choice_finish(
        &mut self,
        st: ChoiceState,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        // For an ignored sugar, only syntax and types were checked. No code is made, and it is not a stop point.
        if st.ignored {
            let (ids, targets) = st.refs_before;
            let r = &mut self.ctx().refs;
            r.stop_ids.truncate(ids);
            r.targets.truncate(targets);
            return;
        }
        let choice = Choice {
            cmd: st.cmd,
            options: st.options,
            info: st.info,
        };
        let checks = self.invariant_checks(pos);
        out.extend(checks);
        self.push_stmt(out, StmtKind::Choice(Box::new(choice)), pos.line);
    }

    /// The expression of an argument of a stop command. A string literal is treated as a body, and the values of `${expr}` are
    /// recorded for the history.
    pub(in crate::compile) fn stop_arg(
        &mut self,
        e: &Expr,
        hint: Option<&Ty>,
    ) -> (Option<Ty>, StopArg) {
        if let Expr::Str(parts, p) = e {
            self.note_string(parts, *p);
            let expr = self.text_parts(parts, p.line, true);
            return (Some(Ty::Str), StopArg { expr, text: true });
        }
        let (t, expr) = self.expr_ir(e, hint);
        (t, StopArg { expr, text: false })
    }

    /// Turns string parts into one string expression. If `record` is true, the values of `${expr}` are added to the current
    /// record of the body (the body of a stop point; nested string literals are not recorded).
    pub(in crate::compile) fn text_parts(
        &mut self,
        parts: &[StrPart],
        line: u32,
        record: bool,
    ) -> ExprId {
        let mut pieces = Vec::new();
        for p in parts {
            match p {
                StrPart::Text(t, ..) => pieces.push(TextPiece::Lit(t.clone())),
                StrPart::Interp(e, ..) => {
                    let (t, expr) = self.expr_ir(e, None);
                    if let Some(it) = t.as_ref().filter(|t| {
                        crate::compile::expr::iter::iter_elem(t).is_some()
                            || matches!(t, Ty::Struct(n, _) if crate::value::is_handle_type(n))
                    }) {
                        self.error(
                            e.pos(),
                            DiagCode::InvalidOperation,
                            vec![("op", s("${}")), ("type", s(&it.name()))],
                        );
                    }
                    pieces.push(TextPiece::Interp {
                        expr,
                        to_str: t != Some(Ty::Str),
                    });
                }
            }
        }
        self.node(
            ExprKind::Text {
                parts: pieces,
                record,
            },
            line,
        )
    }

    /// Records a line that can have a stable ID (plain line, quote line, option text, stop command line, `call`) (for
    /// `assign-ids`). `id_at` is where `#id` is appended when there is no ID.
    pub(in crate::compile) fn note_id_site(
        &mut self,
        kind: impl Into<crate::program::IdLine>,
        id: Option<&StableId>,
        id_at: Pos,
    ) {
        let module = self.cur_mod as u32;
        let label = crate::program::written_label(&self.ctx().name).to_string();
        self.id_sites.push(IdSite {
            module,
            label,
            kind: kind.into(),
            id: id.map(|i| i.id.clone()),
            line: id_at.line,
            col: id_at.col,
        });
    }

    /// When `require_text_ids` is enabled, makes text lines without a stable ID errors. `kind` is `plain`, `quote` or
    /// `choice`.
    pub(in crate::compile) fn require_id(&mut self, id: Option<&StableId>, kind: &str, pos: Pos) {
        if self.require_text_ids && id.is_none() {
            self.error(pos, DiagCode::MissingTextId, vec![("kind", s(kind))]);
        }
    }

    /// Makes the stop point a sugar (plain line or quote line) stop point, holding the original text of the body.
    pub(in crate::compile) fn mark_text_stop(
        &mut self,
        stop: ExprId,
        kind: StopKind,
        parts: &[StrPart],
    ) {
        let text = text_parts_of(parts);
        let info = self.stop_info_mut(stop);
        info.kind = kind;
        info.text = text;
    }

    /// Makes the expression of the stop point of a stop command (with a stable ID and position hash). A line with a stable ID
    /// is marked passed when entered (before computing the arguments; `seen` within the line also sees the state after
    /// entering). `bind` tells whether the return value is received.
    pub(in crate::compile) fn make_stop(
        &mut self,
        name: &str,
        args: Vec<StopArg>,
        id: Option<&StableId>,
        hash: u64,
        pos: Pos,
        bind: bool,
    ) -> ExprId {
        let (fn_args, fn_seq) = self.fn_stop(pos);
        let cmd = self.command_index(name);
        if let Some(sid) = id {
            self.ctx().refs.stop_ids.push(sid.id.clone());
        }
        if let Some(sid) = id
            && !self.ctx().ids.insert(sid.id.clone())
        {
            self.error(
                sid.pos,
                DiagCode::DuplicateStableId,
                vec![("id", s(&sid.id))],
            );
        }
        let info = StopInfo {
            kind: StopKind::Command,
            text: Vec::new(),
            text_arg: None,
            args_pc: 0,
            pc: 0,
            id: id.map(|i| i.id.clone()),
            hash,
            nth: 0,
            line: pos.line,
            col: pos.col,
            choice: None,
            binds: bind,
            type_arg: None,
            map: None,
            fn_args: fn_args || self.stmt_rewrites(),
            fn_live: fn_args,
            fn_seq,
            locals: Default::default(),
        };
        let stop = Stop {
            cmd,
            mark_seen: id.map(|i| i.id.clone()),
            args,
            info,
            pre: self.invariant_checks(pos),
        };
        self.node(ExprKind::Stop(Box::new(stop)), pos.line)
    }

    /// Whether the first half of `name.` is the name of an identity declaration (a usable identity, not a module, package or
    /// type name).
    pub(in crate::compile) fn is_identity_name(&self, name: &str) -> bool {
        !self.is_import(name)
            && !self.is_self_head(name)
            && !self.registry.has_namespace(name)
            && (self.md().early_identities.contains_key(name)
                || self
                    .md()
                    .imports
                    .values()
                    .any(|&i| self.modules[i].early_identities.contains_key(name)))
    }
}

/// The text that goes into the position hash for a plain line: the body as written, with the leading `\` that forces a
/// plain line kept.
fn plain_body(parts: &[StrPart], raw: &str) -> String {
    let body = crate::syntax::canon::body(parts);
    if raw.starts_with('\\') && !body.starts_with('\\') {
        format!("\\{body}")
    } else {
        body
    }
}

/// The text that goes into the position hash for a quote line or an option: what is between `「` and `」`.
fn quoted_body(parts: &[StrPart]) -> String {
    let body = crate::syntax::canon::body(parts);
    body.strip_prefix('「')
        .and_then(|b| b.strip_suffix('」'))
        .map_or(body.clone(), str::to_string)
}

impl Compiler<'_> {
    /// Records the string literals among `args`, which are given to a call that fills their `{name}`
    /// ([`Compiler::templates`]).
    #[inline(never)]
    pub(in crate::compile) fn note_templates<'e>(&mut self, args: impl Iterator<Item = &'e Expr>) {
        for a in args {
            if let Expr::Str(_, p) = a {
                self.templates.insert((self.cur_mod, p.line, p.col));
            }
        }
    }

    /// Warns of `{name}` and `{name.field}` in a string literal where `name` is a variable (`possible_missing_dollar`).
    #[inline(never)]
    fn warn_missing_dollar(&mut self, parts: &[StrPart]) {
        if self.migrate_expr || self.pkg_modules.values().any(|&m| m == self.cur_mod) {
            return;
        }
        for part in parts {
            let StrPart::Text(value, written, loc) = part else {
                continue;
            };
            if !value.contains('{') || crate::syntax::canon::is_raw_written(written) {
                continue;
            }
            for (offset, name) in braced_names(value) {
                let head = name.split('.').next().unwrap_or(&name);
                let local = self.cur.is_some().then(|| self.lookup(head)).flatten();
                if local.is_none() && !self.md().consts.contains_key(head) {
                    continue;
                }
                let Some(span) = loc
                    .0
                    .iter()
                    .find(|s| s.escape == 0 && (s.offset..s.offset + s.len).contains(&offset))
                else {
                    continue;
                };
                // Meant to be read: `unused_variable` would point away from the mistake
                if let Some((true, slot, _)) = local {
                    self.mark_read(slot);
                }
                let pos = Pos {
                    line: span.at.line,
                    col: span.at.col + (offset - span.offset),
                };
                self.warn(
                    pos,
                    DiagCode::PossibleMissingDollar,
                    vec![("name", s(&name))],
                );
            }
        }
    }

    /// Records a string literal written in a script (`Program::string_literals`). `at` is the opening `"`.
    pub(in crate::compile) fn note_string(&mut self, parts: &[StrPart], at: Pos) {
        if !self.templates.contains(&(self.cur_mod, at.line, at.col)) {
            self.warn_missing_dollar(parts);
        }
        if self.migrate_expr
            || self.repl.is_some()
            || self.pkg_modules.values().any(|&m| m == self.cur_mod)
        {
            return;
        }
        let map = body_map(
            parts,
            Pos {
                line: at.line,
                col: at.col + 1,
            },
            None,
        );
        let (unit, unit_kind) = self.unit.clone().unzip();
        let text = crate::compile::modules::text_parts_of(parts);
        self.strings
            .push(crate::tooling::source_map::StringLiteral {
                module: self.md().name.clone(),
                unit,
                unit_kind,
                range: map.range,
                parts: crate::program::body_parts(&text, &map.parts),
            });
    }
}

/// Where a body is in the source. `empty_at` is used as the range of a body with no characters.
pub(in crate::compile) fn body_map(
    parts: &[StrPart],
    empty_at: Pos,
    identity: Option<String>,
) -> alloc::sync::Arc<BodyMap> {
    let mut start = None;
    let mut end = src_pos(empty_at);
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        match p {
            StrPart::Text(_, _, loc) => {
                let spans: Vec<TextSpan> = loc
                    .0
                    .iter()
                    .map(|s| match s.escape {
                        0 => TextSpan::new(s.offset, s.len, src_pos(s.at), false),
                        w => TextSpan::escape(s.offset, src_pos(s.at), w),
                    })
                    .collect();
                if let Some(first) = spans.first() {
                    start.get_or_insert(first.at);
                }
                if let Some(last) = spans.last() {
                    end = SourcePos::new(last.at.line, last.at.col + last.width);
                }
                out.push(PartMap::Text(spans));
            }
            StrPart::Interp(_, loc) => {
                let range = src_range(loc.0, loc.1);
                start.get_or_insert(range.start);
                end = range.end;
                out.push(PartMap::Interp(range));
            }
        }
    }
    alloc::sync::Arc::new(BodyMap {
        range: SourceRange::new(start.unwrap_or(end), end),
        parts: out,
        identity,
    })
}

/// A position of the parser as a public source position.
pub(in crate::compile) fn src_pos(p: Pos) -> SourcePos {
    SourcePos::new(p.line, p.col)
}

/// A range between two positions of the parser.
pub(in crate::compile) fn src_range(start: Pos, end: Pos) -> SourceRange {
    SourceRange::new(src_pos(start), src_pos(end))
}

/// Whether `a` is `b` with two neighbouring characters in the other order.
fn swapped(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len()
        && (1..a.len()).any(|i| {
            a[i - 1] == b[i]
                && a[i] == b[i - 1]
                && a[..i - 1] == b[..i - 1]
                && a[i + 1..] == b[i + 1..]
        })
}

/// The name at the start of `text` and what follows it (an empty name when it does not start with one).
fn leading_word(text: &str) -> (&str, &str) {
    use crate::base::ident::{is_ident_continue, is_ident_start};
    if !text.starts_with(is_ident_start) {
        return ("", text);
    }
    let end = text.find(|c| !is_ident_continue(c)).unwrap_or(text.len());
    text.split_at(end)
}

/// The name of a line shaped `name(…)` or `path::name(…)` (the name followed directly by `(`, the line ending with `)`).
fn call_shaped(text: &str) -> Option<&str> {
    use crate::base::ident::{is_ident_continue, is_ident_start};
    if !text.ends_with(')') {
        return None;
    }
    let mut end = 0;
    loop {
        let rest = &text[end..];
        let mut chars = rest.char_indices();
        let (_, first) = chars.next()?;
        if !is_ident_start(first) {
            return None;
        }
        let len = chars
            .find(|&(_, c)| !is_ident_continue(c))
            .map_or(rest.len(), |(i, _)| i);
        end += len;
        match text[end..].strip_prefix("::") {
            Some(_) => end += 2,
            None => break,
        }
    }
    text[end..].starts_with('(').then(|| &text[..end])
}

/// The `{name}` and `{name.field}` of a text and the offset (in characters) of their `{`. `{{…}}` and `${…}` (with an
/// escaped `$`) are not looked at.
fn braced_names(text: &str) -> Vec<(u32, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    for open in (0..chars.len()).filter(|i| chars[*i] == '{') {
        if open > 0 && matches!(chars[open - 1], '{' | '$') {
            continue;
        }
        let Some(len) = chars[open + 1..].iter().position(|c| *c == '}') else {
            break;
        };
        let close = open + 1 + len;
        let name: String = chars[open + 1..close].iter().collect();
        let mut words = name.split('.');
        let named = words.next().is_some_and(crate::base::ident::is_identifier)
            && words.all(|w| {
                crate::base::ident::is_identifier(w)
                    || (!w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()))
            });
        if named && chars.get(close + 1) != Some(&'}') {
            found.push((open as u32, crate::base::ident::normalize_name(&name)));
        }
    }
    found
}
