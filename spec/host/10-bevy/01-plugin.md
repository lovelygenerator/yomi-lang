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

- `YomiPlugin::new(f)` の `f` は、`Registry` に、ゲームのコマンド・型・糖衣の束縛を登録する関数（`Result<(), RegistryError>` を返す）。標準パッケージ（`yomi_std::register_all`）と演出のパッケージ（`yomi_present::register`）は、この順で `f` の前に登録される（`without_std()`・`without_present()` で、それぞれ外せる）。登録に失敗したら、プラグインの組み立てで panic する。 <!-- rule: bevy-plugin.new -->
- 登録表は 1 つのアプリに 1 つで、すべての実行が共有する。 <!-- rule: bevy-plugin.one-registry -->
- `.script(path)` で、台本のファイルを既定のプログラムに足す（`AssetServer` のパス）。モジュール名は、ファイル名の拡張子を除いたもの（`scripts/shop.yomi` は `shop`）。モジュール名が重なる、または識別子でないと、読み込みの失敗として扱う。 <!-- rule: bevy-plugin.script -->
- `.program(name, paths)` で、名前つきのプログラムを足す（[10.2](02-assets.md#102-台本のアセットとコンパイル)）。`name` は空でなく、重ならない（違うと panic する）。実行時に足すときは、`YomiAddProgram`（[10.2a](02-assets.md#102a-実行時に足すプログラム)）。 <!-- rule: bevy-plugin.program -->
- `.module(name, source)` で、コア言語のモジュールを、名前と文字列で足す。ライブラリのモジュールを、`include_str!` で実行ファイルに入れるときに使う。
  - `name` は `::` を含んでよい（`"tables::field"` は、台本から `use tables::field::Field` のように使う）。 <!-- rule: bevy-plugin.module.name -->
  - すべてのプログラム（既定のもの・`.program`・`YomiAddProgram`）に入る。 <!-- rule: bevy-plugin.module.shared -->
  - 同じ `name` を 2 回渡すと、プラグインの組み立てで panic する。プログラムのファイルのモジュールと重なるときと、モジュールの名前として正しくないときは、コンパイルの診断になる（[10.2](02-assets.md#102-台本のアセットとコンパイル) の `YomiDiagnostics`）。 <!-- rule: bevy-plugin.module.duplicate -->
  - **持たないもの**：ファイルではないので、ホットリロード（[10.7](07-hot-reload.md)）の対象にならない。
- `.dialect(name, module)` で、方言のファイル `名前.<name>.yomi` を、モジュール `module` の変換で読む（[20.3](../20-dialects.md#203-設定) の `CompileOptions::dialect` と同じ）。feature `unstable-dialect` にあり、20 章のとおり**不安定**。
  - `module` は、`.module` で足したモジュールか、プログラムのファイルのモジュール。 <!-- rule: bevy-plugin.dialect.module -->
  - 1 つでも呼ぶと、パッケージ `dialect`（[20.2](../20-dialects.md#202-パッケージ-dialect)）を、標準パッケージと演出のパッケージの後、`f` の前に登録する。 <!-- rule: bevy-plugin.dialect.package -->
  - 同じ `name` を 2 回渡すと、あとのもの。 <!-- rule: bevy-plugin.dialect.duplicate -->
- `.immediate(names)` で、**止まらずに返すコマンド**を指定する（[10.3](03-runner.md#103-実行yomirunner)）。 <!-- rule: bevy-plugin.immediate -->
- `.steps_per_second(n: u32)` で、`flow::wait` と `event::wait` の期限を、1 秒を `n` 回に刻んだ固定ステップで数える（[10.3](03-runner.md#103-実行yomirunner) の「固定ステップの待ち」）。`.config(…)` や `YomiRunner::config` の `step_rate` は、この値で置き換える（呼んだ順によらない）。呼ばなければ、設定の `step_rate`（既定は `None` で、フレームの経過時間で数える）に従う。`0` は、プラグインの組み立てで panic する。 <!-- rule: bevy-plugin.steps-per-second -->
- `.config(cfg: VmConfig)` で、実行の設定の既定（実行の上限・値の大きさ・履歴の件数など。[1.9](../01-execution/09-limits.md#19-実行の上限)）を決める。既定は `VmConfig::default()`。`start`・`seed`・`persistent_data` は、実行ごとの値（[10.3](03-runner.md#103-実行yomirunner)）で置き換える。`load_policy` は、`.load_policy(…)` を呼んだら、その値で置き換える（呼んだ順によらない）。 <!-- rule: bevy-plugin.config -->
