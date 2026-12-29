//! Save, load and rollback

use super::*;

#[test]
fn saved_map_with_duplicate_keys_is_rejected_as_broken() {
    use crate::vm::save::{SavedNode, SavedValue};
    // Two pairs: key 1 with value "a", and key 1 with value "b"
    let dup = SavedValue(vec![
        SavedNode::Int(1),
        SavedNode::Str(Arc::new("a".into())),
        SavedNode::Int(1),
        SavedNode::Str(Arc::new("b".into())),
        SavedNode::Map(2),
    ]);
    assert!(dup.decode().is_none());
    let ok = SavedValue(vec![
        SavedNode::Int(1),
        SavedNode::Str(Arc::new("a".into())),
        SavedNode::Int(2),
        SavedNode::Str(Arc::new("b".into())),
        SavedNode::Map(2),
    ]);
    assert_eq!(ok.decode().unwrap().to_text(), "map { 1: a, 2: b }");
    // Not enough children
    assert!(
        SavedValue(vec![SavedNode::Int(1), SavedNode::Map(1)])
            .decode()
            .is_none()
    );
    assert!(
        SavedValue(vec![SavedNode::Map(u32::MAX)])
            .decode()
            .is_none()
    );
}

#[test]
fn saves_with_too_deep_maps_are_rejected_and_up_to_limit_restore() {
    use crate::vm::save::{SavedNode, SavedValue};
    let nest = |depth: usize| {
        let mut nodes = vec![SavedNode::Int(0)];
        for _ in 0..depth {
            // Key 0 with value = the previous value
            nodes.insert(nodes.len() - 1, SavedNode::Int(0));
            nodes.push(SavedNode::Map(1));
        }
        SavedValue(nodes)
    };
    assert!(nest(60).decode().is_some());
    assert!(nest(100).decode().is_none());
}

#[test]
fn saved_values_share_names_and_strings_with_the_values() {
    use crate::value::{EnumValue, StructShape, StructValue};
    use crate::vm::save::{SavedNode, SavedValue};
    let shape = StructShape::new("a::P", ["x", "tag"]);
    let s = Value::Str("長い文字列".into());
    let p = |n: i64| {
        Value::Struct(Shared::new(StructValue::new(
            shape.clone(),
            vec![Value::Int(n), s.clone()],
        )))
    };
    let e = Value::Enum(Shared::new(EnumValue::named(
        "a::E",
        "N",
        [("v", Value::Int(1))],
    )));
    let v = Value::List(vec![p(1), p(2), e.clone()].into());
    let saved = SavedValue::from_value(&v);
    // Writing copies neither the names nor the string
    let Value::Str(text) = &s else { unreachable!() };
    for node in &saved.0 {
        match node {
            SavedNode::Struct { ty, names } => {
                assert!(Shared::ptr_eq(ty, shape.shared_name()));
                assert!(Shared::ptr_eq(names, shape.shared_fields()));
            }
            SavedNode::Str(t) => assert!(Arc::ptr_eq(t, text.shared())),
            SavedNode::EnumNamed { ty, variant, names } => {
                let Value::Enum(ev) = &e else { unreachable!() };
                assert!(Shared::ptr_eq(ty, ev.ty_arc()));
                assert!(Shared::ptr_eq(variant, ev.variant_arc()));
                assert!(Shared::ptr_eq(names, ev.shared_names().unwrap()));
            }
            _ => {}
        }
    }
    // Reading gives the same value, and the values of one type share one shape with the save
    let back = saved.decode().unwrap();
    assert_eq!(back, v);
    let Value::List(items) = &back else {
        unreachable!()
    };
    let (Value::Struct(a), Value::Struct(b)) = (&items.as_slice()[0], &items.as_slice()[1]) else {
        unreachable!()
    };
    assert!(Shared::ptr_eq(a.shape(), b.shape()));
    let SavedNode::Struct { names, .. } = &saved.0[2] else {
        unreachable!()
    };
    assert!(Shared::ptr_eq(a.shape().shared_fields(), names));
}
