# Texts of diagnostics and errors (feature `messages`).

severity-error = error
severity-warning = warning
vm-cost_limit_exceeded = the cost limit (amount of work) for one run was exceeded
vm-interrupted = the run was interrupted
vm-call_depth_exceeded = calls (call or fn) are nested deeper than the call depth limit
vm-value_too_large = a value exceeded the size limit
vm-memory_limit_exceeded = the variables hold more data in total than the size limit allows
vm-index_out_of_range = the list index { $index } is out of range (the list has { $len } items)
vm-key_not_found = the map has no key { $key }
vm-integer_overflow = integer overflow
vm-non_finite_float = a float operation produced a result that is not a number (NaN or infinity)
vm-float_out_of_range = the float does not fit in an int
vm-division_by_zero = division by zero
vm-not_stopped = the script is not stopped
vm-already_stopped = the script is already stopped
vm-fiber-failed = fiber { $fiber } ended by a runtime error (the others go on): { $error }
vm-ended = the script has already ended
vm-poisoned = the script cannot continue after an error
vm-bad_input = the input has the wrong type (expected { $expected }, found { $found })
vm-start_label_not_found = the start label '{ $name }' does not exist
vm-command_missing = the command or variable '{ $name }' used by the program is not registered
vm-command_failed = { $code }
vm-unknown_variable = there is no variable '{ $name }'
vm-unknown_frame = there is no frame { $frame } (it is out of the range of call_stack)
vm-save_too_large = the save is too large to write (the schema table or the payload is 4 GiB or more)
vm-corrupt_program = the compiled program read from bytes is broken: an instruction found a value it cannot work with (read the program again from intact bytes)
vm-requires_failed = the condition { $condition } for entering { $name } does not hold ({ $values })
vm-ensures_failed = the condition { $condition } for returning from { $name } does not hold ({ $values })
vm-invariant_failed = the invariant { $condition } of the module { $name } does not hold ({ $values })
vm-slice_serialize = cannot save the state of the package '{ $name }'
vm-invalid_random_range = the minimum of random ({ $min }) is greater than the maximum ({ $max })
vm-invalid_random_stream = the name of a random stream must be 1 to 64 bytes: '{ $name }'
vm-too_many_random_streams = a VM can hold at most { $limit } named random streams
vm-invalid_clamp_range = the lower bound of clamp ({ $lo }) is greater than the upper bound ({ $hi })
vm-negative_divisor = the divisor of unsigned_rem is negative ({ $n })
vm-negative_exponent = the exponent of pow is negative ({ $exp })
vm-negative_sqrt = cannot take the square root of a negative number ({ $x })
vm-empty_remap_range = the source range of remap is empty (both ends are { $from })
vm-invalid_count = { $method } cannot take the count { $value } ({ $method ->
    [chunks] it needs 1 or more
    [windows] it needs 1 or more
    [step_by] it needs 1 or more
    [rotate_left] it needs 0 or more, up to the number of items
    [rotate_right] it needs 0 or more, up to the number of items
   *[other] it needs 0 or more
})
vm-empty_pattern = { $method } cannot take an empty string
vm-too_many_fibers = at most { $limit } fibers can be alive at the same time
vm-deadlock = { $reason ->
    [self_join] a flow called join on its own handle, so it waits forever (deadlock)
    [recv] every flow waits in join, recv, or send, so none can run (deadlock); fibers { $receiving } wait in recv on a channel that is not closed (close it with close(), for example with defer)
    [recv_main] every flow waits in join, recv, or send, so none can run (deadlock); flows { $receiving } (0 is the main flow) wait in recv on a channel that is not closed (close it with close(), for example with defer)
    [send] every flow waits in join, recv, or send, so none can run (deadlock); fibers { $receiving } wait in send on a full bounded channel (a receiver must recv(); try_send() sends without waiting)
    [send_main] every flow waits in join, recv, or send, so none can run (deadlock); flows { $receiving } (0 is the main flow) wait in send on a full bounded channel (a receiver must recv(); try_send() sends without waiting)
   *[waiting] every flow waits in join, recv, or send, so none can run (deadlock)
}
vm-fiber_not_stopped = fiber { $fiber } is not waiting at a stop point
vm-channel_closed = send on a closed channel
vm-channel_full = bounded channel is full
vm-not_broadcast_channel = subscribe called on a non-broadcast channel
vm-not_implemented = not implemented yet: { $message }
vm-not_implemented-bare = not implemented yet
vm-lambda_not_saveable = a lambda cannot go into the module variable { $name } (only named fns can)
vm-assertion_failed = assertion failed: { $condition }
vm-assertion_failed-message = assertion failed: { $condition }: { $message }
vm-assertion_failed-values = assertion failed: { $condition } (left: { $left }, right: { $right })
vm-assertion_failed-values-message = assertion failed: { $condition }: { $message } (left: { $left }, right: { $right })
vm-answer_out_of_range = the input is out of the range the host allows ({ $place } = { $value }, allowed { $range })
vm-invalid_radix = the radix { $radix } is out of range (2 to 36)
vm-str_index = the byte position { $index } is outside the string or inside a character (the string has { $len } bytes)
vm-invalid_shift = the shift amount { $amount } is out of range (0 to 63; a rotation needs 0 or more)
vm-no_sources = a compiled program read from bytes has no sources, so the REPL and evaluating expressions cannot use it
vm-snapshot_mismatch = the snapshot belongs to a different program
vm-persistent_data = cannot read the persistent data: { $reason }
vm-no_choice_available = no option can be chosen (every 'if' is false or every 'once' option is already chosen)
vm-choice_out_of_range = the choice number { $index } is out of range ({ $count } options)
vm-located = { $message } (in { $label }, line { $line })
vm-located-label = { $message } (in { $label })
std-error-core-state_type_mismatch = the state type of package { $package } does not match
std-error-core-persistent_type_mismatch = the persistent slice type of package { $package } does not match
std-error-core-dep_not_declared = package { $package } does not declare { $dep } in DEPENDS
std-error-core-dep_not_registered = the package { $dep } it depends on is not registered
std-error-core-dep_is_self = a package cannot read itself with dep (use state)
std-error-core-bad_args = the argument types of command { $name } do not match
std-error-core-arg_out_of_range = the argument { $param } of command { $command } is out of its range ({ $value }, allowed { $range })
std-error-core-return_out_of_range = command { $command } returned a value out of its range ({ $value }, allowed { $range })
std-error-core-package_slice_missing = the package state slice is missing
std-error-core-decl_only_function = commands cannot run with a registry made from a declarations file
load-bad_magic = this is not a Yomi file of this kind (save, persistent data or compiled program)
load-unsupported_version = unsupported format version { $version }
load-checksum_mismatch = the file is damaged (checksum mismatch)
load-corrupt = the file is damaged
load-label_not_found = the saved label '{ $name }' does not exist in this script
load-module_mismatch = the save belongs to module '{ $name }', which the script does not have
load-command_missing = the command or variable '{ $name }' used by the script is not registered
load-package_slice = cannot restore the state of the package '{ $name }' from the save
load-save_from_newer_version = the save is from a newer schema version ({ $saved }) than the script ({ $current })
load-save_version_unsupported = the save's schema version ({ $saved }) is too old (the oldest supported is { $min })
load-save_from_newer_version-package = the save is from a newer schema version ({ $saved }) of the package '{ $package }' than this program has ({ $current })
load-save_version_unsupported-package = the save's schema version ({ $saved }) of the package '{ $package }' is too old (the oldest supported is { $min })
load-schema_mismatch = variable types differ between the save and the script: { $vars }
load-migrate_failed = migrating variables failed: { $vars }
load-stop_args_failed = the arguments of the saved stop point could not be rebuilt
load-version_mismatch = the compiled program was written by Yomi { $version }; compile it again with this version
load-registry_mismatch = the compiled program was made with different command and type declarations; compile it again
load-header_checksum_mismatch = the file is damaged (header checksum mismatch)
load-unsupported_flags = the file has unknown flags ({ $flags })
load-unsupported_revision = the file was written by a newer version of yomi (revision { $revision }); update yomi to read it
load-length_mismatch = the file is cut off or has extra bytes at the end
load-position_lost = the position in '{ $label }' could not be kept with this script, so the save was not loaded (the script changed around the saved stop point; load leniently to start a label again)
load-position_lost-locals = the position in '{ $label }' could not be kept with this script, so the save was not loaded (the save has no value for variables used after the stop point: { $locals }; load leniently to start a label again)
decl-error-at = { $message } (at { $path })
decl-error-syntax = the declaration file is not valid JSON (line { $line }, column { $col })
decl-error-too_large = the declaration file is too large
decl-error-too_deep = the declaration file is nested too deeply
decl-error-not_decls = this is not a Yomi declaration file (the format must be "yomi-decls")
decl-error-unsupported_version = unsupported declaration file version { $version }
decl-error-missing_field = a required item is missing
decl-error-wrong_type = the item has the wrong JSON type
decl-error-invalid_type = invalid type name: { $found }
decl-error-invalid_value = the value is not valid
decl-error-registry = the declarations are not a valid registry: { $reason }
decl-error-out_of_range = the value { $value } is out of the range { $range }
vm-decl_only_registry = a registry made from a declaration file cannot run scripts (it is only for checking)
vm-value_too_deep = a value is nested deeper than the limit ({ $limit } levels)
vm-fixed_overflow = the result of a fixed operation is out of the range of fixed
vm-fixed_out_of_range = the result of to_fixed does not fit in the range of fixed
vm-not_idle = a label cannot be started and a fn cannot be called now (`start_label` only while idle, `jump_label` and `call_fn` only while idle or stopped)
vm-entry_not_found = there is no label or fn '{ $name }'
vm-entry_not_callable = '{ $name }' cannot be started or called by the host ({ $reason ->
    [yields] it is a label that takes a block
    [generic] it is a fn with type parameters
    [mut_ref] it is a fn with a parameter that rewrites a place (&mut)
   *[other] { $reason }
})
vm-arg_mismatch = the arguments of '{ $name }' do not match (argument { $position }: expected { $expected }, found { $found })
vm-arg_count = '{ $name }' takes { $expected } argument(s), but { $found } were given
load-decl_only_registry = a registry made from a declaration file cannot load saves (it is only for checking)
text-error-invalid_escape = the translation of { $key } has an escape that cannot be used: { $found }
text-error-invalid_placeholder = the translation of { $key } has an embed that is not ${"{n}"} (n is an integer from 1): { $found }
text-error-missing_tab = the line has no TAB between the key and the translation
text-error-empty_key = the key is empty
text-error-duplicate_key = the key { $key } appears more than once
text-error-unknown_directive = unknown directive: @{ $name } (only @lang is available)
text-issue-missing = no translation for { $key }
text-issue-unused = the translation for { $key } is not used (the script has no such line)
text-issue-stale = the original of { $key } has changed since it was translated
text-issue-bad_number = the translation for { $key } uses ${"{"}{ $number }{"}"} but the original has only { $count } embeds
diag-unexpected_token = unexpected token { $found }{ $found ->
    [as] {" "}(there is no 'as' conversion: write to_int(x), to_float(x) or to_fixed(x))
   *[other] {""}
}
diag-unterminated_string = the string literal is not closed
diag-unterminated_comment = a block comment /* is not closed by */
diag-invalid_escape = invalid escape sequence { $found }
diag-invalid_number = cannot read { $text } as a number
diag-full_width_space = a full-width space appears in code
diag-unknown_name = unknown name '{ $name }'
diag-unknown_name-jumped = {" "}(the variable of that name in the label '{ $jumped_from }' is gone after jump: keep it in a module variable)
diag-unknown_command = there is no fn or command named '{ $name }'{ $name ->
    [print] {" "}(to show text, write @ui::say("…") in a label)
    [println] {" "}(to show text, write @ui::say("…") in a label)
    [max] {" "}(write it as a method: a.max(b))
    [min] {" "}(write it as a method: a.min(b))
   *[other] {""}
}
diag-invalid_command_use = { $reason ->
    [select_arm] a 'select' arm waits at a stop command; '{ $name }' does not stop
    [query_with_at] the query command '{ $name }' is not written with '@'; call it inside an expression, as '{ $name }(…)'
    [needs_at] the { $kind ->
        [stop] stop
       *[other] effect
    } command '{ $name }' cannot be called inside an expression; write '@{ $name }(…)' as a statement, or as the whole right-hand side of 'let' or '=', the whole value of 'return', or the whole subject of a 'match', 'if let' or 'while let' statement
    [mid_expr] { $kind ->
        [fn] '@' cannot be written in the middle of an expression; to use the value of the fn '{ $name }' there, write '{ $name }(…)' without '@'
        [query] '@' cannot be written in the middle of an expression; write the query command '{ $name }' as '{ $name }(…)' without '@'
       *[other] the { $kind ->
        [stop] stop
       *[other] effect
    } command '{ $name }' cannot be called in the middle of an expression; write '@{ $name }(…)' as a statement, or as the whole right-hand side of 'let' or '=', the whole value of 'return', or the whole subject of a 'match', 'if let' or 'while let' statement
    }
    [compound_assign] { $kind ->
        [fn] '@' cannot be written on the right-hand side of a compound assignment such as '+='; write the fn '{ $name }' as '{ $name }(…)' without '@'
        [query] '@' cannot be written on the right-hand side of a compound assignment such as '+='; write the query command '{ $name }' as '{ $name }(…)' without '@'
       *[other] an '@' call ('{ $name }') cannot be the right-hand side of a compound assignment such as '+='; receive the value with 'let' first, then assign
    }
   *[other] an '@' call ('{ $name }') cannot be the right-hand side of a compound assignment such as '+='; receive the value with 'let' first, then assign
}
diag-stop_call_without_at = '{ $name }' stops here; write the call with '@' (`@{ $name }(…)`) so that stopping points can be seen
diag-possible_missing_at = this plain line looks like a call of '{ $name }' without '@'; write '@' to call it, or start the line with '\' to keep it as text
diag-possible_mistyped_statement = this plain line starts with '{ $name }' and looks like a mistyped statement, but it is shown as text; fix the statement, or start the line with '\' to keep it as text
diag-possible_missing_dollar = {"'{"}{ $name }{"}'"} is plain text here; to put the value in, write {"'${"}{ $name }{"}'"}
diag-expected_call_after_at = '@' must be followed by a call: 'name(…)', 'path::name(…)' or 'receiver.method(…)' (the '( )' cannot be omitted)
diag-expected_arg_separator = expected ',' or ')' after an argument, found { $found }
diag-arg_type_mismatch = the argument '{ $arg }' of '{ $name }' has the wrong type (expected { $expected }, found { $found })
diag-assign_to_read_only = '{ $name }' is read-only, so it cannot be assigned to
diag-unknown_label = unknown label '{ $name }'
diag-unknown_type = unknown type '{ $name }'
diag-unknown_type-new = { " " }(write '{ $new }')
diag-unknown_type-advice = { $form ->
    [width] {" "}(integers and floats have one width each: write { $near })
    [set] {" "}(there is no set type: use map<T, ()> or unique on a list)
    [sorted] {" "}(map<K, V> keeps the order of insertion: use it, and sort the keys where the order matters)
    [holder] {" "}(values are held directly: write T instead of { $name }<T>)
    [tuple] {" "}(write a tuple type: (A, B))
    [any] {" "}(there is no type for any value: write an enum of the types it can be, or a type parameter)
    [fn] {" "}(write a function type: fn(A, B) -> R)
   *[type] {""}
}
diag-type_mismatch = type mismatch (expected { $expected }, found { $found })
diag-condition_not_bool = the condition must be bool, but it is { $found }
diag-arg_count = '{ $name }' takes { $expected } argument(s), but { $found } given
diag-unknown_argument = '{ $name }' has no argument named '{ $arg }'
diag-duplicate_argument = the argument '{ $arg }' of '{ $name }' is given twice
diag-missing_argument = the argument '{ $arg }' of '{ $name }' is missing
diag-argument_out_of_order = the named argument '{ $arg }' of '{ $name }' must follow the declared order
diag-positional_after_named = a positional argument of '{ $name }' follows a named argument
diag-required_after_default = the argument '{ $arg }' of '{ $name }' has no default but follows an argument with a default
diag-duplicate_name = the name '{ $name }' is already defined; use another name
diag-fn_signature_changed = the fn '{ $name }' can be written again only with the same parameter and return types; use another name for other types
diag-duplicate_stable_id = the stable ID '{ $id }' is used twice in the same label
diag-invalid_stable_id = the stable ID '{ $id }' is not valid (lowercase letters, digits and _, up to 32 characters)
diag-stable_id_not_allowed = { $reason ->
    [effect] the stable ID '{ $id }' cannot be put on the line of an effect command (only text lines, choices and stop command lines have one)
   *[fn] the stable ID '{ $id }' cannot be put on a line that calls a function (only text lines, choices and stop command lines have one)
}
diag-unbound_sugar = no command is bound to { $kind ->
    [plain] plain lines
    [quote] quoted lines
   *[choice] choices
}
diag-unterminated_block = a block is not closed
diag-unexpected_close = a closing { "}" } has no matching opening brace
diag-else_without_if = 'else' without 'if'
diag-statement_outside_label = a statement or text line is outside any label (a variable for the whole module is 'save var name: type = value')
diag-not_constant = a constant (an expression whose value is known when compiling) is needed here
diag-name_not_callable = '{ $name }' is not a function, so it cannot be called as '{ $name }(…)'
diag-not_callable = a value of type '{ $type }' is not a function and cannot be called
diag-unused_type_param = the type parameter '{ $name }' appears in none of the parameter, return, field or impl target types, so it cannot be decided
diag-constraint_not_met = { $form ->
    [type] the type '{ $type }' is not { $constraint }
   *[param] the type '{ $type }' given to the type parameter '{ $name }' is not { $constraint }
}
diag-missing_impl_method = the impl of '{ $trait }' for '{ $type }' lacks '{ $name }'
diag-cannot_delegate = { $reason ->
    [const] the associated constant '{ $name }' of '{ $trait }' cannot be passed on to the field with 'by'; write its value in the impl
    [mut_param] '{ $name }' of '{ $trait }' cannot be passed on to the field with 'by' (it has a '&mut' parameter); write it in the impl
    [self_inside] '{ $name }' of '{ $trait }' cannot be passed on to the field with 'by' (it uses a type that holds 'Self', such as Option<Self>); write it in the impl
    [other_fields] '{ $name }' of '{ $trait }' cannot be passed on to the field with 'by' (it returns 'Self' without 'self' while the type has other fields); write it in the impl
    [no_field_type] '{ $name }' of '{ $trait }' cannot be passed on to the field with 'by' (it takes no 'self' and the field's type is not known); write it in the impl
   *[other] '{ $name }' of '{ $trait }' cannot be passed on to the field with 'by'; write it in the impl
}
diag-missing_supertrait_impl = '{ $type }' implements '{ $trait }' but not its supertrait '{ $supertrait }'
diag-cyclic_supertrait = the trait '{ $name }' is its own supertrait
diag-unknown_impl_method = the trait '{ $trait }' has no item '{ $name }'
diag-impl_signature_mismatch = the parameters or return type of '{ $name }' differ from the trait's declaration
diag-invalid_impl_target = { $reason ->
    [type_args] write the impl's own type parameters as the type arguments of '{ $type }' (impl<A, B> … for Pair<A, B>)
    [inherent] '{ $type }' cannot have an inherent impl (only a struct or enum declared in the same module can)
   *[type] '{ $type }' cannot have an impl
}
diag-structural_trait_impl = Key and Serializable are decided by the shape of a type, so '{ $type }' cannot have an impl of them
diag-invalid_operator_type = '{ $type }' cannot be the right-hand type or Output of an operator trait (function types, dyn and the like cannot)
diag-orphan_impl = the impl of '{ $trait }' for '{ $type }' must be in the module of the type or of the trait
diag-duplicate_impl = '{ $trait }' is already implemented for '{ $type }'
diag-invalid_dyn = { $reason ->
    [associated_fn] '{ $trait }' has a fn without self, so it cannot be dyn
    [generic_method] '{ $trait }' has a method with type parameters, so it cannot be dyn
    [associated_type] write the type of the associated type { $name } of '{ $trait }' (dyn { $trait }<{ $name } = …>)
    [operator] '{ $trait }' is an operator trait, so it cannot be dyn
    [structural] '{ $trait }' is decided by the shape of a type, so it cannot be dyn (write it only as a constraint)
   *[other] '{ $trait }' uses Self outside self, so it cannot be dyn
}
diag-dyn_pattern_type = a type pattern of '{ $type }' cannot be written here
diag-generic_fn_value = '{ $name }' has type parameters and cannot be used as a function value
diag-private_item = { $vis ->
    [restricted] '{ $name }' is outside its visibility and cannot be used from this module (widen the visibility in the `pub(…)` of its declaration)
   *[private] '{ $name }' is private and cannot be used from another module (write `pub` before its declaration to make it public)
}
diag-private_field = { $vis ->
    [restricted] field '{ $field }' of '{ $type }' is outside its visibility and cannot be used from this module (widen the visibility in the `pub(…)` of the field)
   *[private] field '{ $field }' of '{ $type }' is private and cannot be used from another module (write `pub` before the field to make it public)
}
diag-pub_not_allowed = { $what ->
    [reexport] pub use cannot re-export std::f64::consts itself (re-export its constants: pub use std::f64::consts::PI or ::*)
    [trait_method] 'pub' cannot be written on a trait method (the methods are public with the trait)
    [trait_impl_method] 'pub' cannot be written on a method of a trait impl (the methods are public with the trait)
    [variant] 'pub' cannot be written on an enum variant (the variants are public with the enum)
    [variant_field] 'pub' cannot be written on a field of an enum variant (the fields are public with the enum)
   *[other] 'pub' cannot be written before '{ $what }'
}
diag-private_removed = 'private' has been removed: declarations are private unless written with `pub` (remove 'private')
diag-invalid_visibility = inside pub( ), write crate, super, self, or in and a path starting with crate, self or super
diag-visibility_not_ancestor = { $path } is not a module this declaration is in (pub(in …) takes the declaration's module or a module above it)
diag-unexpected_eol = the line ends too early
diag-too_deep = the expression is nested too deeply (up to { $limit } levels)
diag-expr_too_long = the expression is too long (up to { $limit } terms)
diag-type_too_deep = the type is nested too deeply (up to { $limit } levels)
diag-type_too_large = the type is too large (up to { $limit } parts)
diag-const_too_large = the values of the constants and the initial values are too large together (up to { $limit } bytes)
diag-type_param_unknown = the body of an 'impl { $trait }' cannot use what depends on the type of '{ $name }' (such as '{ $name }::default()'): the 'impl' is chosen by the value alone, which does not tell that type
diag-block_too_deep = blocks are nested too deeply (up to { $limit } levels)
diag-too_many_registers = a label or fn uses too many registers (up to { $limit })
diag-invalid_operation = '{ $op }' cannot be used with { $type }
diag-declaration_not_allowed = { $what ->
    [impl_const] an associated const cannot be declared in an impl with type parameters
   *[other] '{ $what }' cannot be declared inside a label or fn
}
diag-outside_loop = '{ $what }' can only be used inside a loop (while, for or loop)
diag-shadowed_builtin = the variable '{ $name }' has the same name as a built-in function (the built-in function can no longer be used)
diag-import_not_first = 'use' must come before every other declaration
diag-legacy_import = 'import' is the old form: write 'use'
diag-legacy_path_dot = '{ $written }' is the old form: write '{ $suggestion }' (names inside modules, packages and types are reached with '::')
diag-legacy_math_function = '{ $name }' was replaced by a method of the number types: write '{ $suggestion }'
diag-operator_trait_constraint = the constraint '{ $trait }' must give its result type (`{ $trait }<Output = T>`)
diag-invalid_infix_fn = the infix fn '{ $name }' must have two parameters without defaults and a return type, and its name cannot be a contextual word
diag-invalid_const_fn = { $reason ->
    [type_params] the const fn '{ $name }' cannot have type parameters
   *[other] the const fn '{ $name }' cannot be written in a trait (write it in the trait's impl)
}
diag-const_fn_violation = { $what ->
    [fn] a const fn can only call const fns, and '{ $name }' is not one
    [command] a const fn cannot call the command '{ $name }'
    [builtin] a const fn cannot call '{ $name }'
    [variable] a const fn cannot read the variable '{ $name }' (only constants)
    [trait] a const fn cannot use the trait implementation '{ $name }'
   *[other] a const fn cannot use '{ $name }' as a value
}
diag-invalid_type_arg = { $reason ->
    [not_struct] '{ $type }' cannot be the type argument of '{ $name }': it must be a struct
    [generic] '{ $type }' cannot be the type argument of '{ $name }': it must be a struct without type parameters
   *[other] '{ $type }' cannot be the type argument of '{ $name }': it must have the field `{ $field }`
}
diag-invalid_break_value = { $reason ->
    [while] a while loop cannot be left with a value (only a loop expression)
    [for] a for loop cannot be left with a value (only a loop expression)
    [stmt] this loop is a statement, so it cannot be left with a value (write it where a value is expected: let x = loop {"{"})
    [missing] this break leaves a loop expression, so it needs a value (break value)
   *[other] this loop expression has no break with a value
}
diag-unlabeled_break_in_block = '{ $what }' cannot leave a labeled block (write break 'label value)
diag-duplicate_discriminant = variant '{ $name }' has the same discriminant { $value } as another variant
diag-ambiguous_name = '{ $name }' can stand for more than one name here: { $candidates } (write it with its path)
diag-cyclic_type_alias = the type alias '{ $name }' stands for itself through other aliases
diag-open_range_not_allowed = a range without an end can only be written as the index of a list or str slice (xs[2..]), as the argument of get (s.get(2..)) and in patterns
diag-char_literal_too_long = a char literal holds one character; write "{ $text }" (a str) for text, or use separate chars
diag-not_infix = '{ $name }' is not an infix function: write it as a call, or declare it with 'infix fn'
diag-builtin_name = '{ $name }' is a built-in name that makes values and cannot be used as a name
diag-internal_command = '{ $name }' can only be called from the source of its package
diag-value_not_allowed = '{ $value }' is not a value allowed for '{ $param }' of '{ $command }'
diag-literal_required = '{ $param }' of '{ $command }' must be written as a literal, not as a variable or an expression
diag-key_not_allowed = '{ $key }' is not a key allowed in '{ $param }' of '{ $command }' for '{ $value }'
diag-value_out_of_range = { $value } is out of the range { $range } allowed for '{ $param }' of '{ $command }'
diag-invalid_package_source = the source of the package '{ $package }' cannot declare { $what ->
    [variable] variables
   *[identity] 'identity'
}
diag-unknown_module = unknown module '{ $name }'{ $name ->
    [map] {" "}(write an empty map as map {"{}"})
    [Map] {" "}(write an empty map as map {"{}"})
    [list] {" "}(write an empty list as [])
    [List] {" "}(write an empty list as [])
   *[other] {""}
}
diag-unexpected_package = '{ $name }' is a package, not a module, so it cannot be written here
diag-unknown_item = '{ $name }' names nothing (the module or package has no such name)
diag-not_an_enum = the type in '{ $name }' is not an enum (only an enum's variants can be brought in with use)
diag-module_not_imported = the module '{ $name }' is not used (write 'use { $path }')
diag-duplicate_module = the module name '{ $name }' is used twice
diag-unknown_dsl = there is no DSL '{ $name }' (name the file name.yomi or name.script.yomi)
diag-dialect_converter_missing = the dialect '{ $name }' has no converter module in the settings (name it in [dialects] of yomi.toml, for example)
diag-dialect_feature_disabled = the dialect '{ $name }' (its files and block embeddings) cannot be used without the feature unstable-dialect
diag-dialect_not_formattable = a file in the dialect '{ $name }' is formatted by its converter, not by the formatter of core sources
diag-dialect_cycle = the converter of dialect '{ $dialect }' reaches module '{ $module }', which is written in that dialect
diag-dialect_failed = cannot lower the text in dialect '{ $dialect }' ({ $reason ->
    [reserved_name] the dialect name is reserved
    [converter_not_found] the converter module is not found
    [no_lower] the converter has no fn lower(input: dialect::Input) -> dialect::Lowered
    [runtime_error] the converter stopped with { $detail }
    [bad_result] the converter returned a value that is not dialect::Lowered
    [lines_mismatch] the number of lines does not match the lowered source
   *[other] { $reason }
})
diag-dialect_error = { $message } (dialect '{ $dialect }')
diag-dialect_warning = { $message } (dialect '{ $dialect }')
diag-invalid_embed_head = write a block embedding as script <dialect> {"{"} or script {"{"}, ending the line with {"{"}
diag-unclosed_embed = the block embedding is not closed (write a line of only {"}"} at the indentation of the script line)
diag-embed_not_allowed = a block embedding can be written only at the top level of a core language file (.yomi), not inside an embedding or in a script DSL file
diag-script_syntax_in_core = script syntax ({ $what ->
    [plain] a plain line
    [quote] a quoted line
    [id] a stable #id
    [jump] a jump statement
    [once] once on a choice option
   *[choice_text] choice text
}) in a core language file (.yomi); { $what ->
    [plain] the line cannot be read as a statement: check its spelling, or, if it is meant as text, rename the file to name.script.yomi
   *[other] rename the file to name.script.yomi
}
diag-rust_only_syntax = { $what ->
    [mod] '{ $name }' is Rust syntax: a module is a file (a.yomi, a/b.yomi), brought in with 'use a'
    [static] '{ $name }' is Rust syntax: write 'const' for a value that never changes, or 'save var' for a variable kept in saves
    [extern_crate] '{ $name }' is Rust syntax: list packages under [dependencies] in yomi.toml
    [attribute] attributes such as '{ $name }' are Rust syntax and cannot be written; #[derive(…)] is not needed (comparison, display and copying are built in)
    [assert] '{ $name }' is Rust syntax: it is a function here, so write it without the '!' (assert(cond), assert_eq(a, b), assert_ne(a, b))
    [macro] macros such as '{ $name }' are Rust syntax: write println!/print! as @ui::say(…) or a "…${"{"}x{"}"}…" string, format! as "…${"{"}x{"}"}…", vec! as […], and panic! as todo(…) or a Result
    [unsafe] '{ $name }' is Rust syntax and is not needed: scripts always run safely inside the host
    [lifetime] lifetimes such as { $name } are Rust syntax: there are no reference types, so write no lifetime (&T is the same as the value)
   *[box] '{ $name }' is Rust syntax: hold the value directly (recursive types can be written as they are)
}
diag-foreign_syntax = { $form ->
    [await_fiber] '{ $what }' is another language's syntax: to wait for a fiber to end, write 'join handle' or 'handle.join()'
    [await_channel] '{ $what }' is another language's syntax: to wait for the next value of a channel, write 'recv receiver' or 'receiver.recv()'
    [await_label] '{ $what }' is another language's syntax: to call a label and wait for its end, write 'call label(…)'
    [await_command] '{ $what }' is another language's syntax: a command that stops is waited for by writing '@command(…)'
    [await_nothing] '{ $what }' is another language's syntax: it is not needed here, so remove '{ $what }'
    [await] '{ $what }' is another language's syntax: wait for a fiber with 'join handle', a channel with 'recv receiver', a label with 'call label(…)', and a command that stops with '@command(…)'
    [declare] '{ $what }' is another language's syntax: declare a variable that is rewritten with 'let mut' in a label or fn, and with 'save var name: type = value' outside them
    [replace] '{ $what }' is another language's syntax: write '{ $new }'
    [not] '{ $what }' is another language's syntax: write '!' (!a, !(a && b))
    [function] '{ $what }' is another language's syntax: write 'fn name(arg: type) -> type {"{"} … {"}"}'
    [nullable_type] a type that may have no value is not written 'T?': it is Option<T>
    [bracket_type] type arguments are written in '<…>', not in '[…]'
    [array_type] a list type is not written '[T]': it is list<T>
    [union_type] there are no union types 'A | B': use Option<T> for a value that may be missing, and an enum for one of several types
    [function_type] a function type is written 'fn(A, B) -> R'
   *[choice_title] a choice takes no question: write @ui::say("…") on the line before, then 'choice {"{"}'
}
diag-foreign_syntax-new = {""}: write '{ $new }'
diag-invalid_module_name = '{ $name }' cannot be used as a module name (it must be an identifier that is not a reserved word)
diag-own_module_path = the module's own name '{ $name }' is not written inside it: write the name alone, or with 'self::'
diag-import_hides_builtin_type = 'use { $path }' would give the name '{ $name }', which hides the built-in type '{ $name }': give another name with 'as'
diag-import_hides_builtin_type-std = '{ $name }' is built in: remove 'use { $path }'
diag-package_alias = the package '{ $name }' cannot be given an alias with 'as'
diag-duplicate_import = '{ $name }' is already used by a 'use' (add 'as' to give it another name)
diag-unused_import = '{ $name }' is in a 'use' but never used
diag-unused_variable = '{ $name }' is declared but never read
diag-unused_mut = '{ $name }' is declared with mut but never rewritten (remove mut)
diag-jump_to_callable_label = '{ $name }' has parameters or a return type, or takes a block, so it cannot be jumped to (use call)
diag-jump_in_returning_label = 'jump' cannot be used inside the label '{ $name }', which has a return type
diag-call_in_expression = 'call' cannot be used inside an expression (it can stop, so write it as a statement, as the whole right-hand side of 'let' or '=', as the whole value of 'return', or as the whole subject of a 'match', 'if let' or 'while let' statement)
diag-spawn_in_expression = 'spawn' cannot be used inside an expression (write it as a statement, or after 'let' or '=')
diag-spawn_yields_label = { $name } takes a block, so it cannot be started with 'spawn' (a block cannot run in another fiber)
diag-join_next_not_local = the list of 'join_next' must be a local variable (or a field of one), so that nothing else changes it during the wait: put it in one first ('let mut hs = …')
diag-select_else_with_command = 'else' cannot be written in a 'select' with an arm that waits at a stop command: the command is never answered at once, so 'else' would always be chosen
diag-label_not_value = { $name } takes a block, so it cannot be used as a value (only labels without a block can)
diag-wait_in_expression = '{ $what }' cannot be used inside an expression (it waits, so write it as a statement, as the whole right-hand side of 'let' or '=', as the whole value of 'return', or as the whole subject of a 'match', 'if let' or 'while let' statement)
diag-not_allowed_in_defer = { $what ->
        [plain] a plain line
        [quote] a quoted line
        [choice] a choice
       *[other] '{ $what }'
    } cannot be written in the body of defer (the body runs while leaving a block: it cannot stop, wait, call or leave the body)
diag-call_without_value = '{ $name }' has no return value; the value received is ()
diag-missing_return = the label or fn '{ $name }' has a return type, but can reach its end without returning
diag-missing_return_value = this label or fn has a return type ({ $expected }), so 'return' needs a value
diag-unexpected_return_value = this label or fn has no return type, so 'return' cannot take a value
diag-label_falls_through = the label '{ $name }' is never called or jumped to, is not the start label, and does not end with jump, return or end
diag-start_label_not_startable = the start label '{ $name }' cannot be started as it is: { $reason ->
    [yields] it takes a block, so it can only be called with 'call'
   *[other] a parameter has no default (give it a default, or start the label from the host with arguments)
}
diag-unterminated_quote = the opening 「 is not closed by 」
diag-unclosed_bracket = the opening '{ $open }' is not closed
diag-text_after_quote = only spaces and a stable ID may follow 」
diag-once_without_id = an option with 'once' needs a stable ID (#id)
diag-empty_choice = 'choice' has no options
diag-schema_name_outside_migrations = '{ $name }' (a versioned schema name) can only be written in the migrations module
diag-invalid_schema_file = the frozen schema file '{ $path }' has a wrong file name or header
diag-duplicate_migrations = there is more than one save migration file ('{ $path }'); keep one
diag-misplaced_migrations = the save migration file '{ $path }' must be directly in the search directory
diag-legacy_migration_file = '{ $path }' has the old name; rename save migration files to name.migrations.yomi and frozen schemas to schema/vN.schema.yomi
diag-schema_hash_mismatch = the content of the frozen schema v{ $version } does not match its recorded hash (do not edit frozen schemas by hand)
diag-duplicate_migrate = there is more than one 'migrate { $version }' block
diag-invalid_migrate_version = 'migrate { $version }' is not valid (the version must be 2 or more)
diag-invalid_min_save_version = 'min_save_version { $version }' is not valid (write it once, first, between 1 and the current version)
diag-unknown_schema_name = '{ $name }' does not exist in the schema of version { $version }
diag-migrate_kind_mismatch = 'rename' cannot move '{ $name }' between a save var and a persistent var
diag-migrate_type_mismatch = the type of '{ $name }' is { $found }, but the schema says { $expected }
diag-rename_type_mismatch = the old and new variables of the rename to '{ $name }' have different types (the old one is { $expected }, the new one { $found })
diag-duplicate_migrate_target = '{ $name }' is handled twice in this migrate block
diag-missing_field_default = '{ $name }' is dropped, but the new type has a field of that name without a default value
diag-convert_type_needs_args = write the type arguments of '{ $name }' in convert type (such as { $name }<int>)
diag-convert_type_recursive = '{ $name }' holds itself, so convert type cannot convert it
diag-migrate_impure_expr = { $what ->
    [fn] a fn call
    [variable] a variable
    [host_variable] a host variable
    [command] a command
    [random] a random number
    [seen] 'seen'
    [visited] 'visited'
   *[other] '{ $what }'
} cannot be used in a conversion expression
diag-missing_frozen_schema = the frozen schema for version { $version } is missing
diag-missing_migrate = the 'migrate { $version }' block is missing (write an empty block if nothing changed)
diag-migrate_foreign_package = '{ $name }' belongs to the package '{ $package }' ('crate' is the root package); a package's migrations and frozen schemas can only name its own variables, types and modules
diag-unhandled_type_change = the type of '{ $name }' changed in version { $version }, but migrate does not handle it
diag-schema_changed_since_freeze = the schema changed after the freeze of version { $version }, but there is no newer migrate
diag-ambiguous_identity = the identity '{ $name }' exists in more than one used module: { $candidates } (write module::name to choose)
diag-identity_typo = '{ $name }' is not a declared identity, so this is treated as a plain line
diag-unknown_position = the position '{ $position }' given to seen does not exist in the script
diag-unknown_label_literal = the label '{ $label }' given to visited does not exist in the script
diag-non_exhaustive_match = the match does not cover every value (missing: { $missing })
diag-repeated_tuple_index = .N is used on { $name } in 3 or more places; destructure it with let (a, b) = { $name } or use a struct
diag-unreachable_pattern = this arm is never chosen, because earlier arms already cover it
diag-unknown_field = the type '{ $type }' has no field '{ $name }'
diag-unknown_variant = the type '{ $type }' has no variant '{ $name }'
diag-path_after_value = '{ $type }' is not a type, so '::{ $name }' cannot follow it (write '.' for a field or method of a value)
diag-missing_field = the literal of '{ $type }' is missing the field '{ $name }'
diag-duplicate_field = the field '{ $name }' is written twice
diag-recursive_type = the type '{ $name }' needs itself to make its default value (hold it inside a list, map or Option, or in an enum variant other than the first)
diag-cannot_infer_type = the type of this expression cannot be inferred (add a type annotation, e.g. `let xs: list<int> = []`, or write the type arguments, e.g. `f::<int>()`)
diag-unknown_method = the type '{ $type }' has no method '{ $name }'{ $name ->
    [unwrap] {" "}(use let … else, if let, match, '?' or unwrap_or)
    [expect] {" "}(use let … else, if let, match, '?' or unwrap_or)
    [as_str] {" "}(a 'str' is used as it is: drop '.as_str()')
    [iter_mut] {" "}(go over the elements to change them with for x in &mut place)
    [values_mut] {" "}(go over the values to change them with for (k, v) in &mut place)
    [get_mut] {" "}(write to place[index] itself, or pass &mut place[index])
    [as_mut] {" "}(change the content with if let Some(x) = &mut place)
    [to_owned] {" "}(a 'str' is a value and is copied: drop '.to_owned()', or use '.to_string()')
   *[other] {""}
}
diag-ambiguous_method = several functions match '{ $name }': { $candidates }
diag-question_outside_fn = '?' can only be written in the body of a fn or label whose return type is an Option or a Result
diag-question_return_type = { $reason ->
    [lambda] '?' cannot be used here in the lambda: '?' on an Option needs a lambda that returns an Option, and on a Result a lambda that returns a Result
    [label] '?' cannot be used here in the label '{ $name }': '?' on an Option needs a label that returns an Option, and on a Result a label that returns a Result
   *[fn] '?' cannot be used here in the fn '{ $name }': '?' on an Option needs a fn that returns an Option, and on a Result a fn that returns a Result
}
diag-question_no_from = '?' cannot turn the error type '{ $from }' into '{ $to }': write impl From<{ $from }> for { $to }, or convert it with map_err
diag-conflicting_impl = this impl of '{ $trait }' for '{ $type }' overlaps one that already exists (impl From<A> for B already gives A: Into<B>, and every type is From itself)
diag-let_else_not_diverging = the else block of 'let … else' must leave (return, jump, end, break or continue on every path)
diag-never_returns = the fn or label '{ $name }' returns '!', but can return or reach its end
diag-misplaced_never_type = '!' can only be written as the return type of a fn or label (not of a trait's fn)
diag-invalid_let_condition = 'let' in a condition can only be a term joined with '&&' at the top of an 'if' or 'while' condition (not inside '( )', with '||' or inside an expression)
diag-refutable_pattern = { $reason ->
    [nested] only names and '_' can be written inside this 'let'; to take apart a value inside it, or to compare with one, use 'match' or 'let … else'
   *[no_match] a pattern that may not match cannot be written here; handle the case where it does not match with 'let … else' or 'match'
}
diag-if_without_else = an 'if' used as a value needs an 'else'
diag-value_block_without_value = the block must end with an expression that gives its value
diag-not_allowed_in_value_block = { $what ->
        [plain] a plain line
        [quote] a quoted line
        [choice] a choice
       *[other] '{ $what }'
    } cannot be written in a block that gives a value
diag-block_argument_type = a block argument cannot be passed to { $name }: its last parameter is { $type }, not a list or a function type
diag-block_params_not_allowed = the block argument of { $name } collects a list, so it cannot have parameters
diag-yield_outside_yields_label = yield can be written only in a label that declares yields (a label that takes a block)
diag-missing_label_block = { $name } takes a block; write the block after its call
diag-unexpected_label_block = { $name } does not take a block, so it cannot be called with one
diag-not_allowed_in_label_block = { $what ->
        [plain] a plain line
        [quote] a quoted line
        [choice] a choice
       *[other] '{ $what }'
    } cannot be written in the block of a call
diag-block_argument_in_head = a block argument over several lines ({ $name }) cannot be written in the right-hand side of let … else; put the call in ( )
diag-brace_kind_mismatch = { $expected ->
    [variant_fields] { $name } is a variant with named fields: write it as { $name } {"{"} name: value, … {"}"}
    [variant_args] { $name } is a variant without named fields: write its arguments in ( ), or its name alone, instead of {"{"} … {"}"}
    [not_struct] { $name } is a type but not a struct, so a {"{"} … {"}"} literal cannot make its values
    [struct] { $name } is a type, so {"{"} … {"}"} is a struct literal: write its fields as `name: value` or `name`, separated by ,
   *[block] { $name } is not a type, so {"{"} … {"}"} is a block argument: separate its items with new lines or ;, and fields (name: value) cannot be written
}
diag-stop_in_block_argument = { $what ->
        [plain] a plain line
        [quote] a quoted line
        [choice] a choice
       *[other] '{ $what }'
    } can be written in a collecting block only when its call is the whole statement (the right-hand side of let or =, an @ statement, or a line of an outer collecting block)
diag-unused_block_value = the value of this expression is not used (only the last line of a function block, a fn body or a block expression gives a value)
diag-spread_outside_collect = a '..' line can only be written in a collecting block (not in a function block or a value block)
diag-or_pattern_bindings = every alternative of '|' must bind '{ $name }' with the same type
diag-const_cycle = these constants refer to each other in a cycle: { $names }
diag-const_eval_failed = computing the constant fails: { $error }
diag-const_eval_failed-too_deep = the calls of const fn are too deep
diag-assign_to_const = '{ $name }' is a constant and cannot be changed
diag-assign_to_immutable = '{ $name }' cannot be rewritten (add mut where it is declared: line { $decl_line }, column { $decl_col })
diag-legacy_sort_value = { $method ->
    [dedup] '{ $method }()' removes duplicates in place and gives no value (write it as a statement)
   *[other] '{ $method }()' rewrites the list in place and gives no value; '{ $new }()' gives a new list
}
diag-unqualified_variant_pattern = write the variant '{ $name }' of '{ $type }' with its type: '{ $expected }'
diag-assign_in_lambda = '{ $name }' cannot be changed here: a lambda body, the arguments of a command arm of 'select' and a 'spawn' block get copies of the outer variables
diag-mut_ref_required = the parameter '{ $arg }' of '{ $name }' rewrites the caller's place; pass it as &mut place
diag-unexpected_mut_ref = { $arg ->
        [value] &mut can be written only on an argument that rewrites a place, and at the head of a for, if let, while let or match statement
       *[other] the parameter '{ $arg }' of '{ $name }' does not rewrite a place; pass a value without &mut
    }
diag-mut_ref_not_place = '{ $name }' rewrites what it is given, which must be a place (a variable, field, index or tuple element)
diag-mut_ref_conflict = { $what ->
        [head] '{ $name }' overlaps the place being gone over or tested with &mut, so it cannot be rewritten here (it can when the names of that place are not used after it; never in the body of a for)
        [alternatives] '{ $name }' is not at the same position in every alternative of '|', so it cannot be rewritten through &mut (write an arm for each alternative)
       *[call] one call passes overlapping places of '{ $name }' with &mut
    }
diag-stop_in_mut_head = the body of a for over a &mut place, or of an if let, while let or match on one, cannot stop, so { $what ->
        [plain] a plain line
        [quote] a quote line
       *[other] '{ $what }'
    } cannot be written here (move it out of the body, or drop &mut and assign the changed value)
diag-lost_update = '{ $name }' is a copy of '{ $place }', so this change does not reach '{ $place }' and is never read (to change the original, write &mut { $place } at the head of the for, if let or match, or write to the place itself)
diag-suspicious_assignment = '{ $written }' assigns the value with its sign; if you meant '{ $new }', write that (to assign such a value, put a space after '=')
diag-invalid_mut_ref = &mut cannot be written on this parameter ({ $what ->
    [label] it is a label's parameter
   *[default] it has a default value
}: only a parameter of a fn, a trait method, a function type or a lambda, without a default value, can rewrite a place)
diag-unsupported_element_type = '{ $method }' cannot be used with the type { $type } (sorting and min/max need an ordered type, sum and product need numbers, unique needs a key type, dedup needs a type compared with ==, unzip needs pairs, flatten needs lists or Options, join needs strings)
diag-destructure_not_struct = only a struct can be taken apart with let {"{"} … {"}"} (the type is { $type })
diag-int_literal_not_exact = the integer { $value } cannot be held exactly by a float (an integer used as a float must be at most 2^53 in absolute value)
diag-invalid_tuple = a tuple has at most 12 elements (found { $len })
diag-tuple_index_out_of_range = the tuple has no element { $index } (it has { $len } elements)
diag-fixed_literal_out_of_range = { $value } is out of the range of fixed (from -2^47 to just under 2^47)
diag-invalid_map_key = the type { $type } cannot be a map key (a key is an int, fixed, str, bool, char, Identity or tuple, or a struct or enum made only of those; a type with its own impl of Eq cannot be a key)
diag-not_allowed_in_fn = { $what ->
        [plain] a plain line
        [quote] a quoted line
        [choice] a choice
       *[other] '{ $what }'
    } cannot be written inside a fn (a fn only computes values; what shows text, waits or lets the player choose goes in a label, called with call)
diag-assign_in_fn = a fn cannot write to the variable '{ $name }' (it may only read it; assign to its own local variables)
diag-unknown_function = unknown function '{ $name }'{ $name ->
    [print] {" "}(to show text, write @ui::say("…") in a label)
    [println] {" "}(to show text, write @ui::say("…") in a label)
    [max] {" "}(write it as a method: a.max(b))
    [min] {" "}(write it as a method: a.min(b))
   *[other] {""}
}
diag-deprecated_command_name = the command { $name } is deprecated; use { $new }
diag-repl_not_allowed = { $what ->
    [stable_id] a stable #id
   *[other] '{ $what }'
} cannot be used in a REPL input
diag-fn_not_saveable = { $what ->
    [var] a value of { $type }, which holds an iterator, cannot be kept in a module variable (iterators do not go into saves; keep a list made with .collect())
    [persistent] a value of { $type }, which holds the handle of a flow or a channel, cannot be kept in a persistent variable (handles belong to one run; a save variable can hold it)
    [lambda] a lambda cannot go into a module variable of { $type } (after its text is edited, old saves could not find it); write a named fn and use its name
   *[repl] a value of { $type }, which holds function values, cannot be kept in a REPL variable
}
diag-str_unit_changed = '{ $method }' of 'str' now counts bytes or gives 'char's, as in Rust: written before the change, it becomes '{ $new }'
diag-iter_held_in_loop = this stop point is in a loop while an iterator { $type } is still in use; a save here keeps one more input for loading each time round (iterate a list made with .collect() instead)
diag-unknown_loop_label = no enclosing loop has the label '{ $name }'
diag-empty_range_pattern = the range pattern from { $start } to { $end } matches no value
diag-deprecated_builtin = the built-in { $name } is deprecated; use { $new }
diag-deprecated_syntax = { $what ->
    [pub_super] 'pub(super)' is deprecated and will be removed; write 'pub(crate)', or leave it private (modules under this one can use it)
    [pub_self] 'pub(self)' is deprecated and will be removed; write the declaration without it (it means the same)
    [pub_in] 'pub(in …)' is deprecated and will be removed; write 'pub(crate)', or leave it private (modules under this one can use it)
    [scope] 'scope' is deprecated and will be removed; keep the handles that 'spawn' gives, and end them with 'defer h.cancel()' or wait for them with 'join h'
    [spawn_block] 'spawn' with a block is deprecated and will be removed; write the block as a label, and start it with 'spawn name(…)'
    [broadcast] 'broadcast' is deprecated and will be removed; make a 'channel()' for each receiver, and send to each of them
    [subscribe] 'subscribe' is deprecated and will be removed with 'broadcast'; make a 'channel()' for each receiver
    [lagged] 'lagged' is deprecated and will be removed with 'broadcast'; use 'try_send' on a 'channel(n)', which gives false when it is full
    [select_send] a 'send' arm in 'select' is deprecated and will be removed; send outside the 'select', with 'send' or 'try_send'
   *[select_guard] an 'if' on an arm of 'select' is deprecated and will be removed; choose with an 'if' around the 'select'
}
diag-deprecated_item = { $name } is deprecated
diag-deprecated_item-since = { " " }(since { $since })
diag-deprecated_item-note = : { $note }
diag-invalid_attribute = the attribute #[{ $name }] is not written in a form Yomi reads (write #[deprecated], #[deprecated = "note"], #[deprecated(since = "…", note = "…")], #[non_exhaustive], #[test], #[history(local)], #[explore(skip)], #[requires(condition)] or #[ensures(|r| condition)])
diag-duplicate_attribute = the attribute #[{ $name }] is written twice on this declaration
diag-misplaced_attribute = { $name ->
    [invariant] the attribute #![invariant] cannot be written here (it goes at the top of the module's file, before the declarations)
   *[other] the attribute #[{ $name }] cannot be written here (it goes on the line before a declaration that takes it)
}
diag-contract_side_effect = { $what ->
    [random] the condition of a contract cannot use randomness ('{ $name }')
    [write] the condition of a contract cannot rewrite '{ $name }'
    [command] the condition of a contract cannot call the command '{ $name }', which is not constant
    [lambda] the condition of a contract cannot have a lambda
    [block] the condition of a contract cannot have a block
    [mut_ref] the condition of a contract cannot have &mut
    [question] the condition of a contract cannot have '?', which would leave the function being checked (use 'unwrap_or', 'is_some' or 'match')
   *[other] the condition of a contract cannot have '{ $name }'
}
diag-old_outside_ensures = old(…) can be used only in the condition of #[ensures]
diag-invalid_test_fn = the test '{ $name }' { $reason ->
    [params] cannot take parameters
    [type_params] cannot take type parameters
    [return] cannot have a return type (a test returns ())
    [yields] cannot take a block
   *[const] cannot be a const fn
}
diag-explore_skip_return = the exploration cannot list the values of { $type }, which the label '{ $name }' returns (a label with #[explore(skip)] returns nothing, bool or an enum whose variants carry no data)
diag-non_exhaustive_struct = { $name } is #[non_exhaustive]: outside its crate it cannot be made with a literal, and its patterns need '..'
diag-missing_text_id = { $kind ->
    [plain] this plain line
    [quote] this quoted line
    [choice] this choice
   *[command] this @ command line
} has no stable ID (require_text_ids is on, so every text to translate needs a #id)
diag-did-you-mean = { $message } (did you mean: { $suggestions }?)
editor-action-replace = replace with `{$name}`
editor-action-add-missing-arms = { $count ->
    [one] add the missing arm
   *[other] add the { $count } missing arms
}
editor-action-add-id = add a stable ID
editor-action-add-all-ids = add stable IDs to the {$count} lines of this file without one
editor-action-fix-assign_to_immutable = add mut to the declaration
editor-action-fix-unused_mut = remove mut
editor-action-fix-legacy_sort_value = rewrite in the new form
editor-action-fix-unqualified_variant_pattern = add `{ $text }`
editor-action-fix-non_exhaustive_match = add the missing arms
editor-action-fix-stop_call_without_at = add '@'
editor-action-fix-own_module_path = remove the module's own name
editor-action-fix-module_not_imported = add `{ $text }`
editor-action-fix-unknown_module = write `{ $text }`
editor-action-fix-str_unit_changed = rewrite in the new form
editor-action-fix-deprecated_syntax = rewrite in the form that stays
editor-action-fix-private_item = add pub to the declaration
editor-action-fix-private_field = add pub to the field
editor-action-fix-private_removed = remove private
editor-action-fix-pub_not_allowed = remove pub
editor-action-fix-foreign_syntax = write `{ $text }`
editor-action-fix-import_hides_builtin_type = remove this use
editor-action-fix-type_mismatch = write the pattern of a joined result (Ok or Err)
editor-action-fix-possible_missing_dollar = add '$'
editor-action-fix-unknown_name = rewrite as self::
editor-action-fix-unknown_type = write `{ $text }`
editor-rename-invalid-name = the new name must be an identifier that is not a reserved word
editor-rename-not-a-name = not on a name
editor-rename-dialect = the name is not changed because the dialect file's text cannot be rewritten correctly
dialect-mapping-line-count = the converter returned { $lines } line numbers for { $core } lines of core source
dialect-mapping-line = line number { $index } of the converter is { $line }, outside the dialect file
dialect-mapping-span = span { $index } of the converter is outside its line
dialect-mapping-overlap = spans { $first } and { $second } of the converter overlap
