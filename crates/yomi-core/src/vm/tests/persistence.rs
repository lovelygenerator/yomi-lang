//! Tests of completing saves (persistent data and so on): `persistent var`, persistent data, rollback, random generator,
//! history.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |r| {
        r.stop::<(String, i64), ()>("game::give").unwrap();
    })
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

/// Advances by one stop point (runs and returns the body of the stop point it stopped at; `None` at the end).
fn advance(vm: &mut Vm<'_>) -> Option<String> {
    let y = vm.run().expect("run できる");
    if matches!(y, Yield::End) {
        return None;
    }
    Some(text_of(&y))
}

// ---------------------------------------------------------------------------
// persistent var
// ---------------------------------------------------------------------------

const PERSIST_SRC: &str = "persistent var vol: int = 3\nsave var gold: int = 10\nlabel start {\n  vol += 1\n  gold += 5\n  音量${vol} 金${gold} #a\n  vol = vol * 2\n  gold = 0\n  音量${vol} #b\n}\n";

// @spec: save.two-kinds persistent.not-in-save
#[test]
fn saves_contain_neither_persistent_var_nor_passed_stop_points() {
    let reg = registry();
    let prog = compile_ok(PERSIST_SRC);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    advance(&mut vm);
    let first = vm.save().unwrap();
    // Rewriting only the persistent data does not change the bytes of the save
    let mut other = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    advance(&mut other);
    let mut pb = other.save_persistent().unwrap();
    // Make persistent data with a different value (vol to 99)
    let mut vm99 = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm99.globals[0] = Value::Int(99);
    pb.clear();
    pb.extend(vm99.save_persistent().unwrap());
    other.load_persistent(&pb).unwrap();
    assert_eq!(var(&other, "vol"), Value::Int(99));
    // The current stop point of `other` has its arguments rebuilt, so the body changes. The save is at the same position with
    // the same save vars
    let second = other.save().unwrap();
    // Only the last record of the history may differ, so read back and compare the variables (`save var`s)
    let (a, _) = Vm::load(&prog, &reg, VmConfig::default(), &first).unwrap();
    let (b, _) = Vm::load(&prog, &reg, VmConfig::default(), &second).unwrap();
    assert_eq!(var(&a, "gold"), var(&b, "gold"));
    // Without persistent data, vol is the declared initial value in both
    assert_eq!(var(&a, "vol"), Value::Int(3));
    assert_eq!(var(&b, "vol"), Value::Int(3));
}

