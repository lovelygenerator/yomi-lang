# Yomi for VS Code

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/editors/vscode/README.ja.md)

Syntax highlighting for `.yomi` files (core language files `name.yomi` and script DSL files `name.script.yomi`), with a connection to the Language Server (`yomi lsp`) and the debugger (`yomi dap`). The Language Server tells the kind of a file by its name (script DSL syntax in a core language file is a warning).

## Getting started

<a id="install-yomi"></a>

1. Put the `yomi` command on your PATH (`cargo install yomi-cli`, or a prebuilt binary from the Releases). If it is not on the PATH, write its path in the setting `yomi.server.path`.
2. Install the extension (from the Marketplace, or a `.vsix` from the Releases with "Install from VSIX").
3. Open a `.yomi` file: the Language Server starts.

To work on the extension: run `npm ci` in this directory, open it in VS Code and press F5. Build a `.vsix` with `npx @vscode/vsce package`.

<a id="update-yomi"></a>

### Updating `yomi`

The extension and the `yomi` command have versions of their own, and this extension needs `yomi` 0.5.1 or later. With an older one, correct scripts may be shown as errors. The extension tells you when the command is too old, or not found.

1. Close all the windows of VS Code. On Windows, `yomi.exe` cannot be replaced while the Language Server is running.
2. Run `cargo install yomi-cli --locked`, or replace the prebuilt binary with the one from the Releases.
3. Check that `yomi --version` shows the new version, and open VS Code again.

If the version is still the old one, another `yomi` comes first on the PATH (`where.exe yomi` on Windows and `which -a yomi` elsewhere show them all), or `yomi.server.path` points to an old one.

## Settings

| Setting | Meaning |
| --- | --- |
| `yomi.server.path` | The path of the `yomi` command (`yomi` by default; used for both `yomi lsp` and `yomi dap`) |
| `yomi.server.decls` | The declaration file of the host's registry (the JSON written by `yomi decls`). When empty, `host.decls` of `yomi.toml` (per project), or else the built-in registry |

The Language Server offers diagnostics, completion, go to definition, references, hover, rename, highlighting of the same name, outline, workspace symbols, formatting, code actions (replacing a misspelled name with a suggestion, rewriting old forms, the same fixes as `yomi fix` such as adding `mut` or `pub` or a missing `use` or match arm, and adding stable IDs), signature help and inlay hints. Inside string arguments it completes the values the host allows (such as metric names) and the keys allowed in a `map`, with their descriptions in completion and hover. Hovering a command, a type or a built-in method (of `str`, `list` and so on) shows its description and examples in the display language. Traits and `impl`s are covered by the outline, go to definition, references, rename and completion.

Contract files (`name.contract.yomi`) are a language of their own (`yomi-contract`) with their own highlighting. The Language Server reads them with the scripts of the workspace: diagnostics (reading errors and names that the scripts do not have), completion of keywords, modules, labels, stop point IDs, commands and module variables, hover, go to definition (into the scripts), the outline, formatting (the same as `yomi fmt`) and rename. Renaming a label or a module variable in a script also renames it in the contract files, and renaming it in a contract file renames it in the scripts.

## Debugging

Open a `.yomi` file and press F5 (or "Run and Debug") to start `yomi dap`. The `type` of the launch configuration (`launch.json`) is `yomi`.

| Field | Meaning |
| --- | --- |
| `program` | The entry file (required; `${file}` by default) |
| `root`, `start`, `seed`, `texts`, `store` | The same as the options of the same names of `yomi run` |
| `stopOnEntry` | Stop at the first line (true by default) |

What it can do (the specification of `yomi dap` is section 6.19 of `spec/host/06-cli/`):

- Breakpoints, stepping (in, over, out), pausing, the call stack and variables.
- Conditional breakpoints (one comparison or a `bool` expression, such as `n == 3` or `n % 2 == 0`), hit conditions (`hitCondition`, such as `>= 3` or `% 2`) and log points (`logMessage`, where `{name}` is replaced with the variable's value).
- Evaluating expressions (watch, hover, debug console) and changing variables (the value is an expression).
- Going back to a stop point (`stepBack`, `reverseContinue`: rolling back by the script's stop points) and starting again (`restart`).
- Stopping on runtime errors (the exception breakpoint "Runtime errors", on by default). At the place it stopped, the call stack, variables and expressions can be inspected; the run cannot go on.

Answer the script's stop points (lines, choices, inputs) in the debug console, with the same one line as an answer to `yomi run` (a leading `:`, as in `:step`, changes how it goes on after the answer).
