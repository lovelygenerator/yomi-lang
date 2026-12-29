//! The package `store`: the commands scripts call.

use yomi_core::{
    CommandError, Constraint, Ctx, FromValue, IntoValue, Package, PackageReg, Ty, TypeArgProblem,
    Value, YomiType,
};

use crate::schema::RowTypeProblem;
use crate::types::{
    Assign, AssignOp, Cell, Cmp, Error, ErrorKind, Filter, FilterOp, Order, Table, Write, WriteOp,
};

/// The package `store` (`use store`). Its stop commands are answered by [`crate::StoreHost`].
pub struct StorePackage;

impl Package for StorePackage {
    const NAME: &'static str = "store";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty_with_params::<Table>(&["T"])
            .check_type_args(row_type);
        reg.ty::<Cell>();
        reg.ty::<Cmp>();
        reg.ty::<FilterOp>();
        reg.ty::<Filter>();
        reg.ty::<Order>();
        reg.ty::<AssignOp>();
        reg.ty::<Assign>();
        reg.ty::<WriteOp>();
        reg.ty::<Write>();
        reg.ty::<ErrorKind>();
        reg.ty::<Error>();
        register_filters(reg);
        register_writes(reg);
        register_stops(reg);
    }
}

/// The check of `store::Table<T>`: `T` can be the rows of a table.
fn row_type(types: &[yomi_core::TypeDecl], args: &[Ty]) -> Option<TypeArgProblem> {
    let Some(Ty::Struct(name, type_args)) = args.first() else {
        return Some(TypeArgProblem::NotStruct);
    };
    if !type_args.is_empty() {
        return Some(TypeArgProblem::Generic);
    }
    Some(match crate::schema::row_type_problem(types, name)? {
        RowTypeProblem::NotFound | RowTypeProblem::NotStruct => TypeArgProblem::NotStruct,
        RowTypeProblem::Generic => TypeArgProblem::Generic,
        RowTypeProblem::NoId => TypeArgProblem::MissingField("id: int".to_string()),
    })
}

fn t() -> Ty {
    Ty::Param("T".into())
}

fn u() -> Ty {
    Ty::Param("U".into())
}

/// `store::Table<T>`, the table of the rows `T`.
fn rows() -> Ty {
    table_of(t())
}

/// `store::Table<row>`.
pub(crate) fn table_of(row: Ty) -> Ty {
    match Table::ty() {
        Ty::Struct(name, _) => Ty::Struct(name, vec![row].into()),
        other => other,
    }
}

fn register_filters(reg: &mut PackageReg<'_, StorePackage>) {
    reg.query("store::all", |_: &Ctx<StorePackage>| Filter::all());
    for (name, cmp) in [
        ("store::eq", Cmp::Eq),
        ("store::ne", Cmp::Ne),
        ("store::lt", Cmp::Lt),
        ("store::le", Cmp::Le),
        ("store::gt", Cmp::Gt),
        ("store::ge", Cmp::Ge),
    ] {
        reg.query_generic(
            name,
            Some(Constraint::Serializable),
            (vec![Ty::Str, t()], Filter::ty()),
            move |_: &Ctx<StorePackage>, _, args| {
                let field = field_arg(&args[0])?;
                let cell = cell_of(&args[1])?;
                Ok(Filter::op(FilterOp::Cmp(field, cmp, cell)).into_value())
            },
        )
        .param_names(&["field", "value"]);
    }
    reg.query(
        "store::is_none",
        |_: &Ctx<StorePackage>, field: String| -> Result<Filter, CommandError> {
            Ok(Filter::op(FilterOp::IsNull(checked_name(field)?)))
        },
    )
    .param_names(&["field"]);
    reg.query_generic(
        "store::one_of",
        Some(Constraint::Serializable),
        (vec![Ty::Str, Ty::list(t())], Filter::ty()),
        |_: &Ctx<StorePackage>, _, args| {
            let field = field_arg(&args[0])?;
            let Value::List(items) = &args[1] else {
                return Err(not_a_cell(&args[1]));
            };
            let cells = items
                .iter()
                .map(|v| cell_of(&v))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Filter::op(FilterOp::OneOf(field, cells)).into_value())
        },
    )
    .param_names(&["field", "values"]);
    reg.query(
        "store::contains",
        |_: &Ctx<StorePackage>, field: String, part: String| -> Result<Filter, CommandError> {
            Ok(Filter::op(FilterOp::Contains(checked_name(field)?, part)))
        },
    )
    .param_names(&["field", "part"]);
    reg.query(
        "store::and",
        |_: &Ctx<StorePackage>, filters: Vec<Filter>| Filter::join(filters, true),
    )
    .param_names(&["filters"]);
    reg.query(
        "store::or",
        |_: &Ctx<StorePackage>, filters: Vec<Filter>| Filter::join(filters, false),
    )
    .param_names(&["filters"]);
    reg.query("store::not", |_: &Ctx<StorePackage>, filter: Filter| {
        filter.negate()
    })
    .param_names(&["filter"]);
    reg.query_generic(
        "store::set",
        Some(Constraint::Serializable),
        (vec![Ty::Str, t()], Assign::ty()),
        |_: &Ctx<StorePackage>, _, args| {
            let field = field_arg(&args[0])?;
            let cell = cell_of(&args[1])?;
            Ok(Assign::new(AssignOp::Set(field, cell)).into_value())
        },
    )
    .param_names(&["field", "value"]);
    reg.query_generic(
        "store::add",
        Some(Constraint::Ord),
        (vec![Ty::Str, t()], Assign::ty()),
        |_: &Ctx<StorePackage>, _, args| {
            let field = field_arg(&args[0])?;
            let cell = match &args[1] {
                Value::Int(n) => Cell::Int(*n),
                Value::Float(x) => Cell::Float(*x),
                other => {
                    return Err(CommandError::with_code(
                        "store.not_a_number",
                        [("type", other.ty().name().into())],
                    ));
                }
            };
            Ok(Assign::new(AssignOp::Add(field, cell)).into_value())
        },
    )
    .param_names(&["field", "delta"]);
    for (name, desc) in [("store::asc", false), ("store::desc", true)] {
        reg.query(
            name,
            move |_: &Ctx<StorePackage>, field: String| -> Result<Order, CommandError> {
                Ok(Order::new(checked_name(field)?, desc))
            },
        )
        .param_names(&["field"]);
    }
}

