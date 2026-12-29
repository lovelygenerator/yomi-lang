//! Read-only data the host lends to commands (`spec/host/03-packages.md` 3.3).

use std::sync::Arc;

use yomi_core::{
    Ctx, Input, Package, PackageReg, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};

struct Tiles(Vec<i64>);

struct Field;
impl Package for Field {
    const NAME: &'static str = "field";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("field::tile", |ctx: &Ctx<Field>, i: i64| -> i64 {
            ctx.host::<Tiles>()
                .and_then(|t| t.0.get(i as usize).copied())
                .unwrap_or(-1)
        });
    }
}

fn setup() -> (Program, Registry) {
    let mut reg = Registry::new();
    reg.stop::<(i64,), ()>("ui::show").unwrap();
    reg.package::<Field>().unwrap();
    let src = "use field\n\nlabel start {\n    ui::show(field::tile(1))\n    ui::show(field::tile(1))\n}\n";
    let (prog, _) = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    (prog, reg)
}

fn shown(vm: &mut Vm<'_>) -> Value {
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => args[0].clone(),
        y => panic!("{y:?}"),
    }
}

// @spec: vm-config.host-data ctx.host
#[test]
fn commands_read_the_data_the_host_lends_and_saves_leave_it_out() {
    let (prog, reg) = setup();
    let cfg = VmConfig::default().host_data(Arc::new(Tiles(vec![0, 7])));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(shown(&mut vm), Value::Int(7));
    let save = vm.save().unwrap();

    vm.set_host_data(Arc::new(Tiles(vec![0, 9])));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(shown(&mut vm), Value::Int(9));

    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    assert!(loaded.remove_host_data::<Tiles>().is_none());
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(shown(&mut loaded), Value::Int(-1));
}
