# yomi-cli

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-cli/README.ja.md)

The `yomi` command of the yomi language: a small, statically typed scripting language that you embed in a Rust application, whose scripts can stop, be saved and resume.

```bash
cargo install yomi-cli
yomi check main.yomi     # check without running
yomi run main.yomi       # run, stopping at each stop point
yomi repl                # try expressions, statements and declarations
```

- `yomi test`: explore the branches of a script and compare the output with golden files (`--frames` explores a label started in every frame with candidate arguments)
- `yomi debug`: a line-by-line debugger in the terminal; `yomi dap`: the same debugger over the Debug Adapter Protocol for editors
- `yomi lsp`: a Language Server for editors (diagnostics, completion, go to definition, references, hover, rename, highlights, symbols, formatting, code actions, signature help, inlay hints)
- `yomi mcp`: an MCP server for AI agents (checking, listing reserved words, diagnostic codes and the values the host allows (such as metric names), reading the specification and the guide, running and testing in a sandbox, playing a script a stop at a time with inspection, evaluation and changing variables, and checking, making and updating text tables). Put `{ "command": "yomi", "args": ["mcp"] }` in the client's configuration.
- There are also `fmt` (format scripts), `release` (checks before a release), `schema` and `migrate-init` (save migrations), `assign-ids` (add stable IDs), `decls` (declaration files), `allowed` (list allowed values, such as the metrics a host declared), `codes` (list diagnostic codes) and `texts` (text replacement tables, including `texts update`). See `yomi --help` for the full list.
- `lsp` and `mcp` are features (enabled by default) and can be left out: `cargo install yomi-cli --no-default-features`.
- Messages are shown in English or Japanese (`--lang`, or the environment variables `YOMI_CLI_LANG`, `LANG` and so on).

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
