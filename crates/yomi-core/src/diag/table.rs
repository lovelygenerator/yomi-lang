//! The table of diagnostic codes. To add a code, add one entry at the end (the order gives
//! the numbers of the variants, which a patch release keeps) and its texts (`diag-<name>` in
//! `locales/*/messages.ftl`), and list it in `spec/language/13-diagnostics/`; the tests find what is missing.

use super::Severity;

macro_rules! diag_codes {
    ($($(#[$doc:meta])* $variant:ident = $name:literal, $severity:ident, [$($arg:literal),*];)*) => {
        /// A diagnostic code. `as_str` is the stable English name.
        #[non_exhaustive]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum DiagCode {
            $($(#[$doc])* $variant,)*
        }

        impl DiagCode {
            /// All codes (used to check that translation keys are complete).
            pub const ALL: &'static [DiagCode] = &[$(DiagCode::$variant),*];

            /// The severity of this code (codes other than warnings are errors).
            pub fn severity(self) -> Severity {
                match self {
                    $(DiagCode::$variant => Severity::$severity,)*
                }
            }

            /// The argument names that diagnostics with this code have (the public specification of diagnostics;
            /// `suggestions` is present only when there are close names).
            pub fn arg_names(self) -> &'static [&'static str] {
                match self {
                    $(DiagCode::$variant => &[$($arg),*],)*
                }
            }

            /// The stable English name.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(DiagCode::$variant => $name,)*
                }
            }
        }
    };
}

