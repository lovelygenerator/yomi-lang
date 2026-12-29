//! The stable shape of `Value` and `Ty` seen from another crate (`spec/host/21-stability.md`, 21.4): they are read by
//! methods and made by associated functions, never through fields.

use yomi_core::{
    Identity, ListData, OptionValue, Shared, StrValue, StructShape, StructValue, Ty, Value,
};

fn kind(v: &Value) -> &'static str {
    // Another crate can match on the kind, and has to keep a `_` arm
    match v {
        Value::Int(_) => "int",
        Value::Str(_) => "str",
        Value::List(_) => "list",
        Value::Struct(_) => "struct",
        _ => "other",
    }
}

// @spec: stability-value.non-exhaustive
#[test]
fn values_and_types_are_matched_by_kind() {
    assert_eq!(kind(&Value::Int(1)), "int");
    assert_eq!(kind(&Value::Str("a".into())), "str");
    assert_eq!(kind(&Value::Bool(true)), "other");
    let ty = Ty::List(Shared::new(Ty::Int));
    let elem = match &ty {
        Ty::List(elem) => Some(&**elem),
        _ => None,
    };
    assert_eq!(elem, Some(&Ty::Int));
}

// @spec: stability-value.accessors
#[test]
fn a_value_is_read_by_the_accessor_of_its_kind_and_others_return_none() {
    let n = Value::Int(3);
    assert_eq!(n.as_int(), Some(3));
    assert_eq!(n.as_float(), None);
    assert_eq!(n.as_str(), None);
    assert!(n.as_list().is_none());
    assert!(n.as_option().is_none());

    let s = Value::Str("やあ".into());
    assert_eq!(s.as_str(), Some("やあ"));
    assert_eq!(s.as_int(), None);
    assert_eq!(Value::Float(1.5).as_float(), Some(1.5));
    assert_eq!(Value::Bool(true).as_bool(), Some(true));
    assert_eq!(Value::Bool(true).as_char(), None);
}

// @spec: stability-value.private-fields stability-value.constructors
#[test]
fn values_are_made_by_associated_functions_and_read_by_methods() {
    let some = Value::some(Value::Int(2));
    assert_eq!(some.as_option().and_then(|o| o.get()), Some(&Value::Int(2)));
    assert!(Value::none().as_option().is_some_and(|o| o.is_none()));

    let pair = Value::tuple(vec![Value::Int(1), Value::Bool(false)]);
    assert!(pair.as_tuple().is_some());
    assert!(pair.as_struct().is_none());

    let shape = StructShape::new("Item", ["name", "count"]);
    let item = StructValue::new(shape, vec![Value::Str("薬草".into()), Value::Int(3)]);
    assert_eq!(item.get("count"), Some(&Value::Int(3)));
    assert_eq!(item.get("price"), None);

    let who = Identity::new("hero", "勇者");
    assert_eq!(who.id(), "hero");
    assert_eq!(who.name(), "勇者");
}

// @spec: stability-value.shared
#[test]
fn shared_contents_are_made_by_new_or_from_and_read_through_deref() {
    let a: Shared<Ty> = Shared::new(Ty::Int);
    let b: Shared<Ty> = Ty::Int.into();
    assert_eq!(*a, Ty::Int);
    assert_eq!(a, b);
    let name: Shared<str> = "Item".into();
    assert_eq!(name.len(), 4);
    assert_eq!(
        Ty::Struct(name, Shared::default()),
        Ty::Struct("Item".into(), Shared::default())
    );
}

// @spec: stability-value.list-data
#[test]
fn list_data_returns_its_elements_by_value() {
    let xs = ListData::from(vec![Value::Int(1), Value::Int(2), Value::Int(3)]);
    assert_eq!(xs.len(), 3);
    assert!(!xs.is_empty());
    let second: Option<Value> = xs.get(1);
    assert_eq!(second, Some(Value::Int(2)));
    assert_eq!(xs.get(3), None);
    let back: Vec<Value> = xs.iter().rev().collect();
    assert_eq!(back, vec![Value::Int(3), Value::Int(2), Value::Int(1)]);
    assert_eq!(
        xs.into_vec(),
        vec![Value::Int(1), Value::Int(2), Value::Int(3)]
    );
    assert!(ListData::new().is_empty());
}

// @spec: stability-value.core-types
#[test]
fn variants_hold_types_of_this_crate() {
    // The type annotations are the check: a variant holding `Arc`, `Box` or a standard `Option` would not compile
    let some = Value::some(Value::Int(1));
    if let Value::Option(o) = &some {
        let o: &OptionValue = o;
        assert!(o.is_some());
    }
    let text = Value::Str("a".into());
    if let Value::Str(s) = &text {
        let s: &StrValue = s;
        assert_eq!(s.as_str(), "a");
    }
    let list = Value::List(ListData::new());
    if let Value::List(xs) = &list {
        let xs: &ListData = xs;
        assert!(xs.is_empty());
    }
    let pair = Value::tuple(vec![Value::Int(1), Value::Int(2)]);
    if let Value::Tuple(t) = &pair {
        let t: &Shared<StructValue> = t;
        assert_eq!(t.values().len(), 2);
    }
    let ty = Ty::Option(Shared::new(Ty::Int));
    if let Ty::Option(inner) = &ty {
        let inner: &Shared<Ty> = inner;
        assert_eq!(**inner, Ty::Int);
    }
}
