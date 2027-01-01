//! `const fn`: registering them, checking their bodies, and calling them in constant expressions.
//!
//! A call in a constant expression is computed by running the compiled `fn`, so compilation goes in passes: a pass that
//! meets a call without a value uses a stand-in (the default value of the return type), and the calls it met are run
//! with that pass's program before the next pass. The last pass is the first one whose calls all had values and whose
//! values the same program gives again.

use crate::compile::decl::inherent::InherentFn;
use crate::compile::*;
use crate::value::LabelId;
use crate::value::saved::Code;
use crate::vm::VmErrorKind;
use crate::vm::{Vm, VmConfig};

/// A failed call: the arguments of `const_eval_failed`.
#[derive(Clone, PartialEq)]
struct ConstFailure {
    args: Vec<(&'static str, DiagArg)>,
    /// The `fn` called a constant query that has only a declaration here.
    unknown: bool,
}

impl From<&VmErrorKind> for ConstFailure {
    fn from(kind: &VmErrorKind) -> Self {
        ConstFailure {
            args: super::consts::const_failure_args(kind),
            unknown: kind
                .command_error()
                .is_some_and(|(code, _)| code == "core.decl_only_function"),
        }
    }
}

/// The most passes one compilation makes before giving up on `const fn` calls.
const MAX_PASSES: usize = 64;

/// What the passes of one compilation share about `const fn` calls.
#[derive(Default)]
pub(crate) struct ConstFnRun {
    /// The calls met so far, by the `fn` and the arguments.
    calls: HashMap<String, ConstCall>,
    /// The calls of this pass without a value.
    missed: Vec<String>,
    /// The calls of this pass that had a value.
    used: Vec<String>,
    /// The `const`s each `const fn` body reads (module, name), from the previous pass.
    reads: HashMap<u32, Vec<(usize, String)>>,
    /// The `const fn`s each `const fn` body calls, from the previous pass.
    callees: HashMap<u32, Vec<u32>>,
    next_reads: HashMap<u32, Vec<(usize, String)>>,
    next_callees: HashMap<u32, Vec<u32>>,
}

struct ConstCall {
    flat: u32,
    args: Vec<Value>,
    /// The module and position of a call that met it (where a failure is reported).
    at: (usize, Pos),
    result: Option<Result<Value, ConstFailure>>,
}

impl ConstFnRun {
    /// Gets ready for the next pass.
    fn next_pass(&mut self) {
        self.missed.clear();
        self.used.clear();
        self.reads = core::mem::take(&mut self.next_reads);
        self.callees = core::mem::take(&mut self.next_callees);
    }

