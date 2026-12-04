# Changelog

All notable changes to the `yomi-core`, `yomi-std`, `yomi-sketch`, `yomi-runs`, `yomi-cli`, `yomi-derive`, `yomi-bevy` and `yomi-sketch-bevy` crates are listed here. The crates share one version.

## 0.3.0 (2026-12-04)

### Breaking

- The `image` cues carry the values after each command, so several cues for one slot at the same stop point can be drawn in order: `ImageCue::Show` has `name`, `x`, `y`, `layer`, `scale`, `flip` and `alpha`, `Move` has `x` and `y`, `Scale` has `scale`, `Alpha` has `alpha`, `Layer` has `layer` and `Flip` has `flip`. The state slice of `image` is version 3; saves of versions 1 and 2 load with their cues dropped (cues are emptied right after a load anyway).

### Changed

- `yomi run` and `yomi debug` print each image cue with its own values (the values after that command), not the last values of the stop point.

### Added

Host API (`yomi-core`):

- `Program::bodies` lists the bodies a text table can replace (plain lines, quote lines, options and translatable command arguments) with their stable ID, derived key, the position of their stop point, the range of the body, and where each character and `${expr}` is in the source (`Body`, `BodyKind`, `BodyPart`, `TextSpan`, `SourcePos`, `SourceRange`).
- `Vm::stop_position` gives the module, label, line and column of the line that made the current stop point (`StopPosition`). It is also available right after a load, `restore` or `reload`.
- `Program::command_calls` lists the calls of host commands written in the scripts, with the command, the label or `fn` containing the call, its range, and for each argument the parameter it is passed to, its range and its value when it is a constant expression (`CommandCall`, `CallArg`). Literals, `const`s, operators and `${expr}` on constants count, and so does a `let` of the label or `fn` with a scalar type, an initial value of this kind (which may use other such `let`s) and no assignment (`let ch = "bgm"` then `@audio.play(ch, …)`). `CallArg::origins` lists the `let`s and `const`s the value came from, with where they are declared (`ValueOrigin`, `OriginKind`).
- `Program::identities` lists the `identity` declarations with where the name and the display name are (`IdentityDecl`).

## 0.2.0 (2026-12-04)

### Breaking

- The minimum supported Rust version is 1.91 (was 1.88).
- The limit of a run counts the cost (amount of work) instead of the number of instructions: 1 per instruction, plus amounts that grow with the size of the values (comparing, searching, sorting and copying lists and maps, elements ÷ 16; making and comparing strings, bytes ÷ 64), so a script that works on large values stops at the same place in every environment. Renamed: `VmConfig::max_cost_per_run` (was `max_steps_per_run`; the default stays 50,000,000), `VmErrorKind::CostLimitExceeded` and the code `cost_limit_exceeded` (were `StepLimitExceeded` and `step_limit_exceeded`), `yomi test --max-cost` and the `max_cost` argument of the MCP `test` tool (were `--max-steps` and `max_steps`).
- **Saves made with 0.1.0 cannot be loaded.** The save format changed from version 12 to version 15, and loading an older save returns `LoadErrorKind::UnsupportedVersion`. Persistent data made with 0.1.0 (version 5) can still be loaded (the format is now version 7); only the read marks of stop points without a stable ID start empty.
- Lines without a stable ID now take part in text replacement through derived keys (`module.label@hash`). `TextTable::template` and `yomi texts template` include those lines, and `missing` now also reports them.
- `yomi release` reports stop points without a stable ID as a warning instead of an error. Pass `--require-ids` to keep the old behavior.
- `trait`, `impl`, `self`, `Self` and `dyn` are reserved words. `Constraint` is no longer `Copy` (it has `Constraint::Trait`).
- `Ty::Struct` and `Ty::Enum` carry type arguments (`Ty::Struct(name, args)`; `args` is empty for types without type parameters), and `TypeDecl` has a new field `params` (the type parameters, with their constraints; empty for types registered by the host). The fields of `VmErrorKind::BadInput` are boxed.

### Added

Language:

