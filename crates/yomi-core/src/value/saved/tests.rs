//! Saved values: the depth limit counts every kind of nesting, `struct`s share a shape only when both the type and the
//! fields are the same, and a function value without a name is found wherever it is nested.

use super::*;

fn names(ns: &[&str]) -> Shared<[Shared<str>]> {
    ns.iter().map(|n| Shared::from(*n)).collect()
}

/// `1` wrapped `times` times by `wrap`, which appends the nodes that wrap the previous value.
fn wrapped(times: u32, wrap: &dyn Fn(&mut Vec<SavedNode>)) -> SavedValue {
    let mut nodes = vec![SavedNode::Int(1)];
    for _ in 0..times {
        wrap(&mut nodes);
    }
    SavedValue(nodes)
}

#[test]
fn every_kind_of_nesting_counts_toward_the_depth_limit() {
    type Wrap = (&'static str, Box<dyn Fn(&mut Vec<SavedNode>)>);
    let kinds: Vec<Wrap> = vec![
        ("Some", Box::new(|n| n.push(SavedNode::Some))),
        ("Ok", Box::new(|n| n.push(SavedNode::Ok))),
        ("Err", Box::new(|n| n.push(SavedNode::Err))),
        ("list", Box::new(|n| n.push(SavedNode::List(1)))),
        (
            "map",
            Box::new(|n| {
                n.insert(n.len() - 1, SavedNode::Int(0));
                n.push(SavedNode::Map(1));
            }),
        ),
        (
            "tuple",
            Box::new(|n| {
                n.push(SavedNode::Unit);
                n.push(SavedNode::Tuple(2));
            }),
        ),
        (
            "struct",
            Box::new(|n| {
                n.push(SavedNode::Struct {
                    ty: "a::P".into(),
                    names: names(&["x"]),
                })
            }),
        ),
        (
            "enum",
            Box::new(|n| {
                n.push(SavedNode::Enum {
                    ty: "a::E".into(),
                    variant: "V".into(),
                    n: 1,
                })
            }),
        ),
        (
            "enum with names",
            Box::new(|n| {
                n.push(SavedNode::EnumNamed {
                    ty: "a::E".into(),
                    variant: "V".into(),
                    names: names(&["x"]),
                })
            }),
        ),
        (
            "function value by name",
            Box::new(|n| {
                n.push(SavedNode::FnRef {
                    key: "a::f".into(),
                    n: 1,
                })
            }),
        ),
    ];
    for (kind, wrap) in &kinds {
        // The innermost value is at depth 1
        let fits = wrapped(MAX_VALUE_DEPTH - 1, wrap);
        let v = fits
            .decode()
            .unwrap_or_else(|| panic!("{kind}: at the limit"));
        assert!(v.depth_within(MAX_VALUE_DEPTH), "{kind}");
        assert!(
            wrapped(MAX_VALUE_DEPTH, wrap).decode().is_none(),
            "{kind}: one deeper"
        );
    }
    // Function values by number (constants of compiled programs) are counted in the same way
    let by_number = |n: &mut Vec<SavedNode>| n.push(SavedNode::Fn { f: 0, n: 1 });
    assert!(
        wrapped(MAX_VALUE_DEPTH - 1, &by_number)
            .decode_const()
            .is_some()
    );
    assert!(
        wrapped(MAX_VALUE_DEPTH, &by_number)
            .decode_const()
            .is_none()
    );
}

#[test]
fn structs_share_a_shape_only_with_the_same_type_and_fields() {
    let st = |ty: &str, field: &str| SavedNode::Struct {
        ty: ty.into(),
        names: names(&[field]),
    };
    let saved = SavedValue(vec![
        SavedNode::Int(1),
        st("a::P", "x"),
        SavedNode::Int(2),
        st("a::Q", "x"),
        SavedNode::Int(3),
        st("a::P", "y"),
        SavedNode::Int(4),
        st("a::P", "x"),
        SavedNode::List(4),
    ]);
    let Some(Value::List(items)) = saved.decode() else {
        panic!("a list")
    };
    let shapes: Vec<_> = items
        .as_slice()
        .iter()
        .map(|v| {
            let Value::Struct(s) = v else {
                panic!("a struct")
            };
            s.shape().clone()
        })
        .collect();
    let shown: Vec<(&str, &str)> = shapes.iter().map(|s| (s.name(), &*s.fields()[0])).collect();
    assert_eq!(
        shown,
        [("a::P", "x"), ("a::Q", "x"), ("a::P", "y"), ("a::P", "x")]
    );
    assert!(Shared::ptr_eq(&shapes[0], &shapes[3]));
}

#[test]
fn a_function_value_without_a_name_is_found_wherever_it_is_nested() {
    let function = || {
        Value::Fn(Shared::new(FnValue {
            f: 0,
            captures: Box::new([]),
        }))
    };
    let capturing = |v: Value| {
        Value::Fn(Shared::new(FnValue {
            f: 1,
            captures: Box::new([v]),
        }))
    };
    let label = || Value::Label(LabelId(0));
    type Around = (&'static str, Box<dyn Fn(Value) -> Value>);
    let around: Vec<Around> = vec![
        ("itself", Box::new(|v| v)),
        ("Some", Box::new(Value::some)),
        ("Ok", Box::new(Value::ok)),
        ("Err", Box::new(Value::err)),
        (
            "list",
            Box::new(|v| Value::List(vec![Value::Int(1), v].into())),
        ),
        ("tuple", Box::new(|v| Value::tuple(vec![Value::Int(1), v]))),
        (
            "map value",
            Box::new(|v| Value::Map(MapData::from_pairs(vec![(Value::Int(1), v)]))),
        ),
        (
            "struct",
            Box::new(|v| Value::Struct(Shared::new(StructValue::from_pairs("a::P", [("x", v)])))),
        ),
        (
            "enum",
            Box::new(|v| Value::Enum(Shared::new(EnumValue::new("a::E", "V", vec![v])))),
        ),
        ("captured", Box::new(capturing)),
    ];
    // `fn` 1 (the one that captures) always has a name
    let all = |c: Code<u32>| Some(format!("{}", matches!(c, Code::Fn(_))));
    let no_fn_0 = |c: Code<u32>| match c {
        Code::Fn(0) => None,
        _ => Some(String::new()),
    };
    let no_label = |c: Code<u32>| match c {
        Code::Label(_) => None,
        Code::Fn(_) => Some(String::new()),
    };
    for (place, wrap) in &around {
        for inner in [function, label] {
            assert!(nameable(&wrap(inner()), &all), "{place}");
        }
        assert!(!nameable(&wrap(function()), &no_fn_0), "{place}");
        assert!(nameable(&wrap(label()), &no_fn_0), "{place}");
        assert!(!nameable(&wrap(label()), &no_label), "{place}");
        assert!(nameable(&wrap(function()), &no_label), "{place}");
        let only_1 = |c: Code<u32>| matches!(c, Code::Fn(1)).then(String::new);
        assert!(nameable(&wrap(Value::Int(1)), &only_1), "{place}");
    }
}
