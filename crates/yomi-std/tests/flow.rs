//! `flow`: the steps in a second that the host reads from the VM to count the waits.

use yomi_core::{Registry, Source, StepRate, Vm, VmConfig, Yield};

// @spec: pkg-flow.step-rate.config vm-waited.step-rate
#[test]
fn the_host_reads_the_step_rate_of_the_config_from_the_vm() {
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    let src = "use std::flow\nlabel start {\n    @flow::wait(0.25)\n}\n";
    let prog = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(vm.step_rate(), None);

    let rate = StepRate::new(60);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().step_rate(rate)).unwrap();
    assert_eq!(vm.step_rate(), rate);
    // the core does not count the wait: it stops and leaves the steps to the host
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert_eq!(vm.step_rate().unwrap().steps(0.25), 15);
}