- Method-style calls: `x.f(a)` calls a visible function `f` whose first parameter has the type of `x` (`name.trim().len()` after `import std::text`).
- `Option` methods: `is_some`, `is_none`, `unwrap_or`, `or`, `map`, `and_then`, `filter`.
- `e?` inside a function that returns `Option`, `if let`, and `let … else`.
- `let { a, b as c } = value` takes fields out of a struct into variables (`let Type { … } = value` also checks the type). It works in labels, `fn`s and at the top level of the REPL; the new diagnostic `destructure_not_struct` reports a value that is not a struct.
- An integer literal where a `float` is expected is a `float` (`gfx.circle(10, 20, 5, p)`, `let x: float = 1`, `x * 2` when `x` is a `float`). Variables are not converted (`to_float(n)`). A literal over 2^53 in absolute value is the new error `int_literal_not_exact`.
- Recursive types: a `struct` or `enum` may contain itself (`enum Tree { Leaf, Node(list<Tree>) }`) as long as its default value can be made; `recursive_type` now reports only types that need themselves for their default value. Values nest at most 64 levels deep (`MAX_VALUE_DEPTH`, the same as saves); going deeper is the new runtime error `value_too_deep`.
- `if` and `match` are expressions: `let s = if hp <= 0 { "down" } else { "fine" }`. A branch is a value block (statements, then the expression that is its value); an `if` expression needs `else`. A block written over several lines ends its first line with `{`; a one-line block can hold only `let` statements. Stop points cannot be written in a value block. New diagnostics: `if_without_else`, `value_block_without_value`, `not_allowed_in_value_block`, `assign_in_lambda`.
- `yomi fmt` lays out `if` and `match` expressions by width: one line when they fit in 100 columns and their blocks hold only `let`s and a value, otherwise over several lines (the leftmost first). It now also checks that every comment is kept, and lays out multi-line initial values of `save var`, `persistent var` and `const` like statements (a comment at the end of such a line was dropped before).
- `Result<T, E>` with `Ok(x)` and `Err(e)` (any `T` and `E`), patterns `Ok(p)` / `Err(p)`, the methods `is_ok`, `is_err`, `unwrap_or`, `map`, `map_err`, `and_then`, `ok` and `err`, `Option.ok_or(e)`, and `e?` in a `fn` that returns a `Result` with the same error type. `Result` values go into saves and persistent data. The host API has `Value::Result` and `Ty::Result`, and a Rust `Result<T, E>` converts to and from it.
- `fn` with type parameters: `fn first<T>(xs: list<T>) -> Option<T>`. Calls decide the types from the arguments (also in the method form `xs.first()`). New diagnostics: `unused_type_param`, `generic_fn_value`.
- The value of any expression of a function type can be called: `fs[0](1)`, `(f)(1)`, `make()(2)`. New diagnostic: `not_callable`.
- `struct` and `enum` with type parameters: `struct Pair<A, B> { a: A, b: B }`, `enum Tree<T> { Leaf, Node(T, list<Tree<T>>) }`. A type is written with all its arguments (`Pair<int, str>`); the arguments of a value are decided from its fields and the expected type (`Pair { a: 1, b: "x" }`, `let t: Tree<str> = Tree.Leaf`). A recursive use repeats the parameters as they are (`Tree<T>`). Values go into saves as before; the schema writes the arguments (`main.Pair<int, str>`). Types registered by the host cannot have type parameters.
- Traits: `trait Describe { fn name(self) -> str }`, `impl Describe for Item { … }` (also for `int`, `str` and the other scalar types, and `impl<T: Describe> Describe for Box<T>`), default methods, calls in the method form (`x.name()`, for traits of this module and of `import`ed modules) and as `Describe.name(x)`, trait constraints (`T: Describe`), `dyn Describe` values (also in saves) and type patterns that take them apart (`match d { i: Item => … }`). `impl Eq` sets what `==` means (also inside `list`s and fields, and for `contains`), and `impl Ord` with `fn cmp(self, other: Self) -> Ordering` makes a type a sort key (the built-in `enum` `Ordering`). An `impl` goes in the module of the type or of the trait. New diagnostics: `missing_impl_method`, `unknown_impl_method`, `impl_signature_mismatch`, `invalid_impl_target`, `orphan_impl`, `duplicate_impl`, `invalid_dyn`, `dyn_pattern_type`. The host API has `Ty::Dyn` and `Constraint::Trait`. The language server shows traits, `impl`s and their methods in the outline, the workspace search and hovers, finds the references of traits and trait methods (also for renaming), and completes trait methods after `Trait.` and after values of types with an `impl`; `SymbolKind` has `Trait`, `Impl` and `Method`. The REPL accepts `trait` and `impl` (an `impl` of the same trait for the same type replaces the earlier one, and REPL `impl`s may be written for any trait and type); `Declared` and `Def` have `Trait` and `Impl`.
- Constraints on type parameters: `T: Eq` (`==` and `!=`), `T: Ord` (sort keys: `sort`, `sort_by`, `min_by`, `max_by`) and `T: Key` (`map` keys), also combined (`T: Ord + Key`). New diagnostic: `constraint_not_met`. The host API has `TypeParam` and `Constraint`.
- `private` before a top-level declaration hides it from other modules. New diagnostics: `private_item`, `private_not_allowed`.
- The REPL reads statements whose brackets or value blocks span lines, the same as script files: a line that ends with an open bracket waits for the rest (`let x = (1 +` was an error before).
- `const NAME [: type] = constant expression` at the top level of a module. The value is computed at compile time and is not saved. Initial values of `save var` and `persistent var` and default values of parameters may now also be constant expressions. New diagnostics: `const_cycle`, `const_eval_failed`, `assign_to_const`.
- Patterns can nest (`Some(Item(n, _))`), take a condition (`pattern if cond =>`), match struct fields (`Quest { done: true, name }`) and list alternatives (`North | South`). Exhaustiveness is checked over nested patterns and reports the missing values. `let … else` takes the same patterns; `let { … }` reports a refutable pattern. New diagnostics: `refutable_pattern`, `or_pattern_bindings`.
- New diagnostics: `ambiguous_method`, `question_outside_fn`, `question_return_type`, `let_else_not_diverging`, and the text table warning `stale`.

