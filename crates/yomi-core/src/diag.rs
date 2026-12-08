//! Diagnostics (errors and warnings). Only codes and arguments; no message text.

pub(crate) mod codes;
pub(crate) mod suggest;

/// Severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The script cannot run.
    Error,
    /// It can run, but there may be a mistake.
    Warning,
}

/// A diagnostic code. `as_str` is the stable English name.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagCode {
    /// An unexpected token. Argument `found`.
    UnexpectedToken,
    /// A string literal is not closed.
    UnterminatedString,
    /// An escape that cannot be used. Argument `found`.
    InvalidEscape,
    /// Cannot be read as a number. Argument `text`.
    InvalidNumber,
    /// There is a full-width space in code.
    FullWidthSpace,
    /// An undeclared name. Argument `name`, and `suggestions` if there are close names (up to 3, closest first).
    UnknownName,
    /// An unregistered command. Argument `name`, and `suggestions` if there are close names.
    UnknownCommand,
    /// A label that does not exist. Argument `name`, and `suggestions` if there are close names.
    UnknownLabel,
    /// An unknown type name. Argument `name`.
    UnknownType,
    /// Types do not match. Arguments `expected`, `found`.
    TypeMismatch,
    /// A condition is not `bool`. Argument `found`.
    ConditionNotBool,
    /// The number of arguments does not match. Arguments `name`, `expected`, `found`.
    ArgCount,
    /// There is no parameter with that name. Arguments `name` (what was called), `arg` (the parameter name).
    UnknownArgument,
    /// The same argument was passed twice. Arguments `name`, `arg`.
    DuplicateArgument,
    /// A parameter without a default value was not passed. Arguments `name`, `arg`.
    MissingArgument,
    /// Named arguments are not in declaration order. Arguments `name`, `arg`.
    ArgumentOutOfOrder,
    /// A positional argument was written after a named argument. Argument `name`.
    PositionalAfterNamed,
    /// A parameter without a default value was declared after one with a default value. Arguments `name`, `arg`.
    RequiredAfterDefault,
    /// Names collide. Argument `name`.
    DuplicateName,
    /// A stable ID collides within the same label. Argument `id`.
    DuplicateStableId,
    /// The form of a stable ID is invalid. Argument `id`.
    InvalidStableId,
    /// A sugar is not bound. Argument `kind`.
    UnboundSugar,
    /// A block is not closed.
    UnterminatedBlock,
    /// A `}` without a matching opening.
    UnexpectedClose,
    /// An `else` without an `if`.
    ElseWithoutIf,
    /// There is a statement or text outside a label.
    StatementOutsideLabel,
    /// An initial value that is not a constant.
    NotConstant,
    /// Syntax that is not implemented yet (but is in the spec). Argument `what` (a call of a name that cannot be called,
    /// `call`; the name of a return type that cannot be stored in a variable; and so on).
    NotYetSupported,
    /// A value that is not a function was called with `(…)`. Argument `type`.
    NotCallable,
    /// A type parameter of a `fn` does not appear in the parameter types, or one of a `struct` or `enum` does not appear in
    /// the field or argument types. Argument `name`.
    UnusedTypeParam,
    /// A `fn` with type parameters was used as a function value. Argument `name`.
    GenericFnValue,
    /// The type given to a type parameter does not meet its constraint. Arguments `name` (the type parameter), `type` and
    /// `constraint`.
    ConstraintNotMet,
    /// An `impl` lacks a method of the trait that has no body. Arguments `trait`, `name` and `type`.
    MissingImplMethod,
    /// An `impl` has a method the trait does not have. Arguments `trait` and `name`.
    UnknownImplMethod,
    /// The parameter or return types of a method of an `impl` differ from the trait's. Argument `name`.
    ImplSignatureMismatch,
    /// An `impl` for a type that cannot have one (or for `Key`). Argument `type`.
    InvalidImplTarget,
    /// An `impl` outside the module of the type and of the trait. Arguments `trait` and `type`.
    OrphanImpl,
    /// A second `impl` of the same trait for the same type. Arguments `trait` and `type`.
    DuplicateImpl,
    /// `dyn` of a trait that uses `Self` outside `self`. Argument `trait`.
    InvalidDyn,
    /// A type pattern on a value that is not `dyn`, or of a type that does not implement the trait or has type parameters. Argument `type`.
    DynPatternType,
    /// A `private` declaration of another module was used. Argument `name`.
    PrivateItem,
    /// `private` was written before something that cannot be private. Argument `what`.
    PrivateNotAllowed,
    /// Expressions are nested or chained too deeply. Argument `limit`.
    TooDeep,
    /// A line ends where more was expected.
    UnexpectedEol,
    /// Blocks are nested too deeply. Argument `limit`.
    BlockTooDeep,
    /// One label or `fn` uses too many registers (local variables and temporaries) (the register backend). Argument `limit`.
    TooManyRegisters,
    /// An operation that cannot be used on this type. Arguments `op` (the operator, such as `+`, `<`, `-`, `+=`), `type`
    /// (the type of the operand).
    InvalidOperation,
    /// A declaration that cannot be written inside a label (such as `save var`). Argument `what` (the first word).
    DeclarationNotAllowed,
    /// `break` / `continue` outside a loop. Argument `what` (`break` or `continue`).
    OutsideLoop,
    /// A variable was declared with the same name as a built-in function (warning). Argument `name`.
    ShadowedBuiltin,
    /// A `use` is written after other declarations.
    ImportNotFirst,
    /// The old form `import` was written (write `use`).
    LegacyImport,
    /// A name inside a module, package or type was reached with `.`. Arguments `written` (as written) and `suggestion` (the
    /// form with `::`).
    LegacyPathDot,
    /// An old function of the package `math` that became a method of the number types. Arguments `name` (the old name)
    /// and `suggestion` (the new form).
    LegacyMathFunction,
    /// An operator trait (`Add`, …) was written as a constraint. Argument `trait`.
    OperatorTraitConstraint,
    /// An `infix fn` without exactly two parameters without defaults and a return type, or named with a contextual word.
    /// Argument `name`.
    InvalidInfixFn,
    /// A function that is not marked infix was called as `left name right`. Argument `name`.
    NotInfix,
    /// A built-in name that makes values (`Some`, `None`, `Ok`, `Err`) names a variable, label, `fn` or variant. Argument
    /// `name`.
    BuiltinName,
    /// A command that only the source of its package may call was called from elsewhere. Argument `name`.
    InternalCommand,
    /// The source of a package declares something it cannot (a variable, a text line, a choice or a text ID). Arguments
    /// `package` and `what`.
    InvalidPackageSource,
    /// A string the host does not allow was written for a parameter with allowed values. Arguments `value`, `command` and
    /// `param`, and `suggestions` if there are close values.
    ValueNotAllowed,
    /// Something other than a string literal was written for a parameter with allowed values, or other than a `map` literal
    /// with string-literal keys for a parameter with allowed keys. Arguments `command` and `param`.
    LiteralRequired,
    /// A key not allowed for the value of the deciding parameter was written in a `map` parameter with allowed keys.
    /// Arguments `key`, `value`, `command` and `param`, and `suggestions` if there are close keys.
    KeyNotAllowed,
    /// A module that does not exist. Argument `name`, and `suggestions` if there are close names (up to 3, closest first).
    UnknownModule,
    /// A module that is not `use`d was used. Argument `name`.
    ModuleNotImported,
    /// Module names collide. Argument `name`.
    DuplicateModule,
    /// A file name names a DSL that does not exist (`name.dsl.yomi`). Argument `name` (the DSL name).
    UnknownDsl,
    /// Script syntax (plain lines, quote lines, stable IDs, `「text」` options) in a core language file (warning; it is
    /// compiled as in a script file). Argument `what` (`plain`, `quote`, `id` or `choice_text`).
    ScriptSyntaxInCore,
    /// A module name is not a valid identifier. Argument `name`.
    InvalidModuleName,
    /// An alias was given with `as` to the `use` of a package. Argument `name` (the package name).
    PackageAlias,
    /// A name used by an `use` collides with a name already `use`d (an alias can be given with `as`). Argument `name`.
    DuplicateImport,
    /// `use`d but not used (warning). Argument `name` (the path written in the `use`).
    UnusedImport,
    /// A local variable declared with `let` is never read (warning). Argument `name`.
    UnusedVariable,
    /// A `jump` to a label that has parameters or a return type (it can only be called with `call`). Argument `name`.
    JumpToCallableLabel,
    /// A `jump` inside a label that has a return type (it could no longer return a value to the caller). Argument `name`
    /// (the name of that label).
    JumpInReturningLabel,
    /// A `call` in the middle of an expression (it can only be written on the right-hand side of `let` or `=`, or as a
    /// statement).
    CallInExpression,
    /// Tried to receive the value of a label that has no return type. Argument `name`.
    CallWithoutValue,
    /// A label with a return type may reach its end without `return`. Argument `name`.
    MissingReturn,
    /// A `return` without a value in a label with a return type. Argument `expected` (the type name).
    MissingReturnValue,
    /// A `return` with a value in a label without a return type.
    UnexpectedReturnValue,
    /// A label that is never `call`ed and does not end with `jump` / `return` / `end` (warning). Argument `name`.
    LabelFallsThrough,
    /// A label named `start` that is the start label cannot be started as it is: it has a parameter without a default
    /// (`reason` is `arguments`) or takes a block (`yields`) (warning). Arguments `name` and `reason`.
    StartLabelNotStartable,
    /// The `「` of a quote line or an option is not closed by `」` (quote lines with an identity, and option texts).
    UnterminatedQuote,
    /// A bracket of an expression is not closed by the end of the file or the limit of continuation lines. Argument `open`.
    UnclosedBracket,
    /// In a quote line with an identity, characters other than spaces and a stable ID follow `」`.
    TextAfterQuote,
    /// An option with `once` has no stable ID.
    OnceWithoutId,
    /// A `choice` with no options.
    EmptyChoice,
    /// A versioned name (`v2::…`) written outside the `migrations` module. Argument `name`.
    SchemaNameOutsideMigrations,
    /// A frozen schema file with a wrong file name or header. Argument `path`.
    InvalidSchemaFile,
    /// More than one save migration file. Argument `path` (the second file).
    DuplicateMigrations,
    /// The save migration file is not directly under the project root. Argument `path`.
    MisplacedMigrations,
    /// A save migration file or frozen schema with the old name (`migrations.yomi`, `schema/vN.yomi`). Argument `path`.
    LegacyMigrationFile,
    /// The content of a frozen schema does not match its recorded hash. Argument `version`.
    SchemaHashMismatch,
    /// Two `migrate` blocks of the same version. Argument `version`.
    DuplicateMigrate,
    /// A `migrate` version below 2. Argument `version`.
    InvalidMigrateVersion,
    /// A wrong `min_save_version` (out of range, repeated, not first). Argument `version`.
    InvalidMinSaveVersion,
    /// A name not in the schema of that version. Arguments `name`, `version`, and `suggestions` if there are close names.
    UnknownSchemaName,
    /// A `rename` between a `save var` and a `persistent var`. Argument `name`.
    MigrateKindMismatch,
    /// A written type differs from the schema's type. Arguments `name`, `expected`, `found`.
    MigrateTypeMismatch,
    /// The same variable handled twice in one `migrate`. Argument `name`.
    DuplicateMigrateTarget,
    /// Something not allowed in a conversion expression. Argument `what`.
    MigrateImpureExpr,
    /// A needed frozen schema is missing. Argument `version`.
    MissingFrozenSchema,
    /// A needed `migrate` block is missing. Argument `version`.
    MissingMigrate,
    /// A variable whose type changed is not handled by `migrate` (warning). Arguments `name`, `version`.
    UnhandledTypeChange,
    /// The schema changed after the latest freeze but there is no newer `migrate` (warning). Argument `version`.
    SchemaChangedSinceFreeze,
    /// An identity with the same name exists in multiple `use`d modules. Arguments `name`, `candidates` (a list of
    /// `module.name`).
    AmbiguousIdentity,
    /// A plain line where an undeclared name is followed by `「`, and there is an identity with a close spelling (warning).
    /// Arguments `name`, `suggestions`.
    IdentityTypo,
    /// The string literal passed to `seen` is not the position of an existing stop point (warning). Argument `position`.
    UnknownPosition,
    /// The string literal passed to `visited` is not an existing label (warning). Argument `label`.
    UnknownLabelLiteral,
    /// A use that does not fit the kind of command (an effect or stop command called inside an expression, a query command
    /// called as an `@` statement, an `@` call in the middle of an expression, or an `@` call of a command returning `()` or of
    /// a query command on the right-hand side of `let` or `=`).
    /// Arguments `name` (the command name), `kind` (`effect`, `query`, `stop`).
    InvalidCommandUse,
    /// Assignment to a `read_only` variable. Argument `name` (`package.variable`).
    AssignToReadOnly,
    /// A `match` does not cover all values. Argument `missing` (a list of missing patterns, such as `None`, `Dir.South`,
    /// `_`).
    NonExhaustiveMatch,
    /// The same variable had `.number` written on it three or more times in one body (the third; warning). Argument `name`.
    RepeatedTupleIndex,
    /// An arm of a `match` is hidden by an earlier arm and is never chosen (warning).
    UnreachablePattern,
    /// A field the type does not have. Arguments `name` (the field name), `type` (the type name), and `suggestions` if there
    /// are close names.
    UnknownField,
    /// A variant the type does not have. Arguments `name` (the variant name), `type` (the type name), and `suggestions` if
    /// there are close names.
    UnknownVariant,
    /// A struct literal is missing a field. Arguments `name` (the field name), `type` (the type name).
    MissingField,
    /// The same field is written twice (in a struct declaration or literal). Argument `name`.
    DuplicateField,
    /// A type that contains itself (directly or through other types). Argument `name` (the type name).
    RecursiveType,
    /// An expression whose type cannot be decided (`[]` or `None` without a type annotation). Add a type annotation
    /// (`let xs: list<int> = []`).
    CannotInferType,
    /// A method the type does not have. Arguments `name` (the method name), `type` (the name of the receiver's type).
    UnknownMethod,
    /// More than one visible function can be called with the method syntax `x.f()`. Arguments `name` (the method name),
    /// `candidates` (`module.name` of each).
    AmbiguousMethod,
    /// `?` was written outside the body of a `fn` that returns an `Option`: in a label, a lambda or an initial value.
    QuestionOutsideFn,
    /// `?` was written in a `fn` whose return type is not `Option`. Argument `name` (the name of the `fn`).
    QuestionReturnType,
    /// The `else` block of `let … else` can reach its end instead of leaving.
    LetElseNotDiverging,
    /// A `let` in a condition that is not a term of the outermost `&&` of an `if` or `while` condition (inside `( )`, a
    /// term of `||`, or in the middle of an expression).
    InvalidLetCondition,
    /// A destructuring `let` without `else` has a pattern that may not match.
    RefutablePattern,
    /// An `if` written as an expression has no `else`.
    IfWithoutElse,
    /// A value block does not end with an expression.
    ValueBlockWithoutValue,
    /// A statement that can stop (or `jump`, `end`) was written in a value block. Argument `what` (as in `not_allowed_in_fn`).
    NotAllowedInValueBlock,
    /// A block argument is written for a parameter whose type is neither `list` nor a function type. Arguments `name` (the
    /// callee) and `type`.
    BlockArgumentType,
    /// A collecting block argument has parameters (`{ a =>`). Argument `name` (the callee).
    BlockParamsNotAllowed,
    /// A collecting block that can stop is written where its call is not the whole of a statement. Argument `what` (as in
    /// `not_allowed_in_fn`).
    StopInBlockArgument,
    /// An expression line that is not collected (not the last item of a function block, or a line of a value block).
    UnusedBlockValue,
    /// A block argument over several lines in the right-hand side of `let … else`, not in `( )`. Argument `name` (the
    /// callee).
    BlockArgumentInHead,
    /// `yield` in a label that does not take a block.
    YieldOutsideYieldsLabel,
    /// A call without a block of a label that takes one. Argument `name`.
    MissingLabelBlock,
    /// A block on the call of a label that does not take one. Argument `name`.
    UnexpectedLabelBlock,
    /// `jump`, `return`, `yield`, or a `break` / `continue` that leaves it, in the block of a label call. Argument `what`.
    NotAllowedInLabelBlock,
    /// The alternatives of a `|` pattern do not bind the same names with the same types. Argument `name`.
    OrPatternBindings,
    /// `const` declarations refer to each other in a cycle. Argument `names`.
    ConstCycle,
    /// Computing a `const` fails with a runtime error. Argument `error` (the runtime error code).
    ConstEvalFailed,
    /// A `const` was assigned or updated. Argument `name`.
    AssignToConst,
    /// A lambda body assigned or updated one of its parameters or a captured variable. Argument `name`.
    AssignInLambda,
    /// A parameter that rewrites the caller's place (`&mut`) was given an argument without `&mut`. Arguments `name` (the
    /// callee) and `arg` (the parameter's name, or its position counted from 0).
    MutRefRequired,
    /// `&mut` was written for a parameter that does not rewrite a place, or where no parameter is. Arguments `name` and `arg`.
    UnexpectedMutRef,
    /// After `&mut`, or as the receiver of a method that takes `&mut self`, an expression that is not a place. Argument `name`
    /// (the callee).
    MutRefNotPlace,
    /// One call passes overlapping places with `&mut` twice. Argument `name` (the variable the places start from).
    MutRefConflict,
    /// `&mut` on a parameter that cannot have it. Argument `what` (`label`, `lambda` or `default`).
    InvalidMutRef,
    /// A `fn` or trait method with a `&mut` parameter was made a function value. Argument `name`.
    MutRefFnValue,
    /// A `list` method that needs ordered or summable elements (`sort`, `sort_by`, `min_by`, `max_by`, `sum`) was used with a
    /// type that is not `int`, `float`, `str` or `bool` (`sum`: `int` or `float`). Arguments `method` and `type` (the type of
    /// the elements, or of the keys for `sort_by`, `min_by` and `max_by`).
    UnsupportedElementType,
    /// A tuple with 1, 0, or more than 12 elements (in a type, an expression or a pattern). Argument `len`.
    InvalidTuple,
    /// The number of a tuple element is out of range. Arguments `index` and `len`.
    TupleIndexOutOfRange,
    /// A type that cannot be a `map` key (`float`, `list`, `map`, `Option`, and `struct`s and `enum`s containing them).
    /// Argument `type` (the name of the type written as the key).
    InvalidMapKey,
    /// An integer literal used as a `float` that a `float` cannot hold exactly (its absolute value is over 2^53).
    /// Argument `value` (the literal).
    IntLiteralNotExact,
    /// A literal used as a `fixed` that is out of the range of `fixed`. Argument `value` (the literal).
    FixedLiteralOutOfRange,
    /// The value of `let { ... } = expr` is not a `struct`. Argument `type` (the type of the value).
    DestructureNotStruct,
    /// A statement that cannot be written inside a `fn` (quote lines, plain lines, `choice`, `jump`, `call`, `end`, and
    /// effect and stop commands). Argument `what` (`plain`, `quote`, `choice`, `jump`, `call`, `end`; for commands, the name
    /// with `@`, such as `@audio::play`).
    NotAllowedInFn,
    /// Tried to write to a `save var`, a `persistent var` or a host-declared variable inside a `fn` (reading is fine).
    /// Argument `name` (the name of the written variable; variables of other modules are `module.name`).
    AssignInFn,
    /// An undeclared `fn` (a call `name(...)`, `module.name(...)` or `@name(...)`). Argument `name`, and `suggestions` if
    /// there are close names (up to 3, closest first).
    UnknownFunction,
    /// A text line (plain line, quote line or option text) without a stable ID while `CompileOptions::require_text_ids` is
    /// enabled. Argument `kind` (`plain`, `quote`, `choice`).
    MissingTextId,
    /// A command was called by an old name (alias) (warning). Arguments `name` (the old name written), `new` (the current
    /// name).
    DeprecatedCommandName,
    /// Tried to put a value containing a function type in a place that goes into saves. Arguments `type` (the type name),
    /// `what` (`var`: `save var` or `persistent var`; `field`: a field or argument of a `struct` or `enum`; `stop`: a local
    /// variable that lives across a stop point; `call`: a local variable that lives across a `call`; `repl`: a REPL `let`).
    FnNotSaveable,
    /// Something that cannot be written in REPL input (section 7.7 of `spec/host/07-repl/`). Argument `what` (`stable_id`,
    /// `once`, `save`, `persistent`, `label`, `jump`, `end`, `return` (outside a `fn`)).
    ReplNotAllowed,
}

