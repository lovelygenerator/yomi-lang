# yomi-runs

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-runs/README.md) | 日本語

yomi の台本の、休眠する多くの実行を保存先に置き、イベントが届いたときや期限が来たときに再開します。承認フロー・問い合わせ対応・ボットなど、何日も待つ台本のためのクレートです。

```rust
let mut runs = Runs::new(program, registry, VmConfig::default(), DirStore::open("data")?, handler)?;
runs.start(RunId::new("req-1")?, None)?;        // 最初の待ちまで進めて保存する
runs.deliver("approved", "{}", None)?;           // "approved" を待っている実行を再開する
runs.tick()?;                                    // 期限が来た実行を再開する
```

- `event::wait`・`flow::wait`（`yomi-std`）は `Runs` が扱います。ほかの停止型コマンドは、ホストの `Handler` が、すぐに答えるか、休眠させるか（あとで `Runs::resume`）、失敗にするかを選びます。
- 期限は、索引に持つ絶対時刻です。セーブと台本は変わりません。時計は替えられます（テストには `ManualClock`）。
- 実行は、ホストが付ける名前（`RunId`。自由な文字列）と、番号（`RunKey`。グループと連番）を持ちます。保存先を移したりまとめたりしても、番号は衝突しません。
- 台本を変えてロードできなくなったセーブは隔離します（`retry`）。失敗した実行は、前の待ちに戻せます（`revive`）。ほかの実行は続きます。
- 台本の永続データは、すべての実行で共有します。
- 保存先は、`MemoryStore`・`DirStore`、または自分で実装する `Store`（データベース）です。
- `Observer`（`Runs::with_observer`）で、実行の 1 歩ごとの様子を見て、索引に文脈を覚えられます。`yomi-otel` は、これで 1 つの実行を 1 つの OpenTelemetry のトレースにします。

実行は、1 つのスレッドで 1 つずつ進めます。配達は「少なくとも 1 回」で、保存の前にプロセスが止まると、実行は前の待ちのまま残り、同じイベントを配り直せます。仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/12-runs.md` にあります。

0.x の間は、API とディレクトリの保存先の形式が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
