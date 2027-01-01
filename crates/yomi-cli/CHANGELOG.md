# Changelog

Changes to the `yomi-cli` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-cli` has its own version.

## 0.5.2 (2027-01-01)

### Added

- `yomi verify` lists the rules of the contracts that no path tried, such as a `requires` of a label that nothing enters or a `protocol` of a command that nothing stops at. They used to be counted in "Every rule holds". `--require-tried` makes them a failure, the JSON has them in `untried`, and the HTML report and `yomi report` (as needing attention) show them too.
- The VS Code extension is on the [Marketplace](https://marketplace.visualstudio.com/items?itemName=yomi-lang.yomi). It has an icon now, and tells you when your `yomi` is too old or missing. Its changes are in [its own changelog](https://github.com/lovelygenerator/yomi-lang/blob/main/editors/vscode/CHANGELOG.md).

### Fixed

- `yomi check`, the Language Server, `yomi mcp` and other commands that check scripts could not read dialect files in a project with a declaration file (`decls` of `[host]` in `yomi.toml`, or `--decls`): every one was `dialect_failed` with `decl_only_registry`. `yomi run` and `yomi test` were not affected.
- `yomi check`, the Language Server and `yomi mcp` reported `const_eval_failed` for every constant that calls a `const fn`, and `division_by_zero` and the like for constants made from standard queries such as `text::len`, in a project with a declaration file. `yomi run` and `yomi test` were not affected.
- The tools of `yomi mcp` did not read `[dialects]` of the project (or of its dependencies) found from `path`, so every dialect file was `dialect_converter_missing`. `check` and `fix` now also leave out the warnings in dependencies, as `yomi check` does.
- `yomi store schema` and other commands read the whole drive when `modules.root` of `yomi.toml` or `--root` was the top of a drive (`/`, `C:\`), which took minutes on Windows. It is an error now, also for `root` of `yomi mcp` and `yomi dap`.
- `yomi run` did not say when `:load` or `:reload` went back to an earlier stop point because the inputs could not be given again (a script that holds an iterator). It does now.

## 0.5.1 (2026-12-31)

### Security

- **A project from someone else could make `yomi check` overwrite a file outside it** through a git dependency that holds a symbolic link (fixed in `yomi-resolver`).
- The SQL of `store.migrations` can no longer open other files: `ATTACH` and `VACUUM INTO` fail. They could make and change files outside the project, also in `yomi test` and `yomi store schema`.
- `yomi test --update`, `yomi runs` and the files named by `--output`, `--out`, `--html` and `:save` are no longer written through a symbolic link: the link is replaced by the file. Devices and pipes such as `/dev/stdout` are written to as before.
- **A `yomi.lock` from someone else could delete a directory outside the project or write a file there** (fixed in `yomi-resolver`).
- **A short script could end the process, run without end or use up the memory, also in `yomi check` and in an editor** (fixed in `yomi-core`).
- Commands that write files of the project (`fmt`, `fix`, `assign-ids`, `build`, `new`, `schema`, …) no longer write through a symbolic link that was put at the name of their temporary or new file.
- The `runs_*` tools of `yomi mcp` no longer fetch dependencies or write `yomi.lock`, like the other tools.
- **A `yomi.toml` from someone else could run a command** through the `git` URL of a dependency (fixed in `yomi-resolver`). Do not run 0.5.0 on a project you do not trust; update to this version.

### Added

- `:load` and `:reload` of `yomi run`, and `yomi compat`, name the variables that made a position lost.

## 0.5.0 (2026-12-29)

### Added

- `yomi test` and `yomi verify` do not go into `#[explore(skip)]` labels: they go on once with each value such a label can return, and list the labels (`skipped_labels` in the JSON). Golden files hold the value as `answer main::game -> true`. `yomi report` shows the number of such labels with the coverage.
- The package `ui` (`yomi-ui`) is in the built-in registry. At `ui::show`, `yomi run` lists the texts and the parts with their ids, and takes the id of a part (`close`), an id and a value (`volume 40`, `name Mori`, `day 2026-12-25`, `ink #ff0000`, `map 10 20`) or an empty line to go back; `yomi test`, `verify` and `compat` try every part, and the MCP tool `play_answer` takes the same answers.
- At `ui::frame`, `yomi run` shows the screen like at `ui::show`: an empty line goes to the next frame, a line of a part gives its event, and `Escape` goes back. A key of an `ui::canvas` is written after its id (`room ArrowUp`). `yomi test` runs `#[test]` labels that show screens (`ui::answer`, `play::frame`).
- `yomi report`: runs `check`, `fmt --check`, `test`, `verify` and `compat` in one go and shows the overall result and the state of each check at a glance, on the terminal, as JSON (`--json`) or as one HTML file with charts (`--html`).
- `yomi.toml`: `[time]` with `steps-per-second` counts `flow::wait` in fixed steps on the virtual clock of `yomi run`, `test`, `verify`, `debug`, `dap` and the MCP tools, as a game does that sets the same number.
- `yomi run`: the command `:wait` passes the time to the end of the next `flow::wait`, and `:wait 2.5` passes 2.5 seconds, so that a time limit can run out before an answer.
- `yomi test` runs `#[test]` labels, which play a game frame by frame (`sketch::play`), and shows the frames given (`frames` in the JSON). `--max-frames` limits them, and recordings are read from `tests/recordings`. The `test` tool of `yomi mcp` takes `recordings`.

### Fixed

- `yomi run`: `:back 3` ignored the number and went back one stop point. `:back [count]` now goes back that many; when there are not that many, it says how many there are and stays.
- `new` of `yomi mcp` with `file` returned an absolute path instead of one relative to the project when the directory of the file did not exist yet and `path` went through a symbolic link (or a short name on Windows).
- `yomi verify` said that there were no contracts when only `fn`s (no labels) had contract attributes.
- `yomi test --json`: `args` of a failed `assert` was empty. It now has `condition`, `left`, `right` and `message`.

### Changed

- `yomi test` and `yomi verify` (and `test` and `verify` of `yomi mcp`) try every order in which fibers that wait at the same time can be answered; `--orders stopped` (`orders`) tries only the order in which they stopped, as before. Such paths show the other fibers as `[fiber N]`, have `fiber` in the steps of `path` in the JSON, and an `order` line in the golden file when the order changes the output.
- `yomi run`, `yomi debug`, `yomi dap` and `play_*` of `yomi mcp` end `flow::wait`s on a virtual clock: when several flows wait, the one with the least time left ends first, after the stop points that need an answer (they were answered in the order they stopped). A frame of a sketch passes 1/60 second. The output of such scripts, and their golden files, can change.
- `yomi run` and `yomi debug` write a warning for each fiber that fails, go on, and end with exit code 1. `yomi test` and `yomi verify` report such a path as an error, as before.
- `yomi dap` writes the same warning to the debug console, and `play_start` and `play_answer` of `yomi mcp` to `stderr`.