Save and stable IDs:

- Saved positions are found without stable IDs: a save keeps fingerprints of the stop points of the current label and of the `call` lines of each frame, and loading matches them against the edited script. A `#id` is now an optional pin.
- Keys for seen stop points and external assets are derived from fingerprints, with `#id` as an optional override (`Vm::is_read`, `Vm::stop_key`).

Host API (`yomi-core`):

- `Ctx::charge(units)` adds the cost of work done inside a command (an `Err` stops the run with `CostLimitExceeded`), and `.charge_by_size()` / `Registry::charge_by_size` make a command add the sizes of its arguments and result.
- Registered types may contain themselves (`Vec<Self>`, `Option<Box<Self>>`; `Box<T>` maps to `T`). Values from the host (command results, `resume` input, `set_var`) are checked against `MAX_VALUE_DEPTH` with a bounded check (`Value::depth_within`), so a value that is too deep is an error instead of a stack overflow.
- `ProgramCache` and `Registry::revision` to reuse compiled programs in memory.
- A module may have the name of a package in a namespace other than `std` (`frame.yomi` next to `sketch::frame`).
- `Package::NAMESPACE` gives a package a namespace for `import` (`Some("sketch")` makes scripts write `import sketch::gfx`; `STD = true` is the same as `Some("std")`). A module may start with a namespace other than `std` unless its path is a package. Declaration files write it as `"namespace"`, and `PackageDecl::namespace` reports it. LSP completion of `import` follows the namespace (host packages no longer get a `std::` prefix).
- `Registry::no_history` and `PackageReg::no_history` mark a stop command whose stop points leave the history once resumed (for stop points passed every frame). While stopped, the record is the last entry as before, so saves, loads and `pending_stop` are unchanged.
- `Vm::new_shared`, `Vm::load_shared` and `Vm::reload_shared` take the program and the registry as `Arc`s, so the VM borrows nothing (`Vm<'static>`) and a replaced program is freed with the last VM that holds it.
- `Vm::evaluate`, `Vm::evaluate_cached`, `EvalCache`, `Evaluated` and `EvalError` to evaluate expressions at a paused point.
- `Vm::set_frame_variable` and `Vm::set_module_variable` for debuggers.
- `TextTable::insert_with_source`, `TextTable::source`, `TextTable::source_hash`, `TextTable::update` and `TextUpdate` to keep translations in step with edited scripts.
- `Registry::add_decls` adds the declarations of a declaration file to a registry that can run, with stand-in functions for the host's effect and query commands; `Registry::value_from_json` and `Registry::value_to_json` convert values in the form of declaration files.
- After a runtime error, `Vm::call_stack`, `Vm::frame_variables` and `Vm::evaluate` show where the error happened.

