# yomi-cli

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-cli/README.ja.md)

The `yomi` command of the Yomi language: a small, statically typed scripting language that you embed in a Rust application, whose scripts can stop, be saved and resume.

```bash
cargo install yomi-cli
yomi check main.yomi     # check without running
yomi run main.yomi       # run, stopping at each stop point
yomi repl                # try expressions, statements and declarations
yomi new my-game         # a new project from a template
```

- `yomi new` and `yomi init`: make a project from a template (`--template game`, the default, for a sketch game; `script` for the script DSL; `flow` for a flow with a host's stop command, its declaration file and a contract; `lib` for a library). The files pass `yomi check` and `yomi test` as they are. `yomi verify --init` writes a skeleton of a contract from a script: a `reach` for each label, `can always end`, and the answers the search would try for each host's stop command. Each project template has a `README.md` of what to write next. `yomi new --file <module|script|test|contract> <module>` adds one file to the project (placed by `modules.root` and the kind). `--json` prints the files with their texts and the next commands, and `--dry-run` writes nothing (also for `yomi verify --init`). The MCP server has the same as the tools `new` (with `file`) and `contract_skeleton`

- `yomi test`: run the `#[test]` fns and labels (labels play a game frame by frame), explore the branches of a script and compare the output with golden files (labels with `#[explore(skip)]` are not gone into; `--frames` explores a label started in every frame with candidate arguments)
- `yomi debug`: a line-by-line debugger in the terminal; `yomi dap`: the same debugger over the Debug Adapter Protocol for editors
- `yomi lsp`: a Language Server for editors (diagnostics, completion, go to definition, references, hover, rename, highlights, symbols, formatting, code actions, signature help, inlay hints)
- `yomi mcp`: an MCP server for AI agents (checking and fixing, listing reserved words, diagnostic codes and the values the host allows (such as metric names), reading the specification and the guide, running, testing and checking contracts in a sandbox, the project model, playing a script a stop at a time with inspection, evaluation and changing variables, and checking, making and updating text tables). Put `{ "command": "yomi", "args": ["mcp"] }` in the client's configuration.
- `yomi verify`: check the contracts of a script (`name.contract.yomi`) by exploring its branches; `yomi model` writes the project model (labels, stop points, transitions, module variables, contract rules) as JSON, and `yomi diagram` draws charts from it and from the results of `verify`, `test` and `compat` (`labels`, `variables`, `path`, `coverage`, `states`, as text, SVG or HTML); `--html` of these three commands writes a report with the charts
- `yomi report`: the quality of a project at a glance: runs the check, the format check, the tests, the exploration, the contracts and the check of old saves in one go, and shows the overall result and the state of each on the terminal, as JSON or as one HTML file with charts
- `yomi runs`: sleeping runs of a script in a directory store, shared by agents and people as a task board (`start`, `list`, `show`, `answer`, `deliver`, `tick`); each run keeps a journal (`log`) that `replay` runs again with the current script. The MCP server has the same as the `runs_*` tools
- There are also `build` (compile a script ahead of time; `yomi run` runs the file), `fmt` (format scripts), `release` (checks before a release, freezing the schema and save samples), `compat` (check that old saves load and go on), `eval` (evaluate an expression of a script and print its value, such as CSS or JSON that the script builds), `schema` and `migrate-init` (save migrations), `assign-ids` (add stable IDs), `fix` (rewrite what diagnostics point at into the new form, such as adding `mut`), `decls` (declaration files), `allowed` (list allowed values, such as the metrics a host declared), `codes` (list diagnostic codes) and `texts` (text replacement tables, including `texts update`). See `yomi --help` for the full list.
- A project file `yomi.toml`, found from the script's directory upward, gives the defaults of the module root, the entry script, the declaration file and the warning levels (`[lints]`), so `yomi check` needs no arguments. The command line takes priority. Its `[dependencies]` read libraries written in Yomi by `path` or `git` (with `tag` or `rev`), pinned in `yomi.lock`; `yomi fetch`, `yomi update` and `yomi vendor` manage them. A workspace (`[workspace]`) shares one `yomi.lock` among its members; `-p <name>` chooses one and `--workspace` runs `check`, `test`, `fmt`, `assign-ids`, `texts` or `allowed` on all.
- With a declaration file (`--decls`), `yomi run` and `yomi repl` run scripts that use the host's commands: at a host's stop command you type the return value as JSON.
- `yomi run`, `yomi repl`, `yomi debug` and `yomi dap` answer the stop points of `store` (tables of rows) themselves: with an empty memory, or with an SQLite file given by `--store` or by `[store]` in `yomi.toml`. `yomi store schema` writes the SQL that makes the tables of `[store.tables]` fit their structs.
- `lsp`, `mcp` and `runs` are features (enabled by default) and can be left out: `cargo install yomi-cli --no-default-features`.
- Messages are shown in English or Japanese (`--lang`, or the environment variables `YOMI_CLI_LANG`, `LANG` and so on).

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
