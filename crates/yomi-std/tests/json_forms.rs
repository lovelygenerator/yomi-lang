//! The JSON of `json::to_string` and of `Value::to_json` have the same form.

use yomi_core::{EnumValue, Fixed, MapData, StructValue, Value};

fn s(t: &str) -> Value {
    Value::Str(t.into())
}

fn enum_(variant: &str, args: Vec<Value>) -> Value {
    Value::Enum(yomi_core::Shared::new(EnumValue::new(
        "a::E", variant, args,
    )))
}

fn struct_(pairs: Vec<(&str, Value)>) -> Value {
    Value::Struct(yomi_core::Shared::new(StructValue::from_pairs(
        "a::S", pairs,
    )))
}

// @spec: pkg-json.to-string-form
#[test]
fn std_json_and_value_json_write_the_same_form() {
    let values = vec![
        Value::Unit,
        Value::Int(-3),
        Value::Float(1.5),
        Value::Fixed(Fixed::from_bits(-0x4000)),
        Value::none(),
        Value::some(Value::Int(1)),
        Value::ok(s("x")),
        Value::err(Value::Bool(false)),
        Value::tuple(vec![Value::Int(1), s("a")]),
        Value::Map(MapData::from_pairs(vec![
            (s("k"), Value::Int(1)),
            (s("j"), Value::Int(2)),
        ])),
        Value::Map(MapData::from_pairs(vec![(
            Value::Int(-3),
            Value::Bool(true),
        )])),
        enum_("U", vec![]),
        enum_("One", vec![Value::Int(1)]),
        enum_("Two", vec![Value::Int(1), s("b")]),
        Value::Enum(yomi_core::Shared::new(EnumValue::named(
            "a::E",
            "Rect",
            [("w", Value::Int(1)), ("h", Value::Int(2))],
        ))),
        struct_(vec![("0", Value::Int(1))]),
        struct_(vec![("0", Value::Int(1)), ("1", s("b"))]),
        struct_(vec![
            ("name", s("n")),
            ("tags", Value::List(vec![s("t")].into())),
        ]),
    ];
    for v in values {
        let a: serde_json::Value = serde_json::from_str(&yomi_std::json::to_string(&v)).unwrap();
        let b: serde_json::Value = serde_json::from_str(&v.to_json()).unwrap();
        assert_eq!(a, b, "{v:?}");
    }
}

#[test]
fn json_get_bool_float_and_raw_extract_values_and_handle_misses() {
    use yomi_core::{Registry, Source, Vm, VmConfig, Yield};

    let src = concat!(
        "use std::json\n",
        "label start {\n",
        "    let doc = r#\"{\"ok\": true, \"rate\": 2.5, \"nested\": {\"k\": 1}}\"#\n",
        "    let b = json::get_bool(doc, \"ok\")\n",
        "    let b_miss = json::get_bool(doc, \"rate\")\n",
        "    let f = json::get_float(doc, \"rate\")\n",
        "    let f_miss = json::get_float(doc, \"missing\")\n",
        "    let r = json::get_raw(doc, \"nested\")\n",
        "    let r_miss = json::get_raw(doc, \"none\")\n",
        "    @ui::show(\"${b}|${b_miss}|${f}|${f_miss}|${r}|${r_miss}\")\n",
        "}\n",
    );
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => {
                assert_eq!(
                    s.as_ref(),
                    "Some(true)|None|Some(2.5)|None|Some({\"k\":1})|None"
                );
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}
