# yomi-derive

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-derive/README.md) | 日本語

Yomi 言語の `#[derive(YomiType)]` です。Rust の `struct`・`enum` を、台本のコマンドの引数・戻り値にできる型にします。直接は使わず、`yomi-core` が再公開している `yomi_core::YomiType` を使ってください（生成するコードは `::yomi_core` を参照します）。

フィールド・バリアントに `#[yomi(rename = "名前")]` を付けると、台本での名前を変えられます。フィールドの名前は、Yomi の予約語（`end`・`label`・`map` など）でも使えます。

型を変えたあとも前のセーブを読めるように、型・フィールド・バリアントに `#[yomi(alias = "旧い名前")]` を付けると、保存した値の旧い名前を読めます。フィールドに `#[yomi(default)]`（`Default` の値）か `#[yomi(default = "関数のパス")]` を付けると、そのフィールドを持たない保存した値に、その値を入れます。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
