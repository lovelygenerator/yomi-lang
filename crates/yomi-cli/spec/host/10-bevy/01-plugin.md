## 10.1 プラグインと登録

```rust
App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(
        YomiPlugin::new(|reg: &mut Registry| {
            reg.stop::<(String,), ()>("ui::say")?;
            reg.bind(Sugar::Plain, "ui::say")?;
            Ok(())
        })
        .script("scripts/main.yomi")
        .script("scripts/shop.yomi")
        .immediate(["ui::say"]),
    );
```

- `YomiPlugin::new(f)` の `f` は、`Registry` に、ゲームのコマンド・型・糖衣の束縛を登録する関数（`Result<(), RegistryError>` を返す）。標準パッケージ（`yomi_std::register_all`）は、`f` の前に登録される（`without_std()` で外せる）。登録に失敗したら、プラグインの組み立てで panic する。
- 登録表は 1 つのアプリに 1 つで、すべての実行が共有する。
- `.script(path)` で、台本のファイルを既定のプログラムに足す（`AssetServer` のパス）。モジュール名は、ファイル名の拡張子を除いたもの（`scripts/shop.yomi` は `shop`）。モジュール名が重なる、または識別子でないと、読み込みの失敗として扱う。
- `.program(name, paths)` で、名前つきのプログラムを足す（10.2）。`name` は空でなく、重ならない（違うと panic する）。実行時に足すときは、`YomiAddProgram`（10.2a）。
- `.immediate(names)` で、**止まらずに返すコマンド**を指定する（10.3）。
- `.config(cfg: VmConfig)` で、実行の設定の既定（実行の上限・値の大きさ・履歴の件数など。host/01-execution.md の 1.9）を決める。既定は `VmConfig::default()`。`start`・`seed`・`persistent_data` は、実行ごとの値（10.3）で置き換える。`load_policy` は、`.load_policy(…)` を呼んだら、その値で置き換える（呼んだ順によらない）。