fn register_writes(reg: &mut PackageReg<'_, StorePackage>) {
    for (name, kind) in [
        ("store::insert_op", 0),
        ("store::update_op", 1),
        ("store::upsert_op", 2),
    ] {
        reg.query_generic(
            name,
            Some(Constraint::Serializable),
            (vec![rows(), t()], Write::ty()),
            move |_: &Ctx<StorePackage>, ty, args| {
                let table = table_arg(&args[0])?;
                let record = crate::convert::to_record(&args[1], ty).map_err(|_| {
                    CommandError::with_code("store.no_id", [("type", ty.ty().name().into())])
                })?;
                let op = match kind {
                    0 => WriteOp::Insert(table, record),
                    1 => WriteOp::Update(table, record),
                    _ => WriteOp::Upsert(table, record),
                };
                Ok(Write::new(op).into_value())
            },
        )
        .param_names(&["table", "value"]);
    }
    reg.query_generic(
        "store::delete_op",
        Some(Constraint::Serializable),
        (vec![rows(), Ty::Int], Write::ty()),
        |_: &Ctx<StorePackage>, _, args| {
            let Value::Int(id) = args[1] else {
                return Err(not_a_cell(&args[1]));
            };
            Ok(Write::new(WriteOp::Delete(table_arg(&args[0])?, id)).into_value())
        },
    )
    .param_names(&["table", "id"]);
    reg.query_generic(
        "store::delete_where_op",
        Some(Constraint::Serializable),
        (vec![rows(), Filter::ty()], Write::ty()),
        |_: &Ctx<StorePackage>, _, args| {
            let filter = Filter::from_value(&args[1]).ok_or_else(|| not_a_cell(&args[1]))?;
            Ok(Write::new(WriteOp::DeleteWhere(table_arg(&args[0])?, filter)).into_value())
        },
    )
    .param_names(&["table", "filter"]);
    reg.query_generic(
        "store::update_where_op",
        Some(Constraint::Serializable),
        (
            vec![rows(), Filter::ty(), Ty::list(Assign::ty())],
            Write::ty(),
        ),
        |_: &Ctx<StorePackage>, _, args| {
            let filter = Filter::from_value(&args[1]).ok_or_else(|| not_a_cell(&args[1]))?;
            let assigns =
                Vec::<Assign>::from_value(&args[2]).ok_or_else(|| not_a_cell(&args[2]))?;
            Ok(
                Write::new(WriteOp::UpdateWhere(table_arg(&args[0])?, filter, assigns))
                    .into_value(),
            )
        },
    )
    .param_names(&["table", "filter", "assigns"]);
}

