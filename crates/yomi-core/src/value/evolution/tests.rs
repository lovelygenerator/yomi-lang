//! Old names and default values of a declaration: which ones a declaration may carry, and that they are part of comparing
//! declarations.

use super::*;
use crate::value::{Ty, VariantDecl};

fn point() -> TypeDecl {
    TypeDecl::new(
        "a::Point",
        Vec::new(),
        TypeKind::Struct {
            fields: vec![("x".into(), Ty::Int), ("y".into(), Ty::Int)],
        },
    )
}

/// `enum Shape { Dot, Circle { r: int }, Box { w: int } }`
fn shape() -> TypeDecl {
    TypeDecl::new(
        "a::Shape",
        Vec::new(),
        TypeKind::Enum {
            variants: vec![
                VariantDecl::positional("Dot", Vec::new()),
                VariantDecl::named("Circle", vec![("r".into(), Ty::Int)]),
                VariantDecl::named("Box", vec![("w".into(), Ty::Int)]),
            ],
        },
    )
}

fn with_default(mut decl: TypeDecl, m: Member) -> TypeDecl {
    decl.set_default(m, Value::Int(0));
    decl
}

fn with_member_alias(mut decl: TypeDecl, m: Member, old: &str) -> TypeDecl {
    decl.evolution.member_aliases.push((m, old.into()));
    decl
}

fn field_of(variant: &str, field: &str) -> Member {
    Member::VariantField(variant.into(), field.into())
}

#[test]
fn old_names_and_defaults_must_name_members_that_exist() {
    assert!(point().evolution_valid());
    assert!(point().with_field_alias("x", "left").evolution_valid());
    assert!(!point().with_field_alias("z", "left").evolution_valid());
    assert!(
        point()
            .with_field_default("y", Value::Int(0))
            .evolution_valid()
    );
    assert!(
        !point()
            .with_field_default("z", Value::Int(0))
            .evolution_valid()
    );
    // A variant is not a field
    assert!(!point().with_variant_alias("x", "left").evolution_valid());

    assert!(shape().with_variant_alias("Dot", "Point").evolution_valid());
    assert!(
        !shape()
            .with_variant_alias("Line", "Point")
            .evolution_valid()
    );
    assert!(!shape().with_field_alias("r", "radius").evolution_valid());
    // A field of a variant is looked for in that variant only
    assert!(with_default(shape(), field_of("Circle", "r")).evolution_valid());
    assert!(with_default(shape(), field_of("Box", "w")).evolution_valid());
    assert!(!with_default(shape(), field_of("Circle", "w")).evolution_valid());
    assert!(!with_default(shape(), field_of("Dot", "r")).evolution_valid());
    assert!(!with_default(shape(), field_of("Line", "r")).evolution_valid());
    assert!(with_member_alias(shape(), field_of("Circle", "r"), "radius").evolution_valid());
    assert!(!with_member_alias(shape(), field_of("Circle", "w"), "radius").evolution_valid());
}

#[test]
fn an_old_name_must_not_be_a_current_name() {
    assert!(!point().with_field_alias("x", "y").evolution_valid());
    assert!(!point().with_field_alias("x", "x").evolution_valid());
    assert!(
        !shape()
            .with_variant_alias("Dot", "Circle")
            .evolution_valid()
    );
    assert!(!point().with_alias("a::Point").evolution_valid());
    assert!(point().with_alias("a::Pos").evolution_valid());
    // The fields of the other variants are other names
    assert!(with_member_alias(shape(), field_of("Circle", "r"), "w").evolution_valid());
    assert!(!with_member_alias(shape(), field_of("Circle", "r"), "r").evolution_valid());
}

#[test]
fn declarations_that_differ_in_a_default_value_are_different() {
    let zero = point().with_field_default("x", Value::Int(0));
    assert_eq!(zero, point().with_field_default("x", Value::Int(0)));
    assert_ne!(zero, point().with_field_default("x", Value::Int(1)));
    assert_ne!(zero, point());
    // Setting it again replaces the value
    let again = zero.clone().with_field_default("x", Value::Int(1));
    assert_eq!(again.field_default("x"), Some(&Value::Int(1)));
    assert_eq!(again, point().with_field_default("x", Value::Int(1)));
}