#[test]
fn save_with_broken_all_zero_rng_state_is_broken() {
    let reg = registry();
    let prog = compile_ok("label start {\n  あ #a\n}\n");
    let vm = Vm::new(&prog, &reg, VmConfig::default().seed(0)).unwrap();
    let mut vm = vm;
    advance(&mut vm);
    let mut bytes = vm.save().unwrap();
    // Make a body whose random state (two u64s, variable-length integers) is zero
    let rng = vm.args_rng.main.state();
    let mut body = postcard::to_stdvec(&rng).unwrap();
    let at = bytes
        .windows(body.len())
        .position(|w| w == body.as_slice())
        .expect("乱数の状態がある");
    body.iter_mut().for_each(|b| *b = 0);
    bytes[at..at + body.len()].copy_from_slice(&body);
    crate::vm::save::reseal(&mut bytes);
    let e = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap_err();
    assert!(matches!(
        e.kind,
        LoadErrorKind::Corrupt | LoadErrorKind::ChecksumMismatch
    ));
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

const HISTORY_SRC: &str = "identity 案内人 = \"あんないにん\"\nsave var n: int = 7\nlabel start {\n  素 ${n} と ${n + 1} #p1\n  案内人「やあ ${n * 2}」 #p2\n  @game::give(\"薬${n}\", n)\n  choice {\n    「はい ${n}」 #yes => {\n      終 #e\n    }\n    「いいえ」 #no => {\n      終 #e2\n    }\n  }\n}\n";

#[test]
fn history_records_share_names_and_the_arguments_of_the_current_stop_point() {
    let reg = registry();
    let prog = compile_ok(
        "label start {\n  let mut i = 0\n  while i < 3 {\n    素 ${i} 回目 #p\n    i += 1\n  }\n  終 #e\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    for _ in 0..3 {
        advance(&mut vm);
        // The record of the current stop point holds the same arguments as the stop notification
        let last = vm.history().last().unwrap().clone();
        let src = vm.cur_src.clone().unwrap();
        assert!(Arc::ptr_eq(&last.args, &src.args));
        assert!(Arc::ptr_eq(&last.values, &src.values));
        resume(&mut vm);
    }
    let h = vm.history().to_vec();
    assert_eq!(h.len(), 3);
    for r in &h[1..] {
        assert!(Shared::ptr_eq(&r.label, &h[0].label));
        assert!(Shared::ptr_eq(
            r.key.as_ref().unwrap(),
            h[0].key.as_ref().unwrap()
        ));
        assert!(Shared::ptr_eq(&r.command, &h[0].command));
    }
    assert_eq!(h[2].key.as_deref(), Some("main::start#p"));
    assert_eq!(h[2].values.to_vec(), vec![vec!["2".to_string()]]);
}

// @spec: history.args-shape
#[test]
fn history_args_with_option_lists_and_identity_survive_save_and_restore() {
    let reg = registry();
    let prog = compile_ok(HISTORY_SRC);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    for _ in 0..3 {
        advance(&mut vm);
        resume(&mut vm);
    }
    advance(&mut vm);
    let bytes = vm.save().unwrap();
    let (vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    let h = vm2.history();
    assert_eq!(
        h[1].args[0],
        Value::some(Value::Identity(Shared::new(crate::Identity {
            id: "案内人".into(),
            name: "あんないにん".into()
        })))
    );
    assert_eq!(
        h[3].args.to_vec(),
        vec![
            Value::List(
                vec![
                    Value::Str("「はい 7」".into()),
                    Value::Str("「いいえ」".into())
                ]
                .into()
            ),
            Value::List(
                vec![
                    Value::some(Value::Str("yes".into())),
                    Value::some(Value::Str("no".into()))
                ]
                .into()
            )
        ]
    );
}

#[test]
fn what_local_types_hold_is_found_once_and_matches_the_types() {
    let src = "struct F { f: fn(int) -> int }\nstruct W { inner: Option<F>, n: int }\nfn twice(x: int) -> int {\n  return x * 2\n}\n\nlabel start {\n  let w = W { inner: Some(F { f: twice }), n: 1 }\n  let it = [1, 2].iter()\n  let n = 3\n  a ${w.n} ${n}\n  b ${it.sum()}\n}\n";
    let program = compile_ok(src);
    let locals = program.labels.iter().flat_map(|l| l.locals.iter());
    let locals: Vec<_> = locals
        .chain(program.fns.iter().flat_map(|f| f.locals.iter()))
        .collect();
    assert!(locals.iter().any(|l| l.ty.holds_fn(&program.types)));
    assert!(locals.iter().any(|l| l.ty.holds_iter(&program.types)));
    for l in locals {
        assert!(program.local_holds.contains_key(&l.ty), "{}", l.name);
        assert_eq!(
            program.holds_fn(&l.ty),
            l.ty.holds_fn(&program.types),
            "{}",
            l.name
        );
        assert_eq!(
            program.holds_iter(&l.ty),
            l.ty.holds_iter(&program.types),
            "{}",
            l.name
        );
    }
    // A type no local variable has is still answered from the types
    let other = crate::value::Ty::List(Shared::new(crate::value::Ty::Struct(
        "main::F".into(),
        Vec::new().into(),
    )));
    assert!(!program.local_holds.contains_key(&other));
    assert_eq!(program.holds_fn(&other), other.holds_fn(&program.types));
}

/// `list<int>` and `int` as `dyn Sub`, whose methods take the functions of a type argument.
const TABLES: &str = "trait Make { fn make() -> int }\nimpl Make for int { fn make() -> int { 5 } }\ntrait F { fn f(&self) -> int }\ntrait Sub: F { fn z(&self) -> int { 1 } }\nimpl<T: Make> F for list<T> { fn f(&self) -> int { T::make() } }\nimpl<T: Make> Sub for list<T> {}\nimpl F for int { fn f(&self) -> int { self } }\nimpl Sub for int {}\nstruct Held { d: dyn Sub }\nsave var one: dyn Sub = 7\nsave var many: list<dyn Sub> = [7]\nsave var held: Held = Held { d: 7 }\nlabel start {\n  let xs = [1]\n  let d: dyn Sub = xs\n  many.push(d)\n  held = Held { d: d }\n  a\n  b ${one.f()} ${many[0].z()} ${many[1].f()} ${held.d.f()}\n}\n";

/// The value without the tables of its `dyn` values (`keep` 0), or with only their first `keep` methods.
fn with_older_tables(v: Value, ty: &crate::value::Ty, p: &Program, keep: usize) -> Value {
    v.map_dyn(ty, &p.types, &mut |v, _| {
        let Value::Struct(st) = &v else { return v };
        let [inner, Value::List(fns)] = st.values() else {
            return v;
        };
        // (a list never went without its table: calling its methods failed)
        if keep == 0 && !matches!(inner, Value::List(_)) {
            return inner.clone();
        }
        let keep = keep.max(1);
        let fns: Vec<Value> = fns.as_slice().iter().take(keep).cloned().collect();
        let fields = vec![inner.clone(), Value::List(fns.into())];
        Value::Struct(Shared::new(crate::value::StructValue::new(
            st.shape().clone(),
            fields,
        )))
    })
}

// @spec: trait.dyn-save trait.dyn-method-table
#[test]
fn a_dyn_value_saved_without_its_whole_table_gets_it_when_loaded() {
    let reg = registry();
    let prog = compile_ok(TABLES);
    for keep in [0, 1, 2] {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        advance(&mut vm);
        let expected = vm.globals.clone();
        for (g, v) in prog.globals.iter().zip(&mut vm.globals) {
            *v = with_older_tables(v.clone(), &g.ty, &prog, keep);
        }
        assert_eq!(
            format!("{expected:?}") == format!("{:?}", vm.globals),
            keep == 2
        );
        let (mut loaded, report) =
            Vm::load(&prog, &reg, VmConfig::default(), &vm.save().unwrap()).unwrap();
        assert_ne!(report.resolved_by, ResolvedBy::LabelStart);
        assert_eq!(format!("{expected:?}"), format!("{:?}", loaded.globals));
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        assert_eq!(advance(&mut loaded).unwrap(), "b 7 1 5 5", "{keep}");
    }
}