fn register_stops(reg: &mut PackageReg<'_, StorePackage>) {
    let result = |ok: Ty| Ty::result(ok, Error::ty());
    let rows_stop = |reg: &mut PackageReg<'_, StorePackage>, name: &str, args: Vec<Ty>, ret: Ty| {
        let mut all = vec![rows()];
        all.extend(args);
        reg.stop_generic(name, Some(Constraint::Serializable), (all, ret));
    };
    rows_stop(reg, "store::get", vec![Ty::Int], Ty::option(t()));
    reg.param_names(&["table", "id"]);
    rows_stop(
        reg,
        "store::find",
        vec![
            Filter::ty(),
            Ty::list(Order::ty()),
            Ty::option(Ty::Int),
            Ty::Int,
        ],
        Ty::list(t()),
    );
    reg.param_names(&["table", "filter", "order", "limit", "offset"])
        .defaults(&[
            ("filter", Filter::all().into_value()),
            ("order", Vec::<Order>::new().into_value()),
            ("limit", Value::none()),
            ("offset", Value::Int(0)),
        ]);
    rows_stop(reg, "store::count", vec![Filter::ty()], Ty::Int);
    reg.param_names(&["table", "filter"])
        .defaults(&[("filter", Filter::all().into_value())]);
    rows_stop(reg, "store::insert", vec![t()], result(Ty::Int));
    reg.param_names(&["table", "value"]);
    rows_stop(reg, "store::update", vec![t()], result(Ty::Bool));
    reg.param_names(&["table", "value"]);
    rows_stop(reg, "store::delete", vec![Ty::Int], result(Ty::Bool));
    reg.param_names(&["table", "id"]);
    rows_stop(
        reg,
        "store::delete_where",
        vec![Filter::ty()],
        result(Ty::Int),
    );
    reg.param_names(&["table", "filter"]);
    rows_stop(
        reg,
        "store::update_where",
        vec![Filter::ty(), Ty::list(Assign::ty())],
        result(Ty::Int),
    );
    reg.param_names(&["table", "filter", "assigns"]);
    rows_stop(reg, "store::upsert", vec![t()], result(Ty::Int));
    reg.param_names(&["table", "value"]);
    reg.stop::<(Vec<Write>,), Result<Vec<i64>, Error>>("store::apply")
        .param_names(&["writes"]);
    let all = || [("filter", Filter::all().into_value())];
    // The aggregates decide `T` for the column; the rows are `U`, only checked
    let column_args = || vec![table_of(u()), Ty::Str, Filter::ty()];
    reg.stop_generic("store::sum", Some(Constraint::Ord), (column_args(), t()))
        .param_names(&["table", "field", "filter"])
        .defaults(&all());
    for name in ["store::min", "store::max"] {
        reg.stop_generic(
            name,
            Some(Constraint::Ord),
            (column_args(), Ty::option(t())),
        )
        .param_names(&["table", "field", "filter"])
        .defaults(&all());
    }
    rows_stop(
        reg,
        "store::avg",
        vec![Ty::Str, Filter::ty()],
        Ty::option(Ty::Float),
    );
    reg.param_names(&["table", "field", "filter"])
        .defaults(&all());
    reg.stop_generic(
        "store::count_by",
        Some(Constraint::Key),
        (
            column_args(),
            Ty::list(Ty::Tuple(vec![t(), Ty::Int].into())),
        ),
    )
    .param_names(&["table", "field", "filter"])
    .defaults(&all());
}

/// Whether `name` can be a table or column name (`[A-Za-z_][A-Za-z0-9_]*`).
pub(crate) fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn invalid_name(name: &str) -> CommandError {
    CommandError::with_code("store.invalid_name", [("name", name.to_string().into())])
}

fn checked_name(name: String) -> Result<String, CommandError> {
    if is_name(&name) {
        Ok(name)
    } else {
        Err(invalid_name(&name))
    }
}

/// The name of the table of a `store::Table` argument.
pub(crate) fn table_arg(v: &Value) -> Result<String, CommandError> {
    let table = Table::from_value(v).ok_or_else(|| not_a_cell(v))?;
    checked_name(table.name().to_string())
}

fn field_arg(v: &Value) -> Result<String, CommandError> {
    match v {
        Value::Str(s) => checked_name(s.to_string()),
        other => Err(not_a_cell(other)),
    }
}

fn not_a_cell(v: &Value) -> CommandError {
    CommandError::with_code("store.not_a_cell", [("type", v.ty().name().into())])
}

/// The cell a condition compares with: numbers, `bool`, `str`, `Option` of them and variants without arguments.
fn cell_of(v: &Value) -> Result<Cell, CommandError> {
    crate::convert::scalar_cell(v).ok_or_else(|| not_a_cell(v))
}
