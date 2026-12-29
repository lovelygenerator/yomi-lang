//! Generating the code that `#[derive(YomiType)]` emits (as strings; independent of `proc_macro`).

use crate::parse::{Default, Item, ItemKind};

/// The path that refers to the `yomi-core` crate in the generated code.
const Y: &str = "::yomi_core";

/// Makes the source of the implementations of `YomiType`, `YomiDecl`, `IntoValue` and `FromValue` from the parsed type.
pub fn generate(item: &Item) -> String {
    let (name, full) = (&item.rust_name, &item.full_name);
    let full_lit = format!("{full:?}");
    let ty_ctor = match item.kind {
        ItemKind::Struct(_) => "Struct",
        ItemKind::Enum(_) => "Enum",
    };
    let mut out = String::new();
    out.push_str(&format!(
        "impl {Y}::YomiType for {name} {{ fn ty() -> {Y}::Ty {{ {Y}::Ty::{ty_ctor}({Y}::Shared::from({full_lit}), ::core::default::Default::default()) }} }}\n"
    ));
    let (decl_kind, into_body, from_body) = match &item.kind {
        ItemKind::Struct(fields) => {
            let decl_fields: Vec<String> = fields
                .iter()
                .map(|f| {
                    format!(
                        "({Y}::Shared::from({:?}), <{} as {Y}::YomiType>::ty())",
                        f.name, f.ty
                    )
                })
                .collect();
            let into_fields: Vec<String> = fields
                .iter()
                .map(|f| format!("{Y}::IntoValue::into_value(self.{})", f.rust))
                .collect();
            let field_names: Vec<String> = fields.iter().map(|f| format!("{:?}", f.name)).collect();
            let from_fields: Vec<String> = fields
                .iter()
                .map(|f| {
                    format!(
                        "{}: {Y}::FromValue::from_value(st.get({:?})?)?",
                        f.rust, f.name
                    )
                })
                .collect();
            (
                format!(
                    "{Y}::TypeKind::Struct {{ fields: {Y}::__private::vec![{}] }}",
                    decl_fields.join(", ")
                ),
                format!(
                    "static SHAPE: {Y}::__private::OnceShared<{Y}::Shared<{Y}::StructShape>> = {Y}::__private::OnceShared::new(); \
                     let shape = SHAPE.get(|| {Y}::StructShape::new({full_lit}, <[&str; {}]>::from([{}]))); \
                     {Y}::Value::Struct({Y}::Shared::new({Y}::StructValue::new(shape, {Y}::__private::vec![{}])))",
                    field_names.len(),
                    field_names.join(", "),
                    into_fields.join(", ")
                ),
                format!(
                    "match v {{ {Y}::Value::Struct(st) if st.ty() == {full_lit} => ::core::option::Option::Some(Self {{ {} }}), _ => ::core::option::Option::None }}",
                    from_fields.join(", ")
                ),
            )
        }
        ItemKind::Enum(variants) => {
            let decl_variants: Vec<String> = variants
                .iter()
                .map(|var| {
                    let (v, args) = (&var.name, &var.args);
                    let tys: Vec<String> = args
                        .iter()
                        .map(|t| format!("<{t} as {Y}::YomiType>::ty()"))
                        .collect();
                    format!(
                        "{Y}::VariantDecl::positional({v:?}, {Y}::__private::vec![{}])",
                        tys.join(", ")
                    )
                })
                .collect();
            let into_arms: Vec<String> = variants
                .iter()
                .enumerate()
                .map(|(vi, var)| {
                    let (r, args) = (&var.rust, &var.args);
                    let binds: Vec<String> = (0..args.len()).map(|i| format!("a{i}")).collect();
                    let pat = if args.is_empty() {
                        format!("Self::{r}")
                    } else {
                        format!("Self::{r}({})", binds.join(", "))
                    };
                    let vals: Vec<String> = binds
                        .iter()
                        .map(|b| format!("{Y}::IntoValue::into_value({b})"))
                        .collect();
                    format!(
                        "{pat} => {Y}::Value::Enum({Y}::Shared::new({Y}::EnumValue::new({Y}::Shared::clone(&names.0), {Y}::Shared::clone(&names.1[{vi}]), {Y}::__private::vec![{}])))",
                        vals.join(", ")
                    )
                })
                .collect();
            let from_arms: Vec<String> = variants
                .iter()
                .map(|var| {
                    let (r, v, args) = (&var.rust, &var.name, &var.args);
                    if args.is_empty() {
                        format!(
                            "{v:?} if args.is_empty() => ::core::option::Option::Some(Self::{r})"
                        )
                    } else {
                        let vals: Vec<String> = (0..args.len())
                            .map(|i| format!("{Y}::FromValue::from_value(&args[{i}])?"))
                            .collect();
                        format!(
                            "{v:?} if args.len() == {} => ::core::option::Option::Some(Self::{r}({}))",
                            args.len(),
                            vals.join(", ")
                        )
                    }
                })
                .collect();
            (
                format!(
                    "{Y}::TypeKind::Enum {{ variants: {Y}::__private::vec![{}] }}",
                    decl_variants.join(", ")
                ),
                if variants.is_empty() {
                    "match self {}".to_string()
                } else {
                    format!(
                        "static NAMES: {Y}::__private::OnceShared<({Y}::Shared<str>, [{Y}::Shared<str>; {n}])> = {Y}::__private::OnceShared::new(); \
                     let names = NAMES.get(|| ({Y}::Shared::from({full_lit}), [{}])); \
                     match self {{ {} }}",
                        variants
                            .iter()
                            .map(|v| format!("{Y}::Shared::from({:?})", v.name))
                            .collect::<Vec<_>>()
                            .join(", "),
                        into_arms.join(", "),
                        n = variants.len()
                    )
                },
                format!(
                    "match v {{ {Y}::Value::Enum(e) if e.ty() == {full_lit} => {{ let args = e.args(); match e.variant() {{ {}, _ => ::core::option::Option::None }} }}, _ => ::core::option::Option::None }}",
                    from_arms.join(", ")
                ),
            )
        }
    };
    let private: Vec<String> = match &item.kind {
        ItemKind::Struct(fields) => fields
            .iter()
            .filter(|f| f.private)
            .map(|f| format!("{:?}", f.name))
            .collect(),
        ItemKind::Enum(_) => Vec::new(),
    };
    let private_fn = if private.is_empty() {
        String::new()
    } else {
        format!(
            " fn private_fields() -> &'static [&'static str] {{ &[{}] }}",
            private.join(", ")
        )
    };
    let mut evolution = String::new();
    for a in &item.aliases {
        evolution.push_str(&format!(".with_alias({a:?})"));
    }
    match &item.kind {
        ItemKind::Struct(fields) => {
            for f in fields {
                for a in &f.aliases {
                    evolution.push_str(&format!(".with_field_alias({:?}, {a:?})", f.name));
                }
                let value = match &f.default {
                    Some(Default::Trait) => {
                        format!("<{} as ::core::default::Default>::default()", f.ty)
                    }
                    Some(Default::Path(p)) => format!("{p}()"),
                    None => continue,
                };
                evolution.push_str(&format!(
                    ".with_field_default({:?}, <{} as {Y}::IntoValue>::into_value({value}))",
                    f.name, f.ty
                ));
            }
        }
        ItemKind::Enum(variants) => {
            for v in variants {
                for a in &v.aliases {
                    evolution.push_str(&format!(".with_variant_alias({:?}, {a:?})", v.name));
                }
            }
        }
    }
    out.push_str(&format!(
        "impl {Y}::YomiDecl for {name} {{ fn decl() -> {Y}::TypeDecl {{ {Y}::TypeDecl::new({full_lit}, {Y}::__private::Vec::new(), {decl_kind}){evolution} }}{private_fn} }}\n"
    ));
    out.push_str(&format!(
        "impl {Y}::IntoValue for {name} {{ fn into_value(self) -> {Y}::Value {{ {into_body} }} }}\n"
    ));
    out.push_str(&format!(
        "impl {Y}::FromValue for {name} {{ fn from_value(v: &{Y}::Value) -> ::core::option::Option<Self> {{ {from_body} }} }}\n"
    ));
    out
}
