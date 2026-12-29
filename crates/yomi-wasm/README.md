# yomi-wasm

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-wasm/README.ja.md)

The JavaScript API of Yomi for the Web (WebAssembly through `wasm-bindgen`): check, format, compile, run, save and load Yomi scripts in a browser or Node.js, and answer an editor's queries (completion, hover, signature help, definitions, renaming, code actions).

It is not published on crates.io: build it from the repository ([Building](#building)).

```js
import init, { Yomi } from "./pkg/yomi_wasm.js";

await init();
const decls = JSON.stringify({
  format: "yomi-decls", version: 3,
  commands: [{ name: "ui::say", kind: "stop", params: [{ name: "text", type: "str" }], returns: null }],
});
const yomi = new Yomi({ lang: "en", decls });
const program = yomi.compile([{ name: "main", text: 'label start {\n  @ui::say("hello")\n}\n' }]);
const run = program.start();
run.next();       // { kind: "stop", command: "ui::say", args: ["hello"], id: null, position: { … }, fiber: 0 }
const save = run.save();  // Uint8Array
run.resume(null);
run.next();       // { kind: "end" }
```

- `Yomi` holds the registry and the language of texts (`en` or `ja`). All the packages of `yomi-std`, `yomi-present`, `yomi-sketch` and `yomi-ui` are registered, and `store` of `yomi-store`, which each `Program` answers itself with SQLite in memory (`storeMigrate` makes the tables, and `storeExport` and `storeImport` give and take the database as bytes to keep); the host's commands are given as a declaration file (JSON). JavaScript answers their stop commands with `Run.resume`; effect and query commands from the declarations run as stand-ins that return the initial value of their type.
- `check` returns diagnostics with their text, `format` formats a module, `compile` makes a `Program`. `Program.start` and `Program.load` make a `Run`: `next`, `resume`, `save`, `startLabel`, `callFn`, `isIdle`, and for fibers `waiting`, `resumeFiber`, `failedFibers` (the fibers a runtime error ended), `fibers` (the live ones) and `fiberEvents` (those started and ended, with `recordFibers: true`). `commandWarnings` gives the warnings commands left without stopping the script (such as `image::move` on an empty slot). `elapse` lets time pass for the `flow::wait`s, and `shapes` gives the shapes of `frame::next` as an array of numbers.
- Values are passed as the JavaScript values of their JSON form (the form of the declaration file's `default`). **An `int` beyond ±(2^53 − 1) cannot be represented exactly by a JavaScript number, so it is rounded.**
- The VM gets JavaScript's `Date.now()` as its clock.
- The editor queries take the sources, a source name and a 1-based line and character column: `complete`, `hover`, `signatureHelp`, `inlayHints`, `definition`, `references`, `prepareRename`, `rename`, `highlights`, `outline`, `workspaceSymbols`, `codeActions`, `dialectActions` (the rewrites a dialect's converter offers at a position). Completion and hover describe commands, types and built-in methods (with examples) in the language of `lang` (changed with `setLang`).
- `report(sources, { start, maxStates })` does the checks of `yomi report` that need only the scripts (check, format, tests, paths, coverage and contract attributes) and returns one verdict with the state, the counts and the problems of each. It can take long, so call it in a worker.
- `dialectLower(sources, name)` returns what a dialect file lowers to: the core source, the line numbers, the spans, the converter's problems and the mappings that do not fit the files (unstable).
- Errors are thrown as `Error`s named `YomiError` with `kind` (`compile`, `decls`, `format`, `value`, `runtime`, `load`, `rename`), and `diagnostics` or `code`.

## Building

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <the version of wasm-bindgen in Cargo.lock>
cargo build -p yomi-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/yomi_wasm.wasm
```

Use `--target nodejs` for Node.js, or `--target bundler` for bundlers. The specification is `spec/host/16-wasm.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the API may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
