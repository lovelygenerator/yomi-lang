//! Tests of the `heap` package (`spec/packages/heap.md`).

use yomi_core::{Registry, Source, Value, Vm, VmConfig, Yield};

fn run_lines(body: &str) -> Vec<String> {
    let src = format!("use std::heap\nlabel start {{\n{body}\n}}\n");
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => {
                match &args[..] {
                    [Value::Str(s)] => out.push(s.to_string()),
                    other => panic!("{other:?}"),
                }
                vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
            }
            Yield::End => return out,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn empty_and_single_element_heaps() {
    let out = run_lines(
        r#"
    let mut h: list<int> = []
    @ui::show("${heap::peek(h)}")
    @ui::show("${heap::pop(&mut h)}")
    @heap::heapify(&mut h)
    @ui::show("${h.len()}")
    @heap::push(&mut h, 42)
    @ui::show("${heap::peek(h)}")
    @ui::show("${heap::pop(&mut h)}")
    @ui::show("${heap::pop(&mut h)}")
    let mut one = [7]
    @heap::heapify(&mut one)
    @ui::show("${heap::pop(&mut one)}")
"#,
    );
    assert_eq!(
        out,
        [
            "None", "None", "0", "Some(42)", "Some(42)", "None", "Some(7)"
        ]
    );
}

// @spec: pkg-heap.min-heap
#[test]
fn push_peek_and_pop_preserve_min_heap_order_with_duplicates_and_negatives() {
    let out = run_lines(
        r#"
    let mut h: list<int> = []
    for x in [5, -2, 8, 1, 5, 0, -2, 3, 9, 1] {
        @heap::push(&mut h, x)
    }
    @ui::show("${heap::peek(h)}")
    let mut drained: list<int> = []
    while let Some(v) = heap::pop(&mut h) {
        drained.push(v)
    }
    @ui::show("${drained}")
    @ui::show("${heap::peek(h)}")
"#,
    );
    assert_eq!(
        out,
        ["Some(-2)", "[-2, -2, 0, 1, 1, 3, 5, 5, 8, 9]", "None"]
    );
}

// @spec: pkg-heap.list
#[test]
fn heapify_turns_arbitrary_list_into_valid_min_heap() {
    let out = run_lines(
        r#"
    let mut h = [9, 4, 7, 1, -3, 6, 2, 8, 5, 0, 1]
    @heap::heapify(&mut h)
    @ui::show("${heap::peek(h)}")
    let mut sorted: list<int> = []
    while let Some(v) = heap::pop(&mut h) {
        sorted.push(v)
    }
    @ui::show("${sorted}")
"#,
    );
    assert_eq!(out, ["Some(-3)", "[-3, 0, 1, 1, 2, 4, 5, 6, 7, 8, 9]"]);
}

#[test]
fn interleaved_push_and_pop_with_priority_tuples_and_strings() {
    let out = run_lines(
        r#"
    let mut q: list<(int, str)> = []
    @heap::push(&mut q, (3, "c"))
    @heap::push(&mut q, (1, "b"))
    @heap::push(&mut q, (1, "a"))
    @ui::show("${heap::pop(&mut q)}")
    @heap::push(&mut q, (2, "d"))
    @heap::push(&mut q, (0, "z"))
    let mut items: list<str> = []
    while let Some((_, name)) = heap::pop(&mut q) {
        items.push(name)
    }
    @ui::show("${items}")
"#,
    );
    assert_eq!(out, ["Some((1, a))", "[z, b, d, c]"]);
}

#[test]
fn non_ord_element_type_is_rejected() {
    let src = "use std::heap\nlabel start {\n    let mut h = [|x: int| x]\n    @heap::heapify(&mut h)\n}\n";
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    let err =
        yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default()).unwrap_err();
    assert!(format!("{err:?}").contains("ConstraintNotMet"), "{err:?}");
}

// @spec: pkg-heap.children
#[test]
fn the_layout_of_a_heap_follows_the_written_swaps() {
    let out = run_lines(
        r#"
    let mut h = [5, 3, 8, 1, 9, 2]
    @heap::heapify(&mut h)
    @ui::show("${h}")
    let least = heap::pop(&mut h)
    @ui::show("${least} ${h}")
"#,
    );
    assert_eq!(out, ["[1, 3, 2, 5, 9, 8]", "Some(1) [2, 3, 8, 5, 9]"]);
}
