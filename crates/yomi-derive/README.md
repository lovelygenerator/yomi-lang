# yomi-derive

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-derive/README.ja.md)

`#[derive(YomiType)]` for the Yomi language. It turns a Rust `struct` or `enum` into a type that can be an argument or a return value of a script command.

Do not use it directly. Use `yomi_core::YomiType`, which `yomi-core` re-exports (the generated code refers to `::yomi_core`).

```rust
use yomi_core::YomiType;

#[derive(YomiType)]
#[yomi(namespace = "game")]
struct Chara { name: String, hp: i64 }
```

`#[yomi(rename = "name")]` on a field or variant changes its name in scripts. Field names may be reserved words of Yomi (`end`, `label`, `map`).

To keep saves readable after the type changes, `#[yomi(alias = "old")]` on the type, a field or a variant gives an old name that saved values may have, and `#[yomi(default)]` (the `Default` value) or `#[yomi(default = "path::to::function")]` on a field gives the value a saved value without the field takes.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