impl DiagCode {
    /// All codes (used to check that translation keys are complete).
    pub const ALL: &'static [DiagCode] = &[
        DiagCode::UnexpectedToken,
        DiagCode::UnterminatedString,
        DiagCode::InvalidEscape,
        DiagCode::InvalidNumber,
        DiagCode::FullWidthSpace,
        DiagCode::UnknownName,
        DiagCode::UnknownCommand,
        DiagCode::UnknownLabel,
        DiagCode::UnknownType,
        DiagCode::TypeMismatch,
        DiagCode::ConditionNotBool,
        DiagCode::ArgCount,
        DiagCode::UnknownArgument,
        DiagCode::DuplicateArgument,
        DiagCode::MissingArgument,
        DiagCode::ArgumentOutOfOrder,
        DiagCode::PositionalAfterNamed,
        DiagCode::RequiredAfterDefault,
        DiagCode::DuplicateName,
        DiagCode::DuplicateStableId,
        DiagCode::InvalidStableId,
        DiagCode::UnboundSugar,
        DiagCode::UnterminatedBlock,
        DiagCode::UnexpectedClose,
        DiagCode::ElseWithoutIf,
        DiagCode::StatementOutsideLabel,
        DiagCode::NotConstant,
        DiagCode::NotYetSupported,
        DiagCode::NotCallable,
        DiagCode::UnusedTypeParam,
        DiagCode::GenericFnValue,
        DiagCode::ConstraintNotMet,
        DiagCode::MissingImplMethod,
        DiagCode::UnknownImplMethod,
        DiagCode::ImplSignatureMismatch,
        DiagCode::InvalidImplTarget,
        DiagCode::OrphanImpl,
        DiagCode::DuplicateImpl,
        DiagCode::InvalidDyn,
        DiagCode::DynPatternType,
        DiagCode::PrivateItem,
        DiagCode::PrivateNotAllowed,
        DiagCode::TooDeep,
        DiagCode::UnexpectedEol,
        DiagCode::BlockTooDeep,
        DiagCode::TooManyRegisters,
        DiagCode::InvalidOperation,
        DiagCode::DeclarationNotAllowed,
        DiagCode::OutsideLoop,
        DiagCode::ShadowedBuiltin,
        DiagCode::ImportNotFirst,
        DiagCode::LegacyImport,
        DiagCode::LegacyPathDot,
        DiagCode::LegacyMathFunction,
        DiagCode::OperatorTraitConstraint,
        DiagCode::InvalidInfixFn,
        DiagCode::NotInfix,
        DiagCode::BuiltinName,
        DiagCode::InternalCommand,
        DiagCode::InvalidPackageSource,
        DiagCode::ValueNotAllowed,
        DiagCode::LiteralRequired,
        DiagCode::KeyNotAllowed,
        DiagCode::UnknownModule,
        DiagCode::ModuleNotImported,
        DiagCode::DuplicateModule,
        DiagCode::UnknownDsl,
        DiagCode::ScriptSyntaxInCore,
        DiagCode::InvalidModuleName,
        DiagCode::PackageAlias,
        DiagCode::DuplicateImport,
        DiagCode::UnusedImport,
        DiagCode::UnusedVariable,
        DiagCode::JumpToCallableLabel,
        DiagCode::JumpInReturningLabel,
        DiagCode::CallInExpression,
        DiagCode::CallWithoutValue,
        DiagCode::MissingReturn,
        DiagCode::MissingReturnValue,
        DiagCode::UnexpectedReturnValue,
        DiagCode::LabelFallsThrough,
        DiagCode::StartLabelNotStartable,
        DiagCode::UnterminatedQuote,
        DiagCode::UnclosedBracket,
        DiagCode::TextAfterQuote,
        DiagCode::OnceWithoutId,
        DiagCode::EmptyChoice,
        DiagCode::SchemaNameOutsideMigrations,
        DiagCode::InvalidSchemaFile,
        DiagCode::DuplicateMigrations,
        DiagCode::MisplacedMigrations,
        DiagCode::LegacyMigrationFile,
        DiagCode::SchemaHashMismatch,
        DiagCode::DuplicateMigrate,
        DiagCode::InvalidMigrateVersion,
        DiagCode::InvalidMinSaveVersion,
        DiagCode::UnknownSchemaName,
        DiagCode::MigrateKindMismatch,
        DiagCode::MigrateTypeMismatch,
        DiagCode::DuplicateMigrateTarget,
        DiagCode::MigrateImpureExpr,
        DiagCode::MissingFrozenSchema,
        DiagCode::MissingMigrate,
        DiagCode::UnhandledTypeChange,
        DiagCode::SchemaChangedSinceFreeze,
        DiagCode::AmbiguousIdentity,
        DiagCode::IdentityTypo,
        DiagCode::UnknownPosition,
        DiagCode::UnknownLabelLiteral,
        DiagCode::InvalidCommandUse,
        DiagCode::AssignToReadOnly,
        DiagCode::NonExhaustiveMatch,
        DiagCode::RepeatedTupleIndex,
        DiagCode::UnreachablePattern,
        DiagCode::UnknownField,
        DiagCode::UnknownVariant,
        DiagCode::MissingField,
        DiagCode::DuplicateField,
        DiagCode::RecursiveType,
        DiagCode::CannotInferType,
        DiagCode::UnknownMethod,
        DiagCode::AmbiguousMethod,
        DiagCode::QuestionOutsideFn,
        DiagCode::QuestionReturnType,
        DiagCode::LetElseNotDiverging,
        DiagCode::InvalidLetCondition,
        DiagCode::RefutablePattern,
        DiagCode::IfWithoutElse,
        DiagCode::ValueBlockWithoutValue,
        DiagCode::NotAllowedInValueBlock,
        DiagCode::BlockArgumentType,
        DiagCode::BlockParamsNotAllowed,
        DiagCode::StopInBlockArgument,
        DiagCode::UnusedBlockValue,
        DiagCode::BlockArgumentInHead,
        DiagCode::YieldOutsideYieldsLabel,
        DiagCode::MissingLabelBlock,
        DiagCode::UnexpectedLabelBlock,
        DiagCode::NotAllowedInLabelBlock,
        DiagCode::OrPatternBindings,
        DiagCode::ConstCycle,
        DiagCode::ConstEvalFailed,
        DiagCode::AssignToConst,
        DiagCode::AssignInLambda,
        DiagCode::MutRefRequired,
        DiagCode::UnexpectedMutRef,
        DiagCode::MutRefNotPlace,
        DiagCode::MutRefConflict,
        DiagCode::InvalidMutRef,
        DiagCode::MutRefFnValue,
        DiagCode::UnsupportedElementType,
        DiagCode::InvalidTuple,
        DiagCode::TupleIndexOutOfRange,
        DiagCode::InvalidMapKey,
        DiagCode::IntLiteralNotExact,
        DiagCode::FixedLiteralOutOfRange,
        DiagCode::DestructureNotStruct,
        DiagCode::NotAllowedInFn,
        DiagCode::AssignInFn,
        DiagCode::UnknownFunction,
        DiagCode::MissingTextId,
        DiagCode::DeprecatedCommandName,
        DiagCode::ReplNotAllowed,
        DiagCode::FnNotSaveable,
    ];

    /// The severity of this code (codes other than warnings are errors).
    pub fn severity(self) -> Severity {
        match self {
            DiagCode::IdentityTypo
            | DiagCode::UnknownPosition
            | DiagCode::UnknownLabelLiteral
            | DiagCode::UnreachablePattern
            | DiagCode::RepeatedTupleIndex
            | DiagCode::ShadowedBuiltin
            | DiagCode::LabelFallsThrough
            | DiagCode::StartLabelNotStartable
            | DiagCode::UnusedImport
            | DiagCode::UnusedVariable
            | DiagCode::UnhandledTypeChange
            | DiagCode::SchemaChangedSinceFreeze
            | DiagCode::DeprecatedCommandName => Severity::Warning,
            _ => Severity::Error,
        }
    }

    /// The argument names that diagnostics with this code have (the public specification of diagnostics; `suggestions` is
    /// present only when there are close names).
    pub fn arg_names(self) -> &'static [&'static str] {
        match self {
            DiagCode::UnexpectedToken | DiagCode::InvalidEscape => &["found"],
            DiagCode::InvalidNumber => &["text"],
            DiagCode::UnknownName
            | DiagCode::UnknownFunction
            | DiagCode::UnknownCommand
            | DiagCode::UnknownLabel
            | DiagCode::UnknownModule => &["name", "suggestions"],
            DiagCode::UnknownField | DiagCode::UnknownVariant | DiagCode::UnknownMethod => {
                &["name", "type", "suggestions"]
            }
            DiagCode::IdentityTypo => &["name", "suggestions"],
            DiagCode::UnknownType
            | DiagCode::DuplicateName
            | DiagCode::DuplicateField
            | DiagCode::RecursiveType
            | DiagCode::QuestionReturnType
            | DiagCode::ModuleNotImported
            | DiagCode::DuplicateModule
            | DiagCode::UnknownDsl
            | DiagCode::InvalidModuleName
            | DiagCode::PackageAlias
            | DiagCode::DuplicateImport
            | DiagCode::UnusedImport
            | DiagCode::UnusedVariable
            | DiagCode::JumpToCallableLabel
            | DiagCode::JumpInReturningLabel
            | DiagCode::CallWithoutValue
            | DiagCode::MissingReturn
            | DiagCode::AssignToReadOnly
            | DiagCode::AssignInFn
            | DiagCode::ShadowedBuiltin
            | DiagCode::BuiltinName
            | DiagCode::InternalCommand
            | DiagCode::LabelFallsThrough
            | DiagCode::RepeatedTupleIndex => &["name"],
            DiagCode::StartLabelNotStartable => &["name", "reason"],
            DiagCode::InvalidPackageSource => &["package", "what"],
            DiagCode::ValueNotAllowed => &["value", "command", "param"],
            DiagCode::LiteralRequired => &["command", "param"],
            DiagCode::KeyNotAllowed => &["key", "value", "command", "param"],
            DiagCode::SchemaNameOutsideMigrations
            | DiagCode::MigrateKindMismatch
            | DiagCode::DuplicateMigrateTarget => &["name"],
            DiagCode::InvalidSchemaFile
            | DiagCode::DuplicateMigrations
            | DiagCode::MisplacedMigrations
            | DiagCode::LegacyMigrationFile => &["path"],
            DiagCode::SchemaHashMismatch
            | DiagCode::DuplicateMigrate
            | DiagCode::InvalidMigrateVersion
            | DiagCode::InvalidMinSaveVersion
            | DiagCode::MissingFrozenSchema
            | DiagCode::MissingMigrate
            | DiagCode::SchemaChangedSinceFreeze => &["version"],
            DiagCode::UnknownSchemaName => &["name", "version", "suggestions"],
            DiagCode::MigrateTypeMismatch => &["name", "expected", "found"],
            DiagCode::MigrateImpureExpr => &["what"],
            DiagCode::UnclosedBracket => &["open"],
            DiagCode::UnhandledTypeChange => &["name", "version"],
            DiagCode::MissingField => &["name", "type"],
            DiagCode::UnsupportedElementType => &["method", "type"],
            DiagCode::NonExhaustiveMatch => &["missing"],
            DiagCode::TypeMismatch => &["expected", "found"],
            DiagCode::ConditionNotBool => &["found"],
            DiagCode::ArgCount => &["name", "expected", "found"],
            DiagCode::UnknownArgument
            | DiagCode::DuplicateArgument
            | DiagCode::MissingArgument
            | DiagCode::ArgumentOutOfOrder
            | DiagCode::RequiredAfterDefault => &["name", "arg"],
            DiagCode::PositionalAfterNamed => &["name"],
            DiagCode::InvalidOperation => &["op", "type"],
            DiagCode::DuplicateStableId | DiagCode::InvalidStableId => &["id"],
            DiagCode::UnboundSugar | DiagCode::MissingTextId => &["kind"],
            DiagCode::InvalidCommandUse => &["name", "kind"],
            DiagCode::DeclarationNotAllowed
            | DiagCode::OutsideLoop
            | DiagCode::NotAllowedInFn
            | DiagCode::ReplNotAllowed
            | DiagCode::NotYetSupported => &["what"],
            DiagCode::NotCallable => &["type"],
            DiagCode::UnusedTypeParam | DiagCode::GenericFnValue | DiagCode::PrivateItem => {
                &["name"]
            }
            DiagCode::PrivateNotAllowed | DiagCode::ScriptSyntaxInCore => &["what"],
            DiagCode::ConstraintNotMet => &["name", "type", "constraint"],
            DiagCode::MissingImplMethod => &["trait", "name", "type"],
            DiagCode::UnknownImplMethod => &["trait", "name"],
            DiagCode::ImplSignatureMismatch => &["name"],
            DiagCode::InvalidImplTarget => &["type"],
            DiagCode::OrphanImpl => &["trait", "type"],
            DiagCode::DuplicateImpl => &["trait", "type"],
            DiagCode::InvalidDyn => &["trait"],
            DiagCode::DynPatternType => &["type"],
            DiagCode::InvalidMapKey => &["type"],
            DiagCode::InvalidTuple => &["len"],
            DiagCode::TupleIndexOutOfRange => &["index", "len"],
            DiagCode::IntLiteralNotExact | DiagCode::FixedLiteralOutOfRange => &["value"],
            DiagCode::DestructureNotStruct => &["type"],
            DiagCode::FnNotSaveable => &["type", "what"],
            DiagCode::TooDeep | DiagCode::BlockTooDeep | DiagCode::TooManyRegisters => &["limit"],
            DiagCode::MissingReturnValue => &["expected"],
            DiagCode::AmbiguousIdentity | DiagCode::AmbiguousMethod => &["name", "candidates"],
            DiagCode::UnknownPosition => &["position"],
            DiagCode::UnknownLabelLiteral => &["label"],
            DiagCode::DeprecatedCommandName => &["name", "new"],
            DiagCode::LegacyPathDot => &["written", "suggestion"],
            DiagCode::LegacyMathFunction => &["name", "suggestion"],
            DiagCode::OperatorTraitConstraint => &["trait"],
            DiagCode::InvalidInfixFn | DiagCode::NotInfix => &["name"],
            DiagCode::UnterminatedString
            | DiagCode::FullWidthSpace
            | DiagCode::UnterminatedBlock
            | DiagCode::UnexpectedClose
            | DiagCode::ElseWithoutIf
            | DiagCode::StatementOutsideLabel
            | DiagCode::NotConstant
            | DiagCode::UnexpectedEol
            | DiagCode::ImportNotFirst
            | DiagCode::LegacyImport
            | DiagCode::CallInExpression
            | DiagCode::UnexpectedReturnValue
            | DiagCode::UnterminatedQuote
            | DiagCode::TextAfterQuote
            | DiagCode::OnceWithoutId
            | DiagCode::EmptyChoice
            | DiagCode::UnreachablePattern
            | DiagCode::QuestionOutsideFn
            | DiagCode::LetElseNotDiverging
            | DiagCode::InvalidLetCondition
            | DiagCode::RefutablePattern
            | DiagCode::IfWithoutElse
            | DiagCode::ValueBlockWithoutValue
            | DiagCode::UnusedBlockValue
            | DiagCode::YieldOutsideYieldsLabel
            | DiagCode::CannotInferType => &[],
            DiagCode::NotAllowedInValueBlock
            | DiagCode::StopInBlockArgument
            | DiagCode::NotAllowedInLabelBlock => &["what"],
            DiagCode::BlockArgumentType => &["name", "type"],
            DiagCode::BlockParamsNotAllowed
            | DiagCode::BlockArgumentInHead
            | DiagCode::MissingLabelBlock
            | DiagCode::UnexpectedLabelBlock => &["name"],
            DiagCode::OrPatternBindings
            | DiagCode::AssignToConst
            | DiagCode::AssignInLambda
            | DiagCode::MutRefNotPlace
            | DiagCode::MutRefConflict
            | DiagCode::MutRefFnValue => &["name"],
            DiagCode::MutRefRequired | DiagCode::UnexpectedMutRef => &["name", "arg"],
            DiagCode::InvalidMutRef => &["what"],
            DiagCode::ConstCycle => &["names"],
            DiagCode::ConstEvalFailed => &["error"],
        }
    }

    /// The stable English name.
    pub fn as_str(self) -> &'static str {
        match self {
            DiagCode::UnexpectedToken => "unexpected_token",
            DiagCode::UnterminatedString => "unterminated_string",
            DiagCode::InvalidEscape => "invalid_escape",
            DiagCode::InvalidNumber => "invalid_number",
            DiagCode::FullWidthSpace => "full_width_space",
            DiagCode::UnknownName => "unknown_name",
            DiagCode::UnknownCommand => "unknown_command",
            DiagCode::UnknownLabel => "unknown_label",
            DiagCode::UnknownType => "unknown_type",
            DiagCode::TypeMismatch => "type_mismatch",
            DiagCode::ConditionNotBool => "condition_not_bool",
            DiagCode::ArgCount => "arg_count",
            DiagCode::UnknownArgument => "unknown_argument",
            DiagCode::DuplicateArgument => "duplicate_argument",
            DiagCode::MissingArgument => "missing_argument",
            DiagCode::ArgumentOutOfOrder => "argument_out_of_order",
            DiagCode::PositionalAfterNamed => "positional_after_named",
            DiagCode::RequiredAfterDefault => "required_after_default",
            DiagCode::DuplicateName => "duplicate_name",
            DiagCode::DuplicateStableId => "duplicate_stable_id",
            DiagCode::InvalidStableId => "invalid_stable_id",
            DiagCode::UnboundSugar => "unbound_sugar",
            DiagCode::UnterminatedBlock => "unterminated_block",
            DiagCode::UnexpectedClose => "unexpected_close",
            DiagCode::ElseWithoutIf => "else_without_if",
            DiagCode::StatementOutsideLabel => "statement_outside_label",
            DiagCode::NotConstant => "not_constant",
            DiagCode::NotYetSupported => "not_yet_supported",
            DiagCode::NotCallable => "not_callable",
            DiagCode::UnusedTypeParam => "unused_type_param",
            DiagCode::GenericFnValue => "generic_fn_value",
            DiagCode::ConstraintNotMet => "constraint_not_met",
            DiagCode::MissingImplMethod => "missing_impl_method",
            DiagCode::UnknownImplMethod => "unknown_impl_method",
            DiagCode::ImplSignatureMismatch => "impl_signature_mismatch",
            DiagCode::InvalidImplTarget => "invalid_impl_target",
            DiagCode::OrphanImpl => "orphan_impl",
            DiagCode::DuplicateImpl => "duplicate_impl",
            DiagCode::InvalidDyn => "invalid_dyn",
            DiagCode::DynPatternType => "dyn_pattern_type",
            DiagCode::PrivateItem => "private_item",
            DiagCode::PrivateNotAllowed => "private_not_allowed",
            DiagCode::TooDeep => "too_deep",
            DiagCode::UnexpectedEol => "unexpected_eol",
            DiagCode::BlockTooDeep => "block_too_deep",
            DiagCode::TooManyRegisters => "too_many_registers",
            DiagCode::InvalidOperation => "invalid_operation",
            DiagCode::DeclarationNotAllowed => "declaration_not_allowed",
            DiagCode::OutsideLoop => "outside_loop",
            DiagCode::ShadowedBuiltin => "shadowed_builtin",
            DiagCode::ImportNotFirst => "import_not_first",
            DiagCode::LegacyImport => "legacy_import",
            DiagCode::LegacyPathDot => "legacy_path_dot",
            DiagCode::LegacyMathFunction => "legacy_math_function",
            DiagCode::OperatorTraitConstraint => "operator_trait_constraint",
            DiagCode::InvalidInfixFn => "invalid_infix_fn",
            DiagCode::NotInfix => "not_infix",
            DiagCode::BuiltinName => "builtin_name",
            DiagCode::InternalCommand => "internal_command",
            DiagCode::InvalidPackageSource => "invalid_package_source",
            DiagCode::ValueNotAllowed => "value_not_allowed",
            DiagCode::LiteralRequired => "literal_required",
            DiagCode::KeyNotAllowed => "key_not_allowed",
            DiagCode::UnknownModule => "unknown_module",
            DiagCode::ModuleNotImported => "module_not_imported",
            DiagCode::DuplicateModule => "duplicate_module",
            DiagCode::UnknownDsl => "unknown_dsl",
            DiagCode::ScriptSyntaxInCore => "script_syntax_in_core",
            DiagCode::InvalidModuleName => "invalid_module_name",
            DiagCode::PackageAlias => "package_alias",
            DiagCode::DuplicateImport => "duplicate_import",
            DiagCode::UnusedImport => "unused_import",
            DiagCode::UnusedVariable => "unused_variable",
            DiagCode::JumpToCallableLabel => "jump_to_callable_label",
            DiagCode::JumpInReturningLabel => "jump_in_returning_label",
            DiagCode::CallInExpression => "call_in_expression",
            DiagCode::CallWithoutValue => "call_without_value",
            DiagCode::MissingReturn => "missing_return",
            DiagCode::MissingReturnValue => "missing_return_value",
            DiagCode::UnexpectedReturnValue => "unexpected_return_value",
            DiagCode::LabelFallsThrough => "label_falls_through",
            DiagCode::StartLabelNotStartable => "start_label_not_startable",
            DiagCode::UnterminatedQuote => "unterminated_quote",
            DiagCode::UnclosedBracket => "unclosed_bracket",
            DiagCode::TextAfterQuote => "text_after_quote",
            DiagCode::OnceWithoutId => "once_without_id",
            DiagCode::SchemaNameOutsideMigrations => "schema_name_outside_migrations",
            DiagCode::InvalidSchemaFile => "invalid_schema_file",
            DiagCode::DuplicateMigrations => "duplicate_migrations",
            DiagCode::MisplacedMigrations => "misplaced_migrations",
            DiagCode::LegacyMigrationFile => "legacy_migration_file",
            DiagCode::SchemaHashMismatch => "schema_hash_mismatch",
            DiagCode::DuplicateMigrate => "duplicate_migrate",
            DiagCode::InvalidMigrateVersion => "invalid_migrate_version",
            DiagCode::InvalidMinSaveVersion => "invalid_min_save_version",
            DiagCode::UnknownSchemaName => "unknown_schema_name",
            DiagCode::MigrateKindMismatch => "migrate_kind_mismatch",
            DiagCode::MigrateTypeMismatch => "migrate_type_mismatch",
            DiagCode::DuplicateMigrateTarget => "duplicate_migrate_target",
            DiagCode::MigrateImpureExpr => "migrate_impure_expr",
            DiagCode::MissingFrozenSchema => "missing_frozen_schema",
            DiagCode::MissingMigrate => "missing_migrate",
            DiagCode::UnhandledTypeChange => "unhandled_type_change",
            DiagCode::SchemaChangedSinceFreeze => "schema_changed_since_freeze",
            DiagCode::EmptyChoice => "empty_choice",
            DiagCode::AmbiguousIdentity => "ambiguous_identity",
            DiagCode::IdentityTypo => "identity_typo",
            DiagCode::UnknownPosition => "unknown_position",
            DiagCode::UnknownLabelLiteral => "unknown_label_literal",
            DiagCode::InvalidCommandUse => "invalid_command_use",
            DiagCode::AssignToReadOnly => "assign_to_read_only",
            DiagCode::NonExhaustiveMatch => "non_exhaustive_match",
            DiagCode::UnreachablePattern => "unreachable_pattern",
            DiagCode::UnknownField => "unknown_field",
            DiagCode::UnknownVariant => "unknown_variant",
            DiagCode::MissingField => "missing_field",
            DiagCode::DuplicateField => "duplicate_field",
            DiagCode::RecursiveType => "recursive_type",
            DiagCode::CannotInferType => "cannot_infer_type",
            DiagCode::UnknownMethod => "unknown_method",
            DiagCode::MutRefRequired => "mut_ref_required",
            DiagCode::UnexpectedMutRef => "unexpected_mut_ref",
            DiagCode::MutRefNotPlace => "mut_ref_not_place",
            DiagCode::MutRefConflict => "mut_ref_conflict",
            DiagCode::InvalidMutRef => "invalid_mut_ref",
            DiagCode::MutRefFnValue => "mut_ref_fn_value",
            DiagCode::AmbiguousMethod => "ambiguous_method",
            DiagCode::QuestionOutsideFn => "question_outside_fn",
            DiagCode::QuestionReturnType => "question_return_type",
            DiagCode::LetElseNotDiverging => "let_else_not_diverging",
            DiagCode::InvalidLetCondition => "invalid_let_condition",
            DiagCode::RefutablePattern => "refutable_pattern",
            DiagCode::IfWithoutElse => "if_without_else",
            DiagCode::ValueBlockWithoutValue => "value_block_without_value",
            DiagCode::NotAllowedInValueBlock => "not_allowed_in_value_block",
            DiagCode::BlockArgumentType => "block_argument_type",
            DiagCode::BlockParamsNotAllowed => "block_params_not_allowed",
            DiagCode::StopInBlockArgument => "stop_in_block_argument",
            DiagCode::UnusedBlockValue => "unused_block_value",
            DiagCode::BlockArgumentInHead => "block_argument_in_head",
            DiagCode::YieldOutsideYieldsLabel => "yield_outside_yields_label",
            DiagCode::MissingLabelBlock => "missing_label_block",
            DiagCode::UnexpectedLabelBlock => "unexpected_label_block",
            DiagCode::NotAllowedInLabelBlock => "not_allowed_in_label_block",
            DiagCode::OrPatternBindings => "or_pattern_bindings",
            DiagCode::ConstCycle => "const_cycle",
            DiagCode::ConstEvalFailed => "const_eval_failed",
            DiagCode::AssignToConst => "assign_to_const",
            DiagCode::AssignInLambda => "assign_in_lambda",
            DiagCode::UnsupportedElementType => "unsupported_element_type",
            DiagCode::InvalidMapKey => "invalid_map_key",
            DiagCode::InvalidTuple => "invalid_tuple",
            DiagCode::TupleIndexOutOfRange => "tuple_index_out_of_range",
            DiagCode::RepeatedTupleIndex => "repeated_tuple_index",
            DiagCode::IntLiteralNotExact => "int_literal_not_exact",
            DiagCode::FixedLiteralOutOfRange => "fixed_literal_out_of_range",
            DiagCode::DestructureNotStruct => "destructure_not_struct",
            DiagCode::NotAllowedInFn => "not_allowed_in_fn",
            DiagCode::AssignInFn => "assign_in_fn",
            DiagCode::UnknownFunction => "unknown_function",
            DiagCode::MissingTextId => "missing_text_id",
            DiagCode::DeprecatedCommandName => "deprecated_command_name",
            DiagCode::ReplNotAllowed => "repl_not_allowed",
            DiagCode::FnNotSaveable => "fn_not_saveable",
        }
    }
}