Standard packages (`yomi-std`):

- The functions of `text` and `json` add the cost of the sizes of their arguments and results.
- `math` gains `pi`, `tau`, `sqrt`, `hypot`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `exp`, `ln`, `radians`, `degrees`, `lerp_f` and `remap_f` (new error code `math.empty_range`). The square root, trigonometric, exponential and logarithm functions give the same results on every platform (computed with `libm`). `pow_f` is now computed with `libm` too, and `math`'s `RULES_VERSION` is 2, so a save made before reports `math` in `LoadReport::changed_rules`.

Sketches (`yomi-sketch`, new crate):

- The packages `gfx` (the types `gfx.Color`, `gfx.Paint`, `gfx.Anchor` and `gfx.Shape` with circles, rectangles, lines, text and images; text is placed by one of nine anchors, images by name in their own size or a given size, and query commands that make shapes and convert colors: `rgb`, `rgb255`, `hex`, `hsv`, `lerp_color`, `to_hex`, `text`, `text_at`, `image`, `image_sized`, `with_image_alpha` and more; groups that nest and carry a transform (`gfx.group`, `gfx.translate`, `gfx.rotate`, `gfx.scale`; scale, then rotate, then move; angles in radians, clockwise on the screen), polygons, polylines, cubic Bézier curves, ellipses and arcs with the types `gfx.Point` and `gfx.Transform`; paths made of segments (`gfx.move_to`, `line_to`, `quad_to`, `cubic_to`, `arc_to`, `close`) with several outlines and a fill rule, non-zero or even-odd (`gfx.path`, `gfx.path_with`); lines and outlines are drawn with a `gfx.Stroke` (color, width, cap and join; `gfx.pen`, `gfx.with_cap`, `gfx.with_join`) taken by `gfx.line`, `gfx.polyline`, `gfx.bezier`, `gfx.arc`, `gfx.stroke` and `gfx.fill_stroke`) and `frame` (`frame.size`, and `frame.next(shapes) -> frame.Tick`, a stop command that leaves the history once resumed; `frame.Tick` holds the elapsed seconds and the input of the frame: mouse position and buttons, keys by W3C code names, typed text and wheel). Scripts write `import sketch::gfx` and `import sketch::frame`, draw with pure `fn`s that return a `list<gfx.Shape>`, and take the tick apart with `let { dt, input } = @frame.next(shapes)`; the host draws the shapes and resumes with a `frame.Tick` (`yomi_sketch::frame::Tick::idle(dt)` makes one without input). `yomi_sketch::register` registers both, `yomi_sketch::error_codes` lists their error codes, and `yomi_sketch::test_answers` gives the answers to try when exploring.

Sleeping runs (`yomi-runs`, new crate):