// Variant = "stable name", severity, [argument names]
diag_codes! {
    /// An unexpected token. Argument `found`.
    UnexpectedToken = "unexpected_token", Error, ["found"];
    /// A string literal is not closed.
    UnterminatedString = "unterminated_string", Error, [];
    /// A block comment (`/* … */`) is not closed.
    UnterminatedComment = "unterminated_comment", Error, [];
    /// An escape that cannot be used. Argument `found`.
    InvalidEscape = "invalid_escape", Error, ["found"];
    /// Cannot be read as a number. Argument `text`.
    InvalidNumber = "invalid_number", Error, ["text"];
    /// There is a full-width space in code.
    FullWidthSpace = "full_width_space", Error, [];
    /// An undeclared name. Argument `name`, and `suggestions` if there are close names (up to 3, closest first).
    UnknownName = "unknown_name", Error, ["name", "suggestions", "jumped_from"];
    /// An unregistered command. Argument `name`, and `suggestions` if there are close names.
    UnknownCommand = "unknown_command", Error, ["name", "suggestions"];
    /// A label that does not exist. Argument `name`, and `suggestions` if there are close names.
    UnknownLabel = "unknown_label", Error, ["name", "suggestions"];
    /// An unknown type name. Argument `name`.
    UnknownType = "unknown_type", Error, ["name", "new"];
    /// Types do not match. Arguments `expected`, `found`.
    TypeMismatch = "type_mismatch", Error, ["expected", "found"];
    /// A condition is not `bool`. Argument `found`.
    ConditionNotBool = "condition_not_bool", Error, ["found"];
    /// The number of arguments does not match. Arguments `name`, `expected`, `found`.
    ArgCount = "arg_count", Error, ["name", "expected", "found"];
    /// There is no parameter with that name. Arguments `name` (what was called), `arg` (the parameter name).
    UnknownArgument = "unknown_argument", Error, ["name", "arg"];
    /// The same argument was passed twice. Arguments `name`, `arg`.
    DuplicateArgument = "duplicate_argument", Error, ["name", "arg"];
    /// A parameter without a default value was not passed. Arguments `name`, `arg`.
    MissingArgument = "missing_argument", Error, ["name", "arg"];
    /// Named arguments are not in declaration order. Arguments `name`, `arg`.
    ArgumentOutOfOrder = "argument_out_of_order", Error, ["name", "arg"];
    /// A positional argument was written after a named argument. Argument `name`.
    PositionalAfterNamed = "positional_after_named", Error, ["name"];
    /// A parameter without a default value was declared after one with a default value. Arguments `name`, `arg`.
    RequiredAfterDefault = "required_after_default", Error, ["name", "arg"];
    /// Names collide. Argument `name`.
    DuplicateName = "duplicate_name", Error, ["name"];
    /// A `fn` of the REPL is written again with other parameter or return types. Argument `name`.
    FnSignatureChanged = "fn_signature_changed", Error, ["name"];
    /// A stable ID collides within the same label. Argument `id`.
    DuplicateStableId = "duplicate_stable_id", Error, ["id"];
    /// The form of a stable ID is invalid. Argument `id`.
    InvalidStableId = "invalid_stable_id", Error, ["id"];
    /// A stable ID is on a line that cannot have one. Arguments `id` and `reason` (`effect`: the line of an effect
    /// command, `fn`: a line that calls a function).
    StableIdNotAllowed = "stable_id_not_allowed", Error, ["id", "reason"];
    /// A sugar is not bound. Argument `kind`.
    UnboundSugar = "unbound_sugar", Error, ["kind"];
    /// A block is not closed.
    UnterminatedBlock = "unterminated_block", Error, [];
    /// A `}` without a matching opening.
    UnexpectedClose = "unexpected_close", Error, [];
    /// An `else` without an `if`.
    ElseWithoutIf = "else_without_if", Error, [];
    /// There is a statement or text outside a label.
    StatementOutsideLabel = "statement_outside_label", Error, [];
    /// An initial value that is not a constant.
    NotConstant = "not_constant", Error, [];
    /// A name that is not a function is called as `name(…)` (a variable whose type is not a function type, a label, and
    /// so on). Argument `name`.
    NameNotCallable = "name_not_callable", Error, ["name"];
    /// A value that is not a function was called with `(…)`. Argument `type`.
    NotCallable = "not_callable", Error, ["type"];
    /// A type parameter of a `fn` does not appear in the parameter types, or one of a `struct` or `enum` does not appear in
    /// the field or argument types. Argument `name`.
    UnusedTypeParam = "unused_type_param", Error, ["name"];
    /// A `fn` with type parameters was used as a function value. Argument `name`.
    GenericFnValue = "generic_fn_value", Error, ["name"];
    /// The type given to a type parameter does not meet its constraint. Arguments `name` (the type parameter), `type` and
    /// `constraint`.
    ConstraintNotMet = "constraint_not_met", Error, ["name", "type", "constraint", "form"];
    /// An `impl` lacks a method of the trait that has no body. Arguments `trait`, `name` and `type`.
    MissingImplMethod = "missing_impl_method", Error, ["trait", "name", "type"];
    /// An `impl … by self.field` cannot pass a method of the trait on to the field (it takes no `self`, or takes or
    /// returns `Self`), and the trait gives it no body. Arguments `trait` and `name`.
    CannotDelegate = "cannot_delegate", Error, ["trait", "name", "reason"];
    /// The type of an `impl` does not implement a supertrait of the trait.
    MissingSupertraitImpl = "missing_supertrait_impl", Error, ["trait", "supertrait", "type"];
    /// A trait is its own supertrait (through others too).
    CyclicSupertrait = "cyclic_supertrait", Error, ["name"];
    /// An `impl` has a method the trait does not have. Arguments `trait` and `name`.
    UnknownImplMethod = "unknown_impl_method", Error, ["trait", "name"];
    /// The parameter or return types of a method of an `impl` differ from the trait's. Argument `name`.
    ImplSignatureMismatch = "impl_signature_mismatch", Error, ["name"];
    /// An `impl` for a type that cannot have one. Arguments `type` and `reason` (`type`; `type_args`: type arguments
    /// other than the impl's parameters; `inherent`: an inherent impl outside the type's module).
    InvalidImplTarget = "invalid_impl_target", Error, ["type", "reason"];
    /// An `impl` of a trait that a type's shape decides (`Key`, `Serializable`). Argument `type`.
    StructuralTraitImpl = "structural_trait_impl", Error, ["type"];
    /// The right-hand or `Output` type of an operator trait is one that cannot be there (a function type, `dyn`, and so
    /// on). Argument `type`.
    InvalidOperatorType = "invalid_operator_type", Error, ["type"];
    /// An `impl` outside the module of the type and of the trait. Arguments `trait` and `type`.
    OrphanImpl = "orphan_impl", Error, ["trait", "type"];
    /// A second `impl` of the same trait for the same type. Arguments `trait` and `type`.
    DuplicateImpl = "duplicate_impl", Error, ["trait", "type"];
    /// `dyn` of a trait that cannot be one. Arguments `trait` and `reason` (`self_type`, `associated_fn`,
    /// `generic_method`, `associated_type`, `operator`: an operator trait, `structural`: `Key` or `Serializable`).
    InvalidDyn = "invalid_dyn", Error, ["trait", "reason"];
    /// A type pattern on a value that is not `dyn`, or of a type that does not implement the trait or has type parameters. Argument `type`.
    DynPatternType = "dyn_pattern_type", Error, ["type"];
    /// A private declaration (written without `pub`) of another module was used. Arguments `name`, and `decl_module`,
    /// `decl_line` and `decl_col` (where `pub` would go; absent when the declaration is not in a script).
    PrivateItem = "private_item", Error, ["name", "vis", "decl_module", "decl_line", "decl_col"];
    /// A private field (written without `pub`) of a `struct` declared in another module was used. Arguments `type`,
    /// `field`, and `decl_module`, `decl_line` and `decl_col` (as for `private_item`).
    PrivateField = "private_field", Error, ["type", "field", "vis", "decl_module", "decl_line", "decl_col"];
    /// `pub` was written before something that cannot be `pub`. Argument `what`.
    PubNotAllowed = "pub_not_allowed", Error, ["what"];
    /// The removed word `private` was written (declarations are private unless written with `pub`).
    PrivateRemoved = "private_removed", Error, [];
    /// `pub(…)` with something other than `crate`, `super`, `self` or `in` and a path starting with `crate`, `self` or
    /// `super` in the parentheses.
    InvalidVisibility = "invalid_visibility", Error, [];
    /// The path of `pub(in path)` (or `pub(super)`) is not a module the declaration is in. Argument `path`.
    VisibilityNotAncestor = "visibility_not_ancestor", Error, ["path"];
    /// Expressions are nested too deeply. Argument `limit`.
    TooDeep = "too_deep", Error, ["limit"];
    /// An expression has too many terms (its chain is too long). Argument `limit`.
    ExprTooLong = "expr_too_long", Error, ["limit"];
    /// A type is nested too deeply. Argument `limit`.
    TypeTooDeep = "type_too_deep", Error, ["limit"];
    /// A line ends where more was expected.
    UnexpectedEol = "unexpected_eol", Error, [];
    /// Blocks are nested too deeply. Argument `limit`.
    BlockTooDeep = "block_too_deep", Error, ["limit"];
    /// One label or `fn` uses too many registers (local variables and temporaries) (the register backend). Argument `limit`.
    TooManyRegisters = "too_many_registers", Error, ["limit"];
    /// An operation that cannot be used on this type. Arguments `op` (the operator, such as `+`, `<`, `-`, `+=`), `type`
    /// (the type of the operand).
    InvalidOperation = "invalid_operation", Error, ["op", "type"];
    /// A declaration that cannot be written inside a label (such as `save var`). Argument `what` (the first word).
    DeclarationNotAllowed = "declaration_not_allowed", Error, ["what"];
    /// `break` / `continue` outside a loop. Argument `what` (`break` or `continue`).
    OutsideLoop = "outside_loop", Error, ["what"];
    /// A variable was declared with the same name as a built-in function (warning). Argument `name`.
    ShadowedBuiltin = "shadowed_builtin", Warning, ["name"];
    /// A `use` is written after other declarations.
    ImportNotFirst = "import_not_first", Error, [];
    /// The old form `import` was written (write `use`).
    LegacyImport = "legacy_import", Error, [];
    /// A name inside a module, package or type was reached with `.`. Arguments `written` (as written) and `suggestion` (the
    /// form with `::`).
    LegacyPathDot = "legacy_path_dot", Error, ["written", "suggestion"];
    /// An old function of the package `math` that became a method of the number types. Arguments `name` (the old name)
    /// and `suggestion` (the new form).
    LegacyMathFunction = "legacy_math_function", Error, ["name", "suggestion"];
    /// An operator trait (`Add`, …) was written as a constraint without its result type (`Add<Output = T>`). Argument
    /// `trait`.
    OperatorTraitConstraint = "operator_trait_constraint", Error, ["trait"];
    /// An `infix fn` without exactly two parameters without defaults and a return type, or named with a contextual word.
    /// Argument `name`.
    InvalidInfixFn = "invalid_infix_fn", Error, ["name"];
    /// A `const fn` where it cannot be written. Arguments `name` and `reason` (`trait`, `type_params`).
    InvalidConstFn = "invalid_const_fn", Error, ["name", "reason"];
    /// The body of a `const fn` uses something that cannot be computed as a constant. Arguments `what` (`fn`, `command`,
    /// `builtin`, `variable`, `trait`, `fn_value`) and `name`.
    ConstFnViolation = "const_fn_violation", Error, ["what", "name"];
    /// A type argument that the package of a type does not accept (`store::Table<int>`). Arguments `name` (the type),
    /// `type` (the type argument), `reason` (`not_struct`, `generic`, `missing_field`) and `field` (for `missing_field`,
    /// as `id: int`; otherwise empty).
    InvalidTypeArg = "invalid_type_arg", Error, ["name", "type", "reason", "field"];
    /// A `break value` that cannot leave its loop, or a `loop` expression left without a value. Argument `reason`
    /// (`while`, `for`, `stmt`, `missing`, `none`).
    InvalidBreakValue = "invalid_break_value", Error, ["reason"];
    /// `break` or `continue` without a label, or `continue 'label`, directly inside a labeled block. Argument `what`.
    UnlabeledBreakInBlock = "unlabeled_break_in_block", Error, ["what"];
    /// Two variants of an `enum` with the same discriminant. Arguments `name` (the later variant), `value`.
    DuplicateDiscriminant = "duplicate_discriminant", Error, ["name", "value"];
    /// A name brought by two `use … ::*` (and not declared or named in an `use` in the module). Arguments `name`,
    /// `candidates` (the full paths).
    AmbiguousName = "ambiguous_name", Error, ["name", "candidates"];
    /// A range without an end where it cannot be written (only in the index of a `list` slice and in patterns).
    OpenRangeNotAllowed = "open_range_not_allowed", Error, [];
    /// A `char` literal with more than one `char` (`'ab'`). Argument `text` (what was written between the quotes).
    CharLiteralTooLong = "char_literal_too_long", Error, ["text"];
    /// Type aliases that stand for each other. Argument `name`.
    CyclicTypeAlias = "cyclic_type_alias", Error, ["name"];
    /// A function that is not marked infix was called as `left name right`. Argument `name`.
    NotInfix = "not_infix", Error, ["name"];
    /// A built-in name that makes values (`Some`, `None`, `Ok`, `Err`) names a variable, label, `fn` or variant. Argument
    /// `name`.
    BuiltinName = "builtin_name", Error, ["name"];
    /// A command that only the source of its package may call was called from elsewhere. Argument `name`.
    InternalCommand = "internal_command", Error, ["name"];
    /// The source of a package declares something it cannot (a variable, a text line, a choice or a text ID). Arguments
    /// `package` and `what`.
    InvalidPackageSource = "invalid_package_source", Error, ["package", "what"];
    /// A string the host does not allow was written for a parameter with allowed values. Arguments `value`, `command` and
    /// `param`, and `suggestions` if there are close values.
    ValueNotAllowed = "value_not_allowed", Error, ["value", "command", "param"];
    /// Something other than a string literal was written for a parameter with allowed values, or other than a `map` literal
    /// with string-literal keys for a parameter with allowed keys. Arguments `command` and `param`.
    LiteralRequired = "literal_required", Error, ["command", "param"];
    /// A key not allowed for the value of the deciding parameter was written in a `map` parameter with allowed keys.
    /// Arguments `key`, `value`, `command` and `param`, and `suggestions` if there are close keys.
    KeyNotAllowed = "key_not_allowed", Error, ["key", "value", "command", "param"];
    /// An integer constant out of the range the host gave a parameter or a field ([`crate::Registry::param_range`],
    /// [`crate::Registry::field_range`]). Arguments `value`, `command` and `param` (for a field, the type and the field),
    /// and `range`.
    ValueOutOfRange = "value_out_of_range", Error, ["value", "command", "param", "range"];
    /// A module that does not exist. Argument `name`, and `suggestions` if there are close names (up to 3, closest
    /// first).
    UnknownModule = "unknown_module", Error, ["name", "suggestions"];
    /// A package is written where a module is needed (the target of `jump`, and so on). Argument `name`.
    UnexpectedPackage = "unexpected_package", Error, ["name"];
    /// The module or package of an `use` path exists, but its last word names nothing there. Argument `name`, and
    /// `suggestions` if there are close names.
    UnknownItem = "unknown_item", Error, ["name", "suggestions"];
    /// The type of `use Type::*` or `use Type::Variant` is not an `enum`. Argument `name`.
    NotAnEnum = "not_an_enum", Error, ["name"];
    /// A module that is not `use`d was used. Arguments `name` and `path` (what to write in the `use`: `std::text` for a
    /// package), and `via` (the module that passes a package on) when the path reaches a package through a re-export,
    /// where `yomi fix` adds no `use`.
    ModuleNotImported = "module_not_imported", Error, ["name", "path", "via"];
    /// Module names collide. Argument `name`.
    DuplicateModule = "duplicate_module", Error, ["name"];
    /// A file name names a DSL that does not exist (`name.dsl.yomi`). Argument `name` (the DSL name).
    UnknownDsl = "unknown_dsl", Error, ["name"];
    /// A dialect has no converter in the options. Argument `name` (the dialect).
    DialectConverterMissing = "dialect_converter_missing", Error, ["name"];
    /// A dialect file is used without the feature `unstable-dialect`. Argument `name` (the dialect).
    DialectFeatureDisabled = "dialect_feature_disabled", Error, ["name"];
    /// A dialect file is given to the formatter of core sources. Argument `name` (the dialect).
    DialectNotFormattable = "dialect_not_formattable", Error, ["name"];
    /// A dialect's converter module reaches, through `use`, the module of a file in that dialect. Arguments `dialect`,
    /// `module`.
    DialectCycle = "dialect_cycle", Error, ["dialect", "module"];
    /// A dialect file cannot be lowered. Arguments `dialect`, `reason` (`reserved_name`, `converter_not_found`,
    /// `no_lower`, `runtime_error`, `bad_result` or `lines_mismatch`) and `detail` (the runtime error's name for
    /// `runtime_error`, empty otherwise).
    DialectFailed = "dialect_failed", Error, ["dialect", "reason", "detail"];
    /// A problem reported by a dialect's converter (`dialect::Problem`). Arguments `dialect`, `message`.
    DialectError = "dialect_error", Error, ["dialect", "message"];
    /// A warning reported by a dialect's converter (`dialect::Problem` with the severity `Warning`). Arguments
    /// `dialect`, `message`.
    DialectWarning = "dialect_warning", Warning, ["dialect", "message"];
    /// A `script` line of a block embedding that is not `script name {` or `script {` ending the line.
    InvalidEmbedHead = "invalid_embed_head", Error, [];
    /// A block embedding with no `}` line at the indentation of its `script` line.
    UnclosedEmbed = "unclosed_embed", Error, [];
    /// A block embedding inside an embedding or in a script DSL file.
    EmbedNotAllowed = "embed_not_allowed", Error, [];
    /// Script syntax (plain lines, quote lines, stable IDs, `「text」` options) in a core language file (warning; it is
    /// compiled as in a script file). Argument `what` (`plain`, `quote`, `id` or `choice_text`).
    ScriptSyntaxInCore = "script_syntax_in_core", Error, ["what"];
    /// A form only Rust has (`mod`, `static`, `extern crate`, an attribute, a macro, `unsafe`, a lifetime, `Box`). Arguments
    /// `what` (`mod`, `static`, `extern_crate`, `attribute`, `macro`, `unsafe`, `lifetime` or `box`) and `name` (what was
    /// written, such as `println!` or `#[derive]`). The text shows how to write it in Yomi.
    RustOnlySyntax = "rust_only_syntax", Error, ["what", "name"];
    /// `foreign_syntax`: a form of another language (`await h`, `var x = 1`, `elif`, `a and b`, …).
    ForeignSyntax = "foreign_syntax", Error, ["what", "new"];
    /// A module name is not a valid identifier. Argument `name`.
    InvalidModuleName = "invalid_module_name", Error, ["name"];
    /// A module's own name was written as the head of a path inside the module (`main::score` in `main`). Argument
    /// `name` (the module's own name).
    OwnModulePath = "own_module_path", Error, ["name"];
    /// The name an `use` gives is a built-in type name (it would hide `fixed::MAX` and the like; give another name with
    /// `as`). Arguments `name` (the name the `use` gives) and `path` (the path written in the `use`).
    ImportHidesBuiltinType = "import_hides_builtin_type", Error, ["name", "path"];
    /// An alias was given with `as` to the `use` of a package. Argument `name` (the package name).
    PackageAlias = "package_alias", Error, ["name"];
    /// A name used by an `use` collides with a name already `use`d (an alias can be given with `as`). Argument `name`.
    DuplicateImport = "duplicate_import", Error, ["name"];
    /// `use`d but not used (warning). Argument `name` (the path written in the `use`).
    UnusedImport = "unused_import", Warning, ["name"];
    /// A local variable declared with `let` is never read (warning). Argument `name`.
    UnusedVariable = "unused_variable", Warning, ["name"];
    /// A name declared with `mut` is never rewritten (warning). Argument `name`.
    UnusedMut = "unused_mut", Warning, ["name"];
    /// A `jump` to a label that has parameters or a return type (it can only be called with `call`). Argument `name`.
    JumpToCallableLabel = "jump_to_callable_label", Error, ["name"];
    /// A `jump` inside a label that has a return type (it could no longer return a value to the caller). Argument `name`
    /// (the name of that label).
    JumpInReturningLabel = "jump_in_returning_label", Error, ["name"];
    /// A `call` in the middle of an expression (it can only be written on the right-hand side of `let` or `=`, or as a
    /// statement).
    CallInExpression = "call_in_expression", Error, [];
    /// A `spawn` in the middle of an expression (like `call`, it can only be written on the right-hand side of `let` or
    /// `=`, or as a statement).
    SpawnInExpression = "spawn_in_expression", Error, [];
    /// A `spawn` of a label that takes a block (a block cannot run in another fiber). Argument `name`.
    SpawnYieldsLabel = "spawn_yields_label", Error, ["name"];
    /// A `select` with both an `else` arm and an arm that waits at a stop command (the `else` would always be chosen).
    SelectElseWithCommand = "select_else_with_command", Error, [];
    /// `join_next` on a `list` that is not a local variable or a field of one.
    JoinNextNotLocal = "join_next_not_local", Error, [];
    /// The name of a label that takes a block, used as a value. Argument `name`.
    LabelNotValue = "label_not_value", Error, ["name"];
    /// A `join` or `recv` in the middle of an expression (it waits, so it can only be written where a stop point can).
    /// Argument `what`.
    WaitInExpression = "wait_in_expression", Error, ["what"];
    /// A statement that a `defer` body cannot hold (one that stops, moves away or leaves the body). Argument `what`.
    NotAllowedInDefer = "not_allowed_in_defer", Error, ["what"];
    /// Tried to receive the value of a label that has no return type. Argument `name`.
    CallWithoutValue = "call_without_value", Warning, ["name"];
    /// A label with a return type may reach its end without `return`. Argument `name`.
    MissingReturn = "missing_return", Error, ["name"];
    /// A `return` without a value in a label with a return type. Argument `expected` (the type name).
    MissingReturnValue = "missing_return_value", Error, ["expected"];
    /// A `return` with a value in a label without a return type.
    UnexpectedReturnValue = "unexpected_return_value", Error, [];
    /// A label that is never `call`ed and does not end with `jump` / `return` / `end` (warning). Argument `name`.
    LabelFallsThrough = "label_falls_through", Warning, ["name"];
    /// A label named `start` that is the start label cannot be started as it is: it has a parameter without a default
    /// (`reason` is `arguments`) or takes a block (`yields`) (warning). Arguments `name` and `reason`.
    StartLabelNotStartable = "start_label_not_startable", Warning, ["name", "reason"];
    /// The `「` of a quote line or an option is not closed by `」` (quote lines with an identity, and option texts).
    UnterminatedQuote = "unterminated_quote", Error, [];
    /// A bracket of an expression is not closed by the end of the file or the limit of continuation lines. Argument `open`.
    UnclosedBracket = "unclosed_bracket", Error, ["open"];
    /// In a quote line with an identity, characters other than spaces and a stable ID follow `」`.
    TextAfterQuote = "text_after_quote", Error, [];
    /// An option with `once` has no stable ID.
    OnceWithoutId = "once_without_id", Error, [];
    /// A `choice` with no options.
    EmptyChoice = "empty_choice", Error, [];
    /// A versioned name (`v2::…`) written outside the `migrations` module. Argument `name`.
    SchemaNameOutsideMigrations = "schema_name_outside_migrations", Error, ["name"];
    /// A frozen schema file with a wrong file name or header. Argument `path`.
    InvalidSchemaFile = "invalid_schema_file", Error, ["path"];
    /// More than one save migration file. Argument `path` (the second file).
    DuplicateMigrations = "duplicate_migrations", Error, ["path"];
    /// The save migration file is not directly under the project root. Argument `path`.
    MisplacedMigrations = "misplaced_migrations", Error, ["path"];
    /// A save migration file or frozen schema with the old name (`migrations.yomi`, `schema/vN.yomi`). Argument `path`.
    LegacyMigrationFile = "legacy_migration_file", Error, ["path"];
    /// The content of a frozen schema does not match its recorded hash. Argument `version`.
    SchemaHashMismatch = "schema_hash_mismatch", Error, ["version"];
    /// Two `migrate` blocks of the same version. Argument `version`.
    DuplicateMigrate = "duplicate_migrate", Error, ["version"];
    /// A `migrate` version below 2. Argument `version`.
    InvalidMigrateVersion = "invalid_migrate_version", Error, ["version"];
    /// A wrong `min_save_version` (out of range, repeated, not first). Argument `version`.
    InvalidMinSaveVersion = "invalid_min_save_version", Error, ["version"];
    /// A name not in the schema of that version. Arguments `name`, `version`, and `suggestions` if there are close names.
    UnknownSchemaName = "unknown_schema_name", Error, ["name", "version", "suggestions"];
    /// A `rename` between a `save var` and a `persistent var`. Argument `name`.
    MigrateKindMismatch = "migrate_kind_mismatch", Error, ["name"];
    /// A written type differs from the schema's type. Arguments `name`, `expected`, `found`.
    MigrateTypeMismatch = "migrate_type_mismatch", Error, ["name", "expected", "found"];
    /// The old and new variables of a `rename` have different types. Arguments `name`, `expected` (the old variable's
    /// type), `found` (the new variable's type).
    RenameTypeMismatch = "rename_type_mismatch", Error, ["name", "expected", "found"];
    /// The same variable handled twice in one `migrate`. Argument `name`.
    DuplicateMigrateTarget = "duplicate_migrate_target", Error, ["name"];
    /// The field a `drop` discards is also in the new type, without a default value. Argument `name`.
    MissingFieldDefault = "missing_field_default", Error, ["name"];
    /// A `convert type` names a type that has type parameters without its type arguments. Argument `name`.
    ConvertTypeNeedsArgs = "convert_type_needs_args", Error, ["name"];
    /// A `convert type` names a type that holds itself. Argument `name`.
    ConvertTypeRecursive = "convert_type_recursive", Error, ["name"];
    /// Something not allowed in a conversion expression. Argument `what`.
    MigrateImpureExpr = "migrate_impure_expr", Error, ["what"];
    /// A needed frozen schema is missing. Argument `version`.
    MissingFrozenSchema = "missing_frozen_schema", Error, ["version"];
    /// A needed `migrate` block is missing. Argument `version`.
    MissingMigrate = "missing_migrate", Error, ["version"];
    /// A package's `migrations` or frozen schema names a variable, a type or a module of another package (each package
    /// migrates only its own). Arguments `name` and `package` (the package of the name; `crate` for the root package).
    MigrateForeignPackage = "migrate_foreign_package", Error, ["name", "package"];
    /// A variable whose type changed is not handled by `migrate` (warning). Arguments `name`, `version`.
    UnhandledTypeChange = "unhandled_type_change", Warning, ["name", "version"];
    /// The schema changed after the latest freeze but there is no newer `migrate` (warning). Argument `version`.
    SchemaChangedSinceFreeze = "schema_changed_since_freeze", Warning, ["version"];
    /// An identity with the same name exists in multiple `use`d modules. Arguments `name`, `candidates` (a list of
    /// `module.name`).
    AmbiguousIdentity = "ambiguous_identity", Error, ["name", "candidates"];
    /// A plain line where an undeclared name is followed by `「`, and there is an identity with a close spelling (warning).
    /// Arguments `name`, `suggestions`.
    IdentityTypo = "identity_typo", Warning, ["name", "suggestions"];
    /// The string literal passed to `seen` is not the position of an existing stop point (warning). Argument `position`.
    UnknownPosition = "unknown_position", Warning, ["position"];
    /// The string literal passed to `visited` is not an existing label (warning). Argument `label`.
    UnknownLabelLiteral = "unknown_label_literal", Warning, ["label"];
    /// A use that does not fit the kind of call. Arguments `name`, `kind` (`effect`, `query`, `stop`, `fn`) and `reason`:
    /// `query_with_at` (a query command written with `@`), `select_arm` (a `select` arm that is not a stop
    /// command), `needs_at` (an effect or stop command called inside an
    /// expression without `@`), `mid_expr` (an `@` call in the middle of an expression) or `compound_assign` (an `@` call
    /// on the right-hand side of a compound assignment).
    InvalidCommandUse = "invalid_command_use", Error, ["name", "kind", "reason"];
    /// A plain line that looks like a call missing its `@` (a callable `fn`, or an effect or stop command). Argument `name`.
    PossibleMissingAt = "possible_missing_at", Warning, ["name"];
    /// A plain line that looks like a statement with a typing mistake (a variable followed by an operator, or a word close
    /// to a reserved word). Arguments `name` (the first word), `suggestions` (the close reserved words).
    PossibleMistypedStatement = "possible_mistyped_statement", Warning, ["name", "suggestions"];
    /// An assignment written `x =+ 1` or `x =- 1` (the sign right after `=`, then a space): it assigns `+1` or `-1`.
    /// Arguments `written` (`=+`) and `new` (`+=`).
    SuspiciousAssignment = "suspicious_assignment", Warning, ["written", "new"];
    /// `possible_missing_dollar`: a string literal has `{name}` where `name` is a variable (`${name}` embeds it).
    PossibleMissingDollar = "possible_missing_dollar", Warning, ["name"];
    /// A call statement of a stop command written without `@` in a core language file. Argument `name`.
    StopCallWithoutAt = "stop_call_without_at", Warning, ["name"];
    /// What follows `@` is not a call (`name(`, `path::name(` or `receiver.method(`).
    ExpectedCallAfterAt = "expected_call_after_at", Error, [];
    /// An argument of a call is followed by neither `,` nor `)`. Argument `found`.
    ExpectedArgSeparator = "expected_arg_separator", Error, ["found"];
    /// The type of an argument of a call does not match. Arguments `name` (the callee), `arg` (the parameter's name or
    /// position), `expected` and `found`.
    ArgTypeMismatch = "arg_type_mismatch", Error, ["name", "arg", "expected", "found"];
    /// Assignment to a `read_only` variable. Argument `name` (`package.variable`).
    AssignToReadOnly = "assign_to_read_only", Error, ["name"];
    /// A `match` does not cover all values. Arguments `missing` (a list of missing patterns, such as `None`, `Dir::South`,
    /// `_`) and `arms` (the same patterns as written at this place: the form of the file, with the types as written
    /// there; for adding them as arms).
    NonExhaustiveMatch = "non_exhaustive_match", Error, ["missing", "arms"];
    /// The same variable had `.number` written on it three or more times in one body (the third; warning). Argument `name`.
    RepeatedTupleIndex = "repeated_tuple_index", Warning, ["name"];
    /// An arm of a `match` is hidden by an earlier arm and is never chosen (warning).
    UnreachablePattern = "unreachable_pattern", Warning, [];
    /// A field the type does not have. Arguments `name` (the field name), `type` (the type name), and `suggestions` if there
    /// are close names.
    UnknownField = "unknown_field", Error, ["name", "type", "suggestions"];
    /// A variant the type does not have. Arguments `name` (the variant name), `type` (the type name), and `suggestions` if
    /// there are close names.
    UnknownVariant = "unknown_variant", Error, ["name", "type", "suggestions"];
    /// `::name` is written after a value, not a type. Arguments `name` (the name after `::`) and `type` (the value as
    /// written).
    PathAfterValue = "path_after_value", Error, ["name", "type"];
    /// A struct literal is missing a field. Arguments `name` (the field name), `type` (the type name).
    MissingField = "missing_field", Error, ["name", "type"];
    /// The same field is written twice (in a struct declaration or literal). Argument `name`.
    DuplicateField = "duplicate_field", Error, ["name"];
    /// A type that contains itself (directly or through other types). Argument `name` (the type name).
    RecursiveType = "recursive_type", Error, ["name"];
    /// An expression whose type cannot be decided (`[]` or `None` without a type annotation). Add a type annotation
    /// (`let xs: list<int> = []`).
    CannotInferType = "cannot_infer_type", Error, [];
    /// A method the type does not have. Arguments `name` (the method name), `type` (the name of the receiver's type).
    UnknownMethod = "unknown_method", Error, ["name", "type", "suggestions"];
    /// More than one visible function can be called with the method syntax `x.f()`. Arguments `name` (the method name),
    /// `candidates` (`module.name` of each).
    AmbiguousMethod = "ambiguous_method", Error, ["name", "candidates"];
    /// `?` was written outside the body of a `fn` that returns an `Option`: in a label, a lambda or an initial value.
    QuestionOutsideFn = "question_outside_fn", Error, [];
    /// `?` was written in a function whose return type does not fit it. Arguments `name` (the name of the `fn` or label)
    /// and `reason` (`fn`, `lambda` or `label`).
    QuestionReturnType = "question_return_type", Error, ["name", "reason"];
    /// `?` on a `Result` whose error type is not the error type of the return type, and that type does not implement
    /// `From` of it. Arguments `from` (the error type of the value) and `to` (the error type of the return type).
    QuestionNoFrom = "question_no_from", Error, ["from", "to"];
    /// An `impl` that another one already covers: `impl Into<B> for A` beside `impl From<A> for B`, or `From` of a type
    /// for itself. Arguments `trait` and `type`.
    ConflictingImpl = "conflicting_impl", Error, ["trait", "type"];
    /// The `else` block of `let … else` can reach its end instead of leaving.
    LetElseNotDiverging = "let_else_not_diverging", Error, [];
    /// A `fn` or label returning `!` can return or reach its end.
    NeverReturns = "never_returns", Error, ["name"];
    /// `!` written where a type other than a return type is expected.
    MisplacedNeverType = "misplaced_never_type", Error, [];
    /// A `let` in a condition that is not a term of the outermost `&&` of an `if` or `while` condition (inside `( )`, a
    /// term of `||`, or in the middle of an expression).
    InvalidLetCondition = "invalid_let_condition", Error, [];
    /// A destructuring `let` without `else` has a pattern that may not match.
    RefutablePattern = "refutable_pattern", Error, ["reason"];
    /// An `if` written as an expression has no `else`.
    IfWithoutElse = "if_without_else", Error, [];
    /// A value block does not end with an expression.
    ValueBlockWithoutValue = "value_block_without_value", Error, [];
    /// A statement that can stop (or `jump`, `end`) was written in a value block. Argument `what` (as in `not_allowed_in_fn`).
    NotAllowedInValueBlock = "not_allowed_in_value_block", Error, ["what"];
    /// A block argument is written for a parameter whose type is neither `list` nor a function type. Arguments `name` (the
    /// callee) and `type`.
    BlockArgumentType = "block_argument_type", Error, ["name", "type"];
    /// A collecting block argument has parameters (`{ a =>`). Argument `name` (the callee).
    BlockParamsNotAllowed = "block_params_not_allowed", Error, ["name"];
    /// A collecting block that can stop is written where its call is not the whole of a statement. Argument `what` (as in
    /// `not_allowed_in_fn`).
    StopInBlockArgument = "stop_in_block_argument", Error, ["what"];
    /// An expression line that is not collected (not the last item of a function block, or a line of a value block).
    UnusedBlockValue = "unused_block_value", Error, [];
    /// A `..` line is written outside a collecting block (in a function block or a value block).
    SpreadOutsideCollect = "spread_outside_collect", Error, [];
    /// A block argument over several lines in the right-hand side of `let … else`, not in `( )`. Argument `name` (the
    /// callee).
    BlockArgumentInHead = "block_argument_in_head", Error, ["name"];
    /// `Name { … }` whose contents do not fit what the name refers to: a struct literal for a type, a block argument for
    /// anything else. Arguments `name` and `expected` (`struct` or `block`).
    BraceKindMismatch = "brace_kind_mismatch", Error, ["name", "expected"];
    /// `yield` in a label that does not take a block.
    YieldOutsideYieldsLabel = "yield_outside_yields_label", Error, [];
    /// A call without a block of a label that takes one. Argument `name`.
    MissingLabelBlock = "missing_label_block", Error, ["name"];
    /// A block on the call of a label that does not take one. Argument `name`.
    UnexpectedLabelBlock = "unexpected_label_block", Error, ["name"];
    /// `jump`, `return`, `yield`, or a `break` / `continue` that leaves it, in the block of a label call. Argument `what`.
    NotAllowedInLabelBlock = "not_allowed_in_label_block", Error, ["what"];
    /// The alternatives of a `|` pattern do not bind the same names with the same types. Argument `name`.
    OrPatternBindings = "or_pattern_bindings", Error, ["name"];
    /// `const` declarations refer to each other in a cycle. Argument `names`.
    ConstCycle = "const_cycle", Error, ["names"];
    /// Computing a `const` fails with a runtime error. Argument `error` (the runtime error code).
    ConstEvalFailed = "const_eval_failed", Error, ["error"];
    /// A `const` was assigned or updated. Argument `name`.
    AssignToConst = "assign_to_const", Error, ["name"];
    /// A local variable or parameter declared without `mut` was rewritten. Arguments `name`, and `decl_line` and
    /// `decl_col` (where the name is declared, where `mut` goes).
    AssignToImmutable = "assign_to_immutable", Error, ["name", "decl_line", "decl_col"];
    /// The value of a method that sorts, reverses or removes duplicates in place (`xs.sort()`) was used; it gives no value.
    /// Arguments `method` and `new` (the method that gives a new list, such as `sorted`).
    LegacySortValue = "legacy_sort_value", Error, ["method", "new"];
    /// A variant of an `enum` written without its type in a pattern of a core language file (warning). Arguments `name`
    /// (the variant), `type` (the type as it can be written there) and `expected` (`type::name`).
    UnqualifiedVariantPattern = "unqualified_variant_pattern", Warning, ["name", "type", "expected"];
    /// A lambda body assigned or updated one of its parameters or a captured variable. Argument `name`.
    AssignInLambda = "assign_in_lambda", Error, ["name"];
    /// A parameter that rewrites the caller's place (`&mut`) was given an argument without `&mut`. Arguments `name` (the
    /// callee) and `arg` (the parameter's name, or its position counted from 1).
    MutRefRequired = "mut_ref_required", Error, ["name", "arg"];
    /// `&mut` was written for a parameter that does not rewrite a place, or where no parameter is. Arguments `name` and `arg`.
    UnexpectedMutRef = "unexpected_mut_ref", Error, ["name", "arg"];
    /// After `&mut`, or as the receiver of a method that takes `&mut self`, an expression that is not a place. Argument `name`
    /// (the callee).
    MutRefNotPlace = "mut_ref_not_place", Error, ["name"];
    /// Overlapping places are rewritten together. Arguments `name` (the variable the places start from), `what` (`call`: one
    /// call passes them with `&mut` twice; `head`: the place that a `for` over `&mut` goes over is written in its body, or a
    /// name bound by `if let`, `while let` or `match` on a `&mut` place is used after the place is written).
    MutRefConflict = "mut_ref_conflict", Error, ["name", "what"];
    /// A statement that can stop in the body of `for`, `if let`, `while let` or `match` over a `&mut` place. Argument `what`.
    StopInMutHead = "stop_in_mut_head", Error, ["what"];
    /// Warning: a change to a variable that holds a copy of a place, which nothing reads after it. Arguments `name` (the
    /// variable), `place` (the place).
    LostUpdate = "lost_update", Warning, ["name", "place"];
    /// `&mut` on a parameter that cannot have it. Argument `what` (`label` or `default`).
    InvalidMutRef = "invalid_mut_ref", Error, ["what"];
    /// A `list` method that needs ordered or summable elements (`sort`, `sort_by`, `min_by`, `max_by`, `sum`) was used with a
    /// type that is not `int`, `float`, `str` or `bool` (`sum`: `int` or `float`). Arguments `method` and `type` (the type of
    /// the elements, or of the keys for `sort_by`, `min_by` and `max_by`).
    UnsupportedElementType = "unsupported_element_type", Error, ["method", "type"];
    /// A tuple with 1, 0, or more than 12 elements (in a type, an expression or a pattern). Argument `len`.
    InvalidTuple = "invalid_tuple", Error, ["len"];
    /// The number of a tuple element is out of range. Arguments `index` and `len`.
    TupleIndexOutOfRange = "tuple_index_out_of_range", Error, ["index", "len"];
    /// A type that cannot be a `map` key (`float`, `list`, `map`, `Option`, and `struct`s and `enum`s containing them).
    /// Argument `type` (the name of the type written as the key).
    InvalidMapKey = "invalid_map_key", Error, ["type"];
    /// An integer literal used as a `float` that a `float` cannot hold exactly (its absolute value is over 2^53).
    /// Argument `value` (the literal).
    IntLiteralNotExact = "int_literal_not_exact", Error, ["value"];
    /// A literal used as a `fixed` that is out of the range of `fixed`. Argument `value` (the literal).
    FixedLiteralOutOfRange = "fixed_literal_out_of_range", Error, ["value"];
    /// The value of `let { ... } = expr` is not a `struct`. Argument `type` (the type of the value).
    DestructureNotStruct = "destructure_not_struct", Error, ["type"];
    /// A statement that cannot be written inside a `fn` (quote lines, plain lines, `choice`, `jump`, `call`, `end`, and
    /// effect and stop commands). Argument `what` (`plain`, `quote`, `choice`, `jump`, `call`, `end`; for commands, the name
    /// with `@`, such as `@audio::play`).
    NotAllowedInFn = "not_allowed_in_fn", Error, ["what"];
    /// Tried to write to a `save var`, a `persistent var` or a host-declared variable inside a `fn` (reading is fine).
    /// Argument `name` (the name of the written variable; variables of other modules are `module.name`).
    AssignInFn = "assign_in_fn", Error, ["name"];
    /// An undeclared `fn` (a call `name(...)`, `module.name(...)` or `@name(...)`). Argument `name`, and `suggestions` if
    /// there are close names (up to 3, closest first).
    UnknownFunction = "unknown_function", Error, ["name", "suggestions"];
    /// A text line (plain line, quote line or option text) without a stable ID while `CompileOptions::require_text_ids` is
    /// enabled. Argument `kind` (`plain`, `quote`, `choice`).
    MissingTextId = "missing_text_id", Error, ["kind"];
    /// A command was called by an old name (alias) (warning). Arguments `name` (the old name written), `new` (the current
    /// name).
    DeprecatedCommandName = "deprecated_command_name", Warning, ["name", "new"];
    /// Something that cannot be written in REPL input (section 7.7 of `spec/host/07-repl/`). Argument `what` (`stable_id`,
    /// `once`, `save`, `persistent`, `label`, `jump`, `end`, `return` (outside a `fn`)).
    ReplNotAllowed = "repl_not_allowed", Error, ["what"];
    /// Tried to put a value that cannot be kept in a module variable or a REPL `let`. Arguments `type` (the type name),
    /// `what` (`var`: an iterator; `persistent`: a handle of a flow or channel in a `persistent var`; `lambda`: a lambda;
    /// `repl`: a function value or a handle in a REPL `let`).
    FnNotSaveable = "fn_not_saveable", Error, ["type", "what"];
    /// A stop point inside a loop while a local variable holding an iterator, made outside the loop (or iterated by it), is
    /// still used (warning): a save there keeps an input for each time round the loop. Argument `type`.
    IterHeldInLoop = "iter_held_in_loop", Warning, ["type"];
    /// A `str` method whose unit changed (warning; only with [`crate::CompileOptions::migrate`], for `yomi fix --migrate`):
    /// `len`, `find` and `rfind` count bytes, and `chars` gives `char`s. Arguments `method` and `new` (what it is rewritten
    /// to: `graphemes().count()`, `graphemes()`, `text::find` or `text::rfind`).
    StrUnitChanged = "str_unit_changed", Warning, ["method", "new"];
    /// `break 'name` / `continue 'name` whose label is not on an enclosing loop. Arguments `name`, `suggestions`.
    UnknownLoopLabel = "unknown_loop_label", Error, ["name", "suggestions"];
    /// A range pattern that matches nothing (`5..=1`, `3..3`). Arguments `start`, `end` (the literals written).
    EmptyRangePattern = "empty_range_pattern", Error, ["start", "end"];
    /// A call of a deprecated built-in function (a warning). Arguments `name`, `new` (what to write instead).
    DeprecatedBuiltin = "deprecated_builtin", Warning, ["name", "new"];
    /// A form of the language that is deprecated and will be removed (a warning). Argument `what` (`pub_super`, `pub_self`,
    /// `pub_in`, `scope`, `spawn_block`, `broadcast`, `subscribe`, `lagged`, `select_send`, `select_guard`).
    DeprecatedSyntax = "deprecated_syntax", Warning, ["what"];
    /// A use of a declaration written with `#[deprecated]` (a warning). Arguments `name` (its path), and `note` and
    /// `since` when written.
    DeprecatedItem = "deprecated_item", Warning, ["name", "note", "since"];
    /// `#[deprecated]` or `#[non_exhaustive]` whose form is wrong. Argument `name` (the attribute).
    InvalidAttribute = "invalid_attribute", Error, ["name"];
    /// The same attribute twice on one declaration. Argument `name`.
    DuplicateAttribute = "duplicate_attribute", Error, ["name"];
    /// An attribute where the declaration that follows cannot take it (or no declaration follows). Argument `name`.
    MisplacedAttribute = "misplaced_attribute", Error, ["name"];
    /// A `struct` with `#[non_exhaustive]` made with a literal, or matched without `..`, outside its crate. Argument
    /// `name` (the type).
    NonExhaustiveStruct = "non_exhaustive_struct", Error, ["name"];
    /// The condition of a contract attribute uses something that could change the run (randomness, a rewrite, a host
    /// query command that is not constant, a lambda, a block or `?`). Argument `what` (`random`, `write`, `command`,
    /// `lambda`, `block`, `mut_ref`, `question`) and `name`.
    ContractSideEffect = "contract_side_effect", Error, ["what", "name"];
    /// `old(…)` outside the condition of `#[ensures]`.
    OldOutsideEnsures = "old_outside_ensures", Error, [];
    /// A `#[test]` `fn` or label with parameters, type parameters, a return type, `const` or `yields`. Arguments `name` and
    /// `reason` (`params`, `type_params`, `return`, `const`, `yields`).
    InvalidTestFn = "invalid_test_fn", Error, ["name", "reason"];
    /// The values a label with `#[explore(skip)]` can return cannot be listed: its type is not `()`, `bool` or an `enum`
    /// whose variants carry no data. Arguments `name` (the label) and `type`.
    ExploreSkipReturn = "explore_skip_return", Error, ["name", "type"];
    /// A type has too many parts when its aliases and type arguments are written out, or its default value holds too many
    /// values. Argument `limit`.
    TypeTooLarge = "type_too_large", Error, ["limit"];
    /// The values that constants and initial values make together are too large. Argument `limit` (bytes).
    ConstTooLarge = "const_too_large", Error, ["limit"];
    /// The body of an `impl` of `Display`, `Eq` or `Ord` uses what only the type put in for its type parameter tells (an
    /// associated `fn` or constant, such as `T::default()`). These `impl`s are chosen by the value alone. Arguments
    /// `name` (the type parameter) and `trait`.
    TypeParamUnknown = "type_param_unknown", Error, ["name", "trait"];
}