/// The value of a diagnostic argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagArg {
    /// A string.
    Str(String),
    /// An integer.
    Int(i64),
    /// A list of strings (such as candidate close names, closest first).
    List(Vec<String>),
}

impl From<&str> for DiagArg {
    fn from(s: &str) -> Self {
        DiagArg::Str(s.to_string())
    }
}

impl From<String> for DiagArg {
    fn from(s: String) -> Self {
        DiagArg::Str(s)
    }
}

impl From<i64> for DiagArg {
    fn from(n: i64) -> Self {
        DiagArg::Int(n)
    }
}

impl From<usize> for DiagArg {
    /// Values that do not fit in `i64` become `i64::MAX`.
    fn from(n: usize) -> Self {
        DiagArg::Int(i64::try_from(n).unwrap_or(i64::MAX))
    }
}

/// Writes only the value in a human-readable form (strings as is, integers in decimal, lists separated by `,`). Not a
/// message.
impl std::fmt::Display for DiagArg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiagArg::Str(s) => write!(f, "{s}"),
            DiagArg::Int(n) => write!(f, "{n}"),
            DiagArg::List(l) => write!(f, "{}", l.join(",")),
        }
    }
}

/// One diagnostic.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Module name.
    pub module: String,
    /// Line (1-based).
    pub line: u32,
    /// Column (1-based, in characters).
    pub col: u32,
    /// Severity.
    pub severity: Severity,
    /// Code.
    pub code: DiagCode,
    /// Named arguments determined by each code.
    pub args: Vec<(&'static str, DiagArg)>,
}

impl Diagnostic {
    /// Looks up an argument that is a list of strings.
    pub fn arg_list(&self, name: &str) -> Option<&[String]> {
        self.args.iter().find_map(|(n, v)| match v {
            DiagArg::List(l) if *n == name => Some(l.as_slice()),
            _ => None,
        })
    }

    /// Looks up a string argument.
    pub fn arg_str(&self, name: &str) -> Option<&str> {
        self.args.iter().find_map(|(n, v)| match v {
            DiagArg::Str(s) if *n == name => Some(s.as_str()),
            _ => None,
        })
    }
}