- `Runs` keeps many runs of one program as saves in a store and resumes them when events arrive (`deliver`) or time limits pass (`tick`). `event.wait` and `flow.wait` are handled by `Runs`; other stop commands go to a `Handler`, which answers at once, puts the run to sleep (answered later with `resume`) or makes it fail. Time limits are absolute times computed when a run starts to wait (`Clock`, `SystemClock`, `ManualClock`), so saves and scripts do not change.
- A run has a free-form name given by the host (`RunId`) and a number given by `Runs` (`RunKey`: a `Group` and a sequence number that is never reused). The store has a default group with a random name; `start_in` numbers a run in another group. Stores can be moved or merged without number collisions.
- A save that cannot be loaded is quarantined and kept (`retry` after fixing the script); a run that failed keeps the save from before and can go back to its wait (`revive`). Other runs go on. The script's persistent data is shared by all runs.
- Stores: the `Store` trait, `MemoryStore`, and `DirStore` (a directory with one save and one JSON index entry per run, named by the run's number).

Bevy (`yomi-bevy`, `yomi-sketch-bevy`; now published, version 0.2.0 like the other crates):

- `YomiRunner::persistent(bytes)` gives a new runner the persistent data written by `save_persistent` (such as after the app starts again). `YomiRunner::restart` keeps the persistent data the run has.
- `YomiPlugin::config(VmConfig)` and `YomiRunner::config(VmConfig)` set the limits of a run (cost, value sizes, history length).
- Both crates need Bevy 0.20 and Rust 1.97.1 or later.

Tools (`yomi-cli`):

- The MCP server has text table tools: `texts_check` (missing, unused and stale translations and number errors, with keys and messages), `texts_template` (a template table), `texts_update` (the table rewritten to match the scripts, with the moved and added keys; nothing is written) and `texts_entries` (each body with its key, original, translation and state, to ask for translations). The table is given as text (`table`) or as a file on the machine (`table_path`).
- The MCP server can play a script a stop at a time: `play_start` runs it in the sandbox to the first place that needs an answer (a choice, `input.*`, `event.wait` or a command of `decls`), and `play_answer` answers it (written as a line of `yomi run`, or JSON for the host's commands) and runs on. Each step returns a new state ID (`p1`, `p2`, ...) and leaves the old one as it was, so answering an older state tries another branch. `play_inspect` shows the stop, the call stack with local variables and the module variables; `play_eval` evaluates an expression; `play_set` writes a variable into a new state; `play_export` returns the save and the persistent data in base64. The server keeps the latest 256 states.
- The built-in registry of `yomi` includes the sketch packages, so `check`, `test`, `lsp` and the MCP tools accept `import sketch::gfx` and `import sketch::frame`. `yomi run` shows `frame.size` and `frame.next` as one line each and goes to the next frame (1/60 s later, without input) on Enter; the end of the input ends the run, and `--auto` goes on without reading. `yomi test` answers `frame.next` with 1/60 s. `yomi decls` and `yomi codes --packages` include the sketch packages.
- `yomi test --decls` and `--answer` explore scripts that use the host's commands: `bool` and plain `enum` answers are tried by themselves, other answers can be given. The MCP `test` tool takes `path`, `root`, `decls` and `answers`.
- `yomi debug` and `yomi dap` stop at runtime errors, where the call stack, variables and expressions can be inspected (`exceptionBreakpointFilters` and `exceptionInfo` in DAP).
- `yomi texts update` rewrites a text table to match the script, keeping the translations of edited lines; `yomi texts check` then reports them as `stale` for review.
- `yomi debug`: breakpoint conditions, hit counts and log messages, `set`, and expression evaluation in `print`.
- `yomi dap`: conditional breakpoints, `hitCondition`, log points, `stepBack` and `reverseContinue`, `setVariable`, `restart`, and expression evaluation.
- `yomi lsp`: code actions that add stable IDs, signature help, and inlay hints (including multi-line calls and `for` variables), and completion after function calls.
- The VS Code extension registers `yomi dap` as a debugger.

### Changed

- Chains of `list` methods written with lambda literals (`xs.filter(f).map(g).sum()` and similar) run as one loop without building the intermediate lists. The order in which functions of different stages are called is unspecified.
- Local variables are moved instead of copied at their last use, and the code of labels and functions is shared between copies of a `Program`.
- Exploration (`explore`, `yomi test`) no longer tells states apart by the labels entered or the stop points passed when the script does not read them (`visited`, `seen`), so fewer states are counted.
- The order of the keys in the JSON of `yomi test --json` is not specified.

### Fixed

- `yomi fmt` no longer drops the `( )` around a struct literal in the head of `if`, `while`, `match` and `for`, nor around a command written alone on the right of `let` or `=` (`let x = (@f())`), and no longer drops a `choice {` written as the body of an option. Before, it refused to write those scripts.
- A condition on a `match` arm (`pattern if cond`) that read the matched variable for the last time could move it out, so the later arms saw an empty value.
- `json.keys` and the documents written by `json.set`, `json.remove` and `json.get_raw` keep their keys in code point order even when another crate in the build turns on the `preserve_order` feature of `serde_json`. The same holds for declaration files written by `Registry::export_decls`.

## 0.1.0 (2026-11-23)

- First release.
