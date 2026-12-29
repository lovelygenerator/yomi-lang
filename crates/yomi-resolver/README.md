# yomi-resolver

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-resolver/README.ja.md)

Reads the project files of the Yomi scripting language for tools: `yomi.toml`, workspaces, the dependencies on packages written in Yomi (`[dependencies]`, `yomi.lock`) and the modules (`.yomi` files) of a project. The `yomi` command is built on it; use it to make another tool or a player that reads a project the same way.

```rust,no_run
use std::path::Path;
use yomi_resolver::{deps, modules, project};

let file = project::find(Path::new("game")).expect("yomi.toml");
let (project, _issues, _text) = project::load(&file);
let project = project.expect("no errors");
let loaded = deps::resolve(&project, &deps::Options::default()).expect("dependencies");
let mut files = modules::collect_dir(&project.root).expect("modules");
loaded.extend(&mut files).expect("names and uses");

let options = project::with_packages(project::options_with(&loaded.dialects), &loaded);
let compiled = yomi_core::compile(&modules::sources(&files), &yomi_core::Registry::new(), &options);
let compiled = project.lints.apply_result(compiled, Some(&loaded));
```

- Problems are codes with arguments (`project::Issue`), without texts; the tool shows them in its own words.
- Nothing is kept for the process and nothing is printed. Only `deps::resolve` writes: `yomi.lock`, and git dependencies taken with the `git` command into `$YOMI_HOME`.
- Hosts that only run compiled programs do not need this crate.

The specification is `spec/host/24-resolver.md` (the API) and `spec/host/06-cli/22-project.md`, `23-dependencies.md` (the files) in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

The API is unstable while the version is 0.x.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
