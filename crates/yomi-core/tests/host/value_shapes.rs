//! The shapes of `struct`, `enum`, `Option` and `Result` values the host makes and reads
//! (`spec/host/02-registry.md`, 2.5).

use yomi_core::{EnumValue, MapData, Shared, StructShape, StructValue, Value};

fn bomb(shape: &Shared<StructShape>, fuse: i64) -> StructValue {
    StructValue::new(
        shape.clone(),
        vec![Value::some(Value::Int(fuse)), Value::Bool(false)],
    )
}

// @spec: host-value.struct-shape host-value.struct-value host-value.equality host-value.size
#[test]
fn a_struct_value_is_a_shape_and_its_values() {
    let shape = StructShape::new("game::Bomb", ["fuse", "exploded"]);
    assert_eq!(shape.name(), "game::Bomb");
    let names: Vec<&str> = shape.fields().iter().map(|f| &**f).collect();
    assert_eq!(names, ["fuse", "exploded"]);
    assert_eq!(
        (shape.index_of("exploded"), shape.index_of("x")),
        (Some(1), None)
    );

    let mut a = bomb(&shape, 3);
    assert_eq!(a.ty(), "game::Bomb");
    assert!(Shared::ptr_eq(a.shape(), &shape));
    assert_eq!(a.get("exploded"), Some(&Value::Bool(false)));
    assert_eq!(a.get("x"), None);
    assert_eq!(a.values().len(), 2);
    let fields: Vec<&str> = a.fields().map(|(n, _)| n).collect();
    assert_eq!(fields, ["fuse", "exploded"]);

    // A value made without the shape equals one made with it
    let b = StructValue::from_pairs(
        "game::Bomb",
        [
            ("fuse", Value::some(Value::Int(3))),
            ("exploded", Value::Bool(false)),
        ],
    );
    assert_eq!(a, b);
    assert_ne!(a, bomb(&shape, 4));
    assert_ne!(
        a,
        StructValue::from_pairs(
            "game::Mine",
            [
                ("fuse", Value::some(Value::Int(3))),
                ("exploded", Value::Bool(false)),
            ],
        )
    );

    // 24 and the fields: `Some(3)` is 16, a `bool` 8; a string in place of the `bool` is 24 and its bytes
    let size = |s: &StructValue| Value::Struct(Shared::new(s.clone())).approx_bytes();
    assert_eq!(size(&a), 24 + 16 + 8);
    let old = a.set(1, Value::Str("どかん".into()));
    assert_eq!(old, Value::Bool(false));
    assert_eq!(size(&a), 24 + 16 + (24 + 9));
    assert_eq!(a.into_values().len(), 2);
}

// @spec: host-value.struct-value
#[test]
#[should_panic]
fn a_struct_value_needs_a_value_for_every_field() {
    let shape = StructShape::new("game::Bomb", ["fuse", "exploded"]);
    let _ = StructValue::new(shape, vec![Value::Int(1)]);
}

// @spec: host-value.enum-value host-value.equality host-value.size
#[test]
fn an_enum_value_is_a_type_a_variant_and_its_arguments() {
    let item = EnumValue::new("game::Cell", "Item", vec![Value::Int(2)]);
    assert_eq!((item.ty(), item.variant()), ("game::Cell", "Item"));
    assert_eq!(item.args(), [Value::Int(2)]);
    assert_eq!(
        item,
        EnumValue::new("game::Cell", "Item", vec![Value::Int(2)])
    );
    assert_ne!(
        item,
        EnumValue::new("game::Cell", "Wall", vec![Value::Int(2)])
    );
    assert_ne!(
        item,
        EnumValue::new("game::Tile", "Item", vec![Value::Int(2)])
    );
    assert_eq!(
        Value::Enum(Shared::new(item.clone())).approx_bytes(),
        24 + 8
    );
    assert_eq!(item.into_args(), [Value::Int(2)]);
}

// @spec: host-value.option-result
#[test]
fn option_and_result_values_are_made_and_read_by_their_own_shapes() {
    let some = Value::some(Value::Int(1));
    assert_eq!(some, Value::option(Some(Value::Int(1))));
    assert_eq!(Value::none(), Value::option(None));
    assert_eq!(some.as_option().unwrap().get(), Some(&Value::Int(1)));
    assert_eq!(Value::none().as_option().unwrap().get(), None);
    assert!(Value::Int(1).as_option().is_none());
    let Value::Option(inner) = some.clone() else {
        panic!("{some:?}")
    };
    assert_eq!(inner.into_option(), Some(Value::Int(1)));

    let ok = Value::ok(Value::Int(1));
    let err = Value::err(Value::Str("だめ".into()));
    assert_eq!(ok, Value::result(Ok(Value::Int(1))));
    assert_eq!(err, Value::result(Err(Value::Str("だめ".into()))));
    assert_eq!(ok.as_result().unwrap().get(), Ok(&Value::Int(1)));
    assert_eq!(
        err.as_result().unwrap().get(),
        Err(&Value::Str("だめ".into()))
    );
    let Value::Result(inner) = err else { panic!() };
    assert_eq!(inner.into_result(), Err(Value::Str("だめ".into())));
}

// @spec: host-value.display host-value.display-shapes
#[test]
fn values_are_written_as_scripts_write_them() {
    let shape = StructShape::new("game::Bomb", ["fuse", "exploded"]);
    let st = Value::Struct(Shared::new(bomb(&shape, 3)));
    assert_eq!(st.to_text(), "Bomb { fuse: Some(3), exploded: false }");
    assert_eq!(st.to_string(), st.to_text());
    let en = |variant: &str, args: Vec<Value>| {
        Value::Enum(Shared::new(EnumValue::new("game::Cell", variant, args))).to_text()
    };
    assert_eq!(en("Wall", vec![]), "Cell::Wall");
    assert_eq!(en("Item", vec![Value::Int(2)]), "Cell::Item(2)");
    let named = EnumValue::named("game::Msg", "Move", [("x", Value::Int(1))]);
    assert_eq!(
        Value::Enum(Shared::new(named)).to_text(),
        "Msg::Move { x: 1 }"
    );
    let map = Value::Map(MapData::from_pairs(vec![
        (Value::Str("b".into()), Value::Int(1)),
        (Value::Str("a".into()), Value::Int(2)),
    ]));
    assert_eq!(map.to_text(), "map { b: 1, a: 2 }");
    assert_eq!(Value::Map(MapData::from_pairs(vec![])).to_text(), "map {}");
    assert_eq!(
        Value::tuple(vec![Value::Int(1), Value::Int(2)]).to_text(),
        "(1, 2)"
    );
    assert_eq!(Value::Unit.to_text(), "()");
    // `to_repl_text` quotes strings, so that their ends are seen
    let word = Value::Str("a, b".into());
    assert_eq!(word.to_text(), "a, b");
    assert_eq!(word.to_repl_text(), "\"a, b\"");
    assert_eq!(Value::some(word).to_repl_text(), "Some(\"a, b\")");
}