    /// Runs the calls `keys` with `program`, at the cost `left` together. Returns whether a value differs from the one known
    /// before.
    fn run(
        &mut self,
        keys: &[String],
        program: &Program,
        registry: &Registry,
        left: &mut u64,
    ) -> bool {
        let vm = Vm::blank_with_any(
            crate::program::ProgRef::Borrowed(program),
            crate::host::registry::RegRef::Borrowed(registry),
            VmConfig::default(),
        );
        let mut vm = match vm {
            Ok(vm) => vm,
            // The program was compiled with this registry, so it has every command; if not, say why, instead of trying again
            Err(e) => {
                let failure = ConstFailure::from(&e.kind);
                let mut changed = false;
                for key in keys {
                    if let Some(call) = self.calls.get_mut(key) {
                        changed |= !matches!(&call.result, Some(Err(f)) if *f == failure);
                        call.result = Some(Err(failure.clone()));
                    }
                }
                return changed;
            }
        };
        let mut changed = false;
        for key in keys {
            let Some(call) = self.calls.get_mut(key) else {
                continue;
            };
            vm.cfg.max_cost_per_run = Some(*left);
            let r = vm
                .call_fn_index(call.flat as usize, call.args.clone())
                .map_err(|e| ConstFailure::from(&e.kind));
            *left = left.saturating_sub(vm.sync_cost);
            let same = match (&call.result, &r) {
                (Some(Ok(a)), Ok(b)) => format!("{a:?}") == format!("{b:?}"),
                (Some(Err(a)), Err(b)) => a == b,
                _ => false,
            };
            changed |= !same;
            call.result = Some(r);
        }
        changed
    }
}

/// Compiles in passes until every `const fn` call in a constant expression has its value (see the module documentation).
/// `pass` compiles once with the shared state.
pub(in crate::compile) fn compile_in_passes(
    registry: &Registry,
    mut pass: impl FnMut(&mut ConstFnRun) -> PassResult,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut run = ConstFnRun::default();
    let limit = VmConfig::default().max_cost_per_run.unwrap_or(u64::MAX);
    let mut left = limit;
    let mut n = 0;
    loop {
        n += 1;
        let r = pass(&mut run);
        if run.missed.is_empty() && run.used.is_empty() {
            return r;
        }
        let Ok((program, _)) = &r else {
            return r;
        };
        let more = if run.missed.is_empty() {
            let used = run.used.clone();
            // The same calls again, to see that the values settled
            run.run(&used, program, registry, &mut { limit })
        } else {
            let missed = run.missed.clone();
            run.run(&missed, program, registry, &mut left);
            true
        };
        if !more {
            return r;
        }
        if n == MAX_PASSES {
            return Err(too_deep(&run, program));
        }
        run.next_pass();
    }
}

/// The diagnostic when the calls did not settle within the passes.
fn too_deep(run: &ConstFnRun, program: &Program) -> Vec<Diagnostic> {
    let key = run.missed.first().or_else(|| run.used.first());
    let Some(call) = key.and_then(|k| run.calls.get(k)) else {
        return Vec::new();
    };
    let (m, pos) = call.at;
    vec![Diagnostic {
        severity: Severity::Error,
        module: program.modules.get(m).cloned().unwrap_or_default(),
        line: pos.line,
        col: pos.col,
        code: DiagCode::ConstEvalFailed,
        args: vec![("error", s("too_deep"))],
    }]
}

pub(in crate::compile) type PassResult = Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>>;

impl Compiler<'_> {
    /// Registers the `const fn`s of every module (before `const`s are computed). One with type parameters is
    /// `invalid_const_fn`.
    pub(in crate::compile) fn declare_const_fns(&mut self, asts: &[&Module], fn_base: &[usize]) {
        for (m, ast) in asts.iter().enumerate() {
            for (i, f) in ast.fns.iter().enumerate() {
                let Some(at) = f.const_fn else {
                    continue;
                };
                if !f.type_params.is_empty() {
                    let saved = core::mem::replace(&mut self.cur_mod, m);
                    self.error(
                        at,
                        DiagCode::InvalidConstFn,
                        vec![
                            ("name", s(&f.name.replace('.', "::"))),
                            ("reason", s("type_params")),
                        ],
                    );
                    self.cur_mod = saved;
                    continue;
                }
                self.const_fns
                    .insert((fn_base[m] + i) as u32, (m, f.clone()));
            }
        }
        // The `fn` of an operator `impl` written `const fn` is known before the `impl`s are checked, so that `const`s
        // (computed before that) can call it
        for i in 0..self.op_impls.len() {
            let Some((m, index)) = self.op_impls[i].decl else {
                continue;
            };
            let method = self.op_impls[i].op.method();
            let found = asts[m].impls[index]
                .methods
                .iter()
                .find(|meth| meth.name == method)
                .and_then(|meth| meth.body)
                .map(|b| (fn_base[m] + b) as u32);
            if let Some(flat) = found.filter(|f| self.const_fns.contains_key(f)) {
                self.op_impls[i].target = crate::compile::expr::operators::OpTarget::Fn(Some(flat));
            }
        }
    }

    /// The signature of a `const fn`, decided once (`declare` takes it instead of deciding it again).
    fn const_fn_sig(&mut self, flat: u32) -> Sig {
        if let Some(sig) = self.const_fn_sigs.get(&flat) {
            return sig.clone();
        }
        let (m, decl) = self.const_fns[&flat].clone();
        let saved = core::mem::replace(&mut self.cur_mod, m);
        let sig = self.signature(&decl);
        self.cur_mod = saved;
        self.const_fn_sigs.insert(flat, sig.clone());
        sig
    }

    /// The `const fn` a call in a constant expression names, with the name as written and the arguments.
    #[inline(never)]
    pub(in crate::compile) fn const_fn_target<'e>(
        &mut self,
        e: &'e Expr,
    ) -> Option<(u32, String, &'e [Expr], Pos)> {
        if self.const_fns.is_empty() {
            return None;
        }
        let (flat, written, args, pos) = match e {
            Expr::Call(n, args, p, ..) => (self.const_fn_in(self.cur_mod, n)?, n.clone(), args, *p),
            Expr::QueryCall(head, member, args, p, ..) => {
                let written = format!("{head}::{member}");
                let flat = match self.inherent_path(&Expr::Name(head.clone(), *p), member) {
                    Some((f, _)) => f.flat,
                    None => {
                        let midx = self.peek_module(head).or_else(|| self.pkg_source(head))?;
                        self.const_fn_in(midx, member)?
                    }
                };
                (flat, written, args, *p)
            }
            Expr::Method(base, name, args, p, Sep::Path) => {
                let (f, written) = self.inherent_path(base, name)?;
                (f.flat, written, args, *p)
            }
            _ => return None,
        };
        self.const_fns
            .contains_key(&flat)
            .then_some((flat, written, args.as_slice(), pos))
    }

    /// The return type of the `const fn` that `e` calls, if it is such a call.
    pub(in crate::compile) fn const_fn_ret(&mut self, e: &Expr) -> Option<Ty> {
        let (flat, ..) = self.const_fn_target(e)?;
        match self.const_fn_sig(flat).ret {
            RetTy::Ty(t) => Some(t),
            _ => None,
        }
    }

    /// The `const fn` named `name` written at the top of module `m`.
    fn const_fn_in(&self, m: usize, name: &str) -> Option<u32> {
        self.const_fns
            .iter()
            .find(|(_, (dm, d))| *dm == m && d.name == name)
            .map(|(&flat, _)| flat)
    }

    /// A `const fn` call in a constant expression.
    #[inline(never)]
    pub(in crate::compile) fn const_fn_call(
        &mut self,
        (flat, written, args, pos): (u32, String, &[Expr], Pos),
        hint: Option<&Ty>,
    ) -> Option<Value> {
        if self.const_trace.is_some() {
            return None;
        }
        if self.private_fn_use(&written, pos) {
            self.const_quiet = true;
            return None;
        }
        if let Some(f) = self.inherent_fn_of(flat)
            && self.private_inherent_use(&f, &written, pos)
        {
            self.const_quiet = true;
            return None;
        }
        let sig = self.const_fn_sig(flat);
        if sig.has_mut() {
            self.error(pos, DiagCode::NotConstant, vec![]);
            return None;
        }
        let errors = self.error_count();
        let arranged = self.arrange_args(&written, args, &sig.specs(), pos);
        if self.error_count() > errors {
            return None;
        }
        if arranged.len() != sig.params.len() {
            self.arg_count_error(&written, sig.params.len(), arranged.len(), pos);
            return None;
        }
        let mut values = Vec::with_capacity(arranged.len());
        for (a, want) in arranged.iter().zip(&sig.params) {
            let Some(want) = want else {
                self.const_quiet = true;
                return None;
            };
            let v = self.const_part(a, Some(want))?;
            if !v.matches_in(want, &self.types) {
                self.type_mismatch(a.pos(), &want.name(), &v.ty().name());
                return None;
            }
            values.push(v);
        }
        // Function values do not tell their types, so what the call gives is checked here
        if let (RetTy::Ty(ret), Some(want)) = (&sig.ret, hint)
            && ret.contains_fn()
            && ret != want
        {
            self.type_mismatch(pos, &want.name(), &ret.name());
            return None;
        }
        let v = self.const_fn_with(flat, &written, values, &sig, pos)?;
        // A lambda made in the call is not known when the next pass compiles
        if self.holds_made_fn(&v) {
            self.error(pos, DiagCode::NotConstant, vec![]);
            return None;
        }
        Some(v)
    }

    /// The value of a `const` named where `hint` is expected (function values do not tell their types).
    pub(in crate::compile) fn const_named(
        &mut self,
        r: Option<(Value, Ty)>,
        hint: Option<&Ty>,
        pos: Pos,
    ) -> Option<Value> {
        if let (Some((_, ty)), Some(want)) = (&r, hint)
            && ty.contains_fn()
            && ty != want
        {
            self.type_mismatch(pos, &want.name(), &ty.name());
            return None;
        }
        self.const_use(r)
    }

    /// The name of a `fn` (`half`, `util::half`, `Hero::greet`) or a label as a value in a constant expression. `None` if it
    /// names neither.
    pub(in crate::compile) fn const_fn_name(
        &mut self,
        e: &Expr,
        hint: Option<&Ty>,
    ) -> Option<Option<Value>> {
        let (code, written, pos) = match e {
            Expr::Name(n, p) => (self.md().early_code(n)?, n.clone(), *p),
            Expr::Qualified(head, n, p) => {
                match self.inherent_path(&Expr::Name(head.clone(), *p), n) {
                    Some((f, written)) => (Code::Fn(f.flat), written, *p),
                    None => {
                        let m = self.peek_module(head).or_else(|| self.pkg_source(head))?;
                        let code = self.modules[m].early_code(n)?;
                        (code, format!("{head}::{n}"), *p)
                    }
                }
            }
            Expr::Field(base, n, p, Sep::Path) => {
                let (f, written) = self.inherent_path(base, n)?;
                (Code::Fn(f.flat), written, *p)
            }
            _ => return None,
        };
        if self.const_trace.is_some() {
            return Some(None);
        }
        match hint {
            Some(want @ (Ty::Fn(..) | Ty::Label(..))) => {
                self.keep_const_fn_value(code, written, want, pos);
                if matches!(want, Ty::Fn(..)) != matches!(code, Code::Fn(_)) {
                    // (reported by `check_const_fn_values`)
                    self.const_quiet = true;
                    return Some(None);
                }
            }
            Some(_) => return Some(None),
            None => {
                self.error(pos, DiagCode::CannotInferType, vec![]);
                return Some(None);
            }
        }
        Some(Some(match code {
            Code::Fn(f) => Value::Fn(Shared::new(crate::value::FnValue {
                f,
                captures: Box::new([]),
            })),
            Code::Label(l) => Value::Label(LabelId(l)),
        }))
    }

    /// Remembers a `fn` or label used as a value where `want` is expected, to check it once every signature is known.
    pub(in crate::compile) fn keep_const_fn_value(
        &mut self,
        code: Code<u32>,
        written: String,
        want: &Ty,
        pos: Pos,
    ) {
        let module = self.cur_mod;
        self.const_fn_values
            .push(crate::compile::model::ConstFnValue {
                module,
                pos,
                code,
                written,
                want: want.clone(),
            });
    }

    /// Checks the `fn`s and labels used as values in constant expressions (each place once, though it can be computed more than once).
    pub(in crate::compile) fn check_const_fn_values(&mut self) {
        let mut found = core::mem::take(&mut self.const_fn_values);
        found.sort_by_key(|v| (v.module, v.pos.line, v.pos.col));
        found.dedup_by_key(|v| (v.module, v.pos.line, v.pos.col));
        let saved = self.cur_mod;
        for v in found {
            self.cur_mod = v.module;
            let found = match v.code {
                Code::Fn(f) => {
                    if let Some(f) = self.inherent_fn_of(f)
                        && self.private_inherent_use(&f, &v.written, v.pos)
                    {
                        continue;
                    }
                    self.fn_value_type(f, &v.written, v.pos)
                }
                Code::Label(l) => self.label_value_type(l, &v.written, v.pos),
            };
            if let Some(t) = found
                && t != v.want
            {
                self.type_mismatch(v.pos, &v.want.name(), &t.name());
            }
        }
        self.cur_mod = saved;
    }

    /// Whether the value holds a function the compiler numbers while compiling bodies (a lambda).
    fn holds_made_fn(&self, v: &Value) -> bool {
        let mut todo = vec![v];
        while let Some(v) = todo.pop() {
            match v {
                Value::Fn(fv) if fv.f >= self.fn_total => return true,
                Value::List(items) => todo.extend(items.as_slice().iter()),
                Value::Map(entries) => todo.extend(entries.entries().map(|(_, v)| v)),
                Value::Option(crate::value::OptionValue(Some(inner))) => todo.push(inner),
                Value::Result(r) => todo.push(r.get().unwrap_or_else(|e| e)),
                Value::Struct(st) | Value::Tuple(st) => todo.extend(st.values().iter()),
                Value::Enum(e) => todo.extend(e.args().iter()),
                _ => {}
            }
        }
        false
    }

    /// The `const fn` of an operator trait's `impl` that `op` calls for these operands (`impl Add for V { const fn add(…) }`),
    /// with its name.
    pub(in crate::compile) fn const_op_fn(
        &self,
        op: crate::compile::expr::operators::OpTrait,
        lhs: &Ty,
        rhs: Option<&Ty>,
    ) -> Option<u32> {
        match self.find_op(op, lhs, rhs)?.1 {
            crate::compile::expr::operators::OpTarget::Fn(Some(flat))
                if self.const_fns.contains_key(&flat) =>
            {
                Some(flat)
            }
            _ => None,
        }
    }

    /// An operator in a constant expression whose operands are values of a type with a `const fn` of the operator trait:
    /// the call of that `fn` with the operands.
    #[inline(never)]
    pub(in crate::compile) fn const_op_call(
        &mut self,
        flat: u32,
        values: Vec<Value>,
        pos: Pos,
    ) -> Option<Value> {
        if self.const_trace.is_some() {
            return None;
        }
        let sig = self.const_fn_sig(flat);
        let written = self.const_fns[&flat].1.name.replace('.', "::");
        self.const_fn_with(flat, &written, values, &sig, pos)
    }

    /// Runs (or takes the result of an earlier pass of) the `const fn` `flat` with the argument values.
    fn const_fn_with(
        &mut self,
        flat: u32,
        written: &str,
        values: Vec<Value>,
        sig: &Sig,
        pos: Pos,
    ) -> Option<Value> {
        let ret = match &sig.ret {
            RetTy::Ty(t) => t.clone(),
            RetTy::None => {
                self.warn(pos, DiagCode::CallWithoutValue, vec![("name", s(written))]);
                return Some(Value::Unit);
            }
            // A `fn` that does not return gives no value (its body is not constant either)
            RetTy::Bad | RetTy::Never => {
                self.const_quiet = true;
                return None;
            }
        };
        if !self.const_fn_reads_ready(flat) {
            self.const_quiet = true;
            return None;
        }
        let key = format!("{flat}:{values:?}");
        let known = self
            .const_run
            .calls
            .get(&key)
            .and_then(|c| c.result.clone());
        match known {
            Some(Ok(v)) => {
                self.const_run.used.push(key);
                // The tables of `dyn` values are made again (`Compiler::give_const_tables`)
                Some(v.without_tables(&ret, &self.types))
            }
            Some(Err(failure)) => {
                self.const_run.used.push(key);
                // What the arguments or the `fn` are computed from is not known here, so the value is not either
                if failure.unknown || self.const_unknown {
                    self.const_unknown = true;
                    return Some(self.any_const(ret, flat, pos));
                }
                self.error(pos, DiagCode::ConstEvalFailed, failure.args);
                None
            }
            None => {
                let at = (self.cur_mod, pos);
                self.const_run
                    .calls
                    .entry(key.clone())
                    .or_insert(ConstCall {
                        flat,
                        args: values,
                        at,
                        result: None,
                    });
                self.const_run.missed.push(key);
                self.const_stand_in = true;
                Some(self.any_const(ret, flat, pos))
            }
        }
    }

    /// Some value of the type `ty`, in place of one that the `const fn` `flat` gives.
    fn any_const(&mut self, ty: Ty, flat: u32, pos: Pos) -> Value {
        match ty {
            // (function types have no default)
            Ty::Fn(..) => Value::Fn(Shared::new(crate::value::FnValue {
                f: flat,
                captures: Box::new([]),
            })),
            Ty::Label(..) => Value::Label(LabelId(0)),
            ty => self.default_const(&ty, pos),
        }
    }

    /// The inherent `fn` whose body is `flat`, if it is one.
    fn inherent_fn_of(&self, flat: u32) -> Option<InherentFn> {
        let ty = self.inherent_self.get(&flat)?;
        self.inherent
            .get(ty)?
            .iter()
            .find(|f| f.flat == flat)
            .cloned()
    }

    /// Computes the `const`s that the `const fn` reads (also through the `const fn`s it calls), as found by the previous
    /// pass, so that a `const` that reaches itself through a call is a cycle. False if one of them failed.
    fn const_fn_reads_ready(&mut self, flat: u32) -> bool {
        let mut seen = vec![flat];
        let mut i = 0;
        let mut reads: Vec<(usize, String)> = Vec::new();
        while let Some(&f) = seen.get(i) {
            i += 1;
            reads.extend(self.const_run.reads.get(&f).into_iter().flatten().cloned());
            for &c in self.const_run.callees.get(&f).into_iter().flatten() {
                if !seen.contains(&c) {
                    seen.push(c);
                }
            }
        }
        let mut ok = true;
        for (m, name) in reads {
            if let Some(None) = self.const_get(m, &name) {
                ok = false;
            }
        }
        ok
    }

    /// Notes a `const` read by the `const fn` body being compiled.
    pub(in crate::compile) fn note_const_fn_read(&mut self, m: usize, name: &str) {
        if let Some(f) = self.const_fn_body {
            let reads = self.const_run.next_reads.entry(f).or_default();
            if !reads.iter().any(|(rm, rn)| *rm == m && rn == name) {
                reads.push((m, name.to_string()));
            }
        }
    }

    /// In a `const fn` body, a call of the `fn` `flat`: notes a `const fn`, and reports another one. Returns whether it
    /// reported.
    #[inline(never)]
    pub(in crate::compile) fn const_fn_callee(
        &mut self,
        flat: u32,
        written: &str,
        pos: Pos,
    ) -> bool {
        let Some(f) = self.const_fn_body else {
            return false;
        };
        if self.const_fns.contains_key(&flat) {
            let callees = self.const_run.next_callees.entry(f).or_default();
            if !callees.contains(&flat) {
                callees.push(flat);
            }
            return false;
        }
        self.const_violation(pos, "fn", written)
    }

    /// In a `const fn` body, `module::name` read as a variable (`const_violation`).
    #[inline(never)]
    pub(in crate::compile) fn const_violation_qualified(
        &mut self,
        pos: Pos,
        module: &str,
        name: &str,
    ) -> bool {
        self.const_fn_body.is_some()
            && self.const_violation(pos, "variable", &format!("{module}::{name}"))
    }

    /// In a `const fn` body, a comparison that calls an `eq` or `cmp` of a script (`const_violation`).
    #[inline(never)]
    pub(in crate::compile) fn const_fn_comparison(&mut self, op: BinOp, lt: Option<&Ty>, pos: Pos) {
        if let Some(a) = lt
            && self.has_custom_cmp(a, matches!(op, BinOp::Eq | BinOp::Ne))
        {
            self.const_violation(pos, "trait", crate::compile::stmt::shape::bin_op_name(op));
        }
    }

    /// In a `const fn` body, reports something a constant cannot be computed with. Returns whether it reported.
    #[inline(never)]
    pub(in crate::compile) fn const_violation(&mut self, pos: Pos, what: &str, name: &str) -> bool {
        if self.const_fn_body.is_none() {
            return false;
        }
        self.error(
            pos,
            DiagCode::ConstFnViolation,
            vec![("what", s(what)), ("name", s(name))],
        );
        true
    }
}
