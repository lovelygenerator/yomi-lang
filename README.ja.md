# Yomi

[![CI](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/yomi-core.svg)](https://crates.io/crates/yomi-core)
[![docs.rs](https://img.shields.io/docsrs/yomi-core)](https://docs.rs/yomi-core)
[![MSRV](https://img.shields.io/badge/rust-1.95%2B-orange.svg)](#rust-に組み込む)
[![License](https://img.shields.io/crates/l/yomi-core.svg)](#ライセンス)

[English](README.md) | 日本語

> 詠めば、動く。

**Yomi（詠み）は、Rust のアプリとゲームのための、静的型付きの小さなスクリプト言語です。動かしたまま書き換えられ、待っている所で止めてバイト列に保存し、あとで続きから再開できます。**

**[ブラウザで試す](https://lovelygenerator.github.io/yomi-lang/)** ・ [はじめに](guide/01-getting-started.md) ・ [1 ページの早見表](guide/00-one-page.md) ・ [ガイド](guide/README.md)

![Yomi の Playground。動いているゲームの色・大きさ・速さを書き換えると、ゲームが新しい値で続く](.github/assets/playground.gif)

*Playground で動かしているゲームです。書き換えると半秒後に差し替わり、ゲームはその場から続きます。*

## Yomi を選ぶ理由

- **すぐに試し直せる**：台本は、読み込むときに 1 ミリ秒ほどでコンパイルされます。動かしたまま書き換えても、変数を保ったまま同じ所から続きます。
- **止めて、保存して、再開できる**：台本がホストを待っている所で `vm.save()` を呼ぶと、コールスタック・変数・乱数の状態が 1 つのバイト列になります。`Vm::load()` で、別のプロセスでも、台本を書き換えたあとでも再開できます。
- **同じ入力なら、同じ実行になる**：リプレイ・巻き戻し・不具合の再現に、特別な仕組みが要りません。`yomi test` は、台本の選択肢をすべてたどれます。
- **人に渡しても安全**：台本ができるのは、ホストが登録したことだけです。ステップ数・値の大きさ・呼び出しの深さにも上限があります。MOD、利用者の設定、AI エージェントが書く台本に向きます。

Yomi は 0.x です。文法・API は、版によって変わることがあります。0.5.0 以降のセーブは、後の版でも読めます。

## 試す

ブラウザで：[Playground](https://lovelygenerator.github.io/yomi-lang/) を開き、例の一覧からゲームを選んで「実行」を押します。動いている間に、コードの数を書き換えてみてください。

ターミナルで（Rust 1.95 以上）：

```bash
cargo install yomi-cli
yomi new my-story --template script
cd my-story
yomi run     # Enter で進み、番号で選択肢を選ぶ
yomi test    # 選択肢をすべてたどる
```

続きは、[はじめに](guide/01-getting-started.md)で 1 つずつ進みます。

## Rust に組み込む

```toml
[dependencies]
yomi-core = "0.5"
yomi-std = "0.5"   # 標準パッケージを使うとき
yomi-present = "0.5"   # 場面を見せるとき（audio・image・screen）
yomi-store = "0.5"   # store の行を SQLite に保存するとき
yomi-sketch = "0.5"   # 毎フレーム描くとき（gfx・frame・play）
yomi-ui = "0.5"   # 画面を部品で組むとき（ui）
yomi-runs = "0.5"   # 多くの実行を、イベントや期限まで休眠させるとき
yomi-otel = "0.5"   # `log` の記録と実行の 1 歩を OpenTelemetry へ渡すとき
yomi-bevy = "0.5"   # Bevy 0.20 のゲームで使うとき（Rust 1.97.1 以上）
```

台本（`main.yomi`）は、ホストが登録したコマンド `@ask` で止まります。

```
save var total: int = 0

label start {
  let n = @ask("いくつ？")
  total += n
  end
}
```

ホストは、台本を動かし、待っている間に保存し、答えを渡して再開します。

```rust
use yomi_core::{CompileOptions, Input, Registry, Source, Value, Vm, VmConfig, Yield, compile};

let mut reg = Registry::new();
reg.stop::<(String,), i64>("ask")?; // 台本が止まって、ホストに整数を尋ねるコマンド
let (program, _) = compile(&[Source::core("main", SOURCE)], &reg, &CompileOptions::default())
    .map_err(|d| format!("{d:?}"))?;

let mut vm = Vm::new(&program, &reg, VmConfig::default())?;
let Yield::Stop { args, .. } = vm.run()? else { unreachable!() }; // `@ask` で止まる
let bytes = vm.save()?; // 止まった点を保存する

// あとで（別のプロセスでも）再開する
let (mut vm, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes)?;
vm.resume(Input::Return(Value::Int(42)))?;
assert_eq!(vm.run()?, Yield::End);
```

続きは、ガイドの[Rust に組み込む](guide/03-embedding.md)と[保存して再開する](guide/04-save-and-resume.md)にあります。Bevy のゲームで使うときは、プラグイン [`yomi-bevy`](crates/yomi-bevy/README.ja.md) から始めてください。

## 会話を、読むとおりに書く

`名前.script.yomi` のファイルでは、会話やクエストのための台本DSLを使えます。

```
identity 店主 = "道具屋の主人"
save var favor: int = 0

label start {
    店の奥から、店主が顔を出した。
    店主「いらっしゃい。今日は何を探しているんだい？」 #a3f9k2
    choice {
        「依頼の話を聞く」 #quest => { favor += 1; jump quest }
        「また来る」       #leave => jump village
    }
}
```

- 素の行（地の文）・引用行（`名前「本文」`。英語なら `name "text"`）・選択肢は、それぞれ台本を止めて、本文をホストに渡します。
- 行末の `#id` は、任意の安定 ID です。本文を大きく直しても、セーブの位置と翻訳が、その行から外れません。`yomi assign-ids` で書き足せます。
- コア言語（`名前.yomi`）は特定のジャンルに寄せておらず、台本DSLはその上に重ねた言語の 1 つです。`gfx::place(160, 100) { rect(-4, 0, 8, 120); circle(0, 0, 6) }` のように、ブロックで自分用の小さな言語も作れます。

## 使い道の例

- ゲームのロジック・会話・クエスト・チュートリアル
- ユーザーが書くスクリプト：MOD、ルールの設定、自動化
- AI エージェントが書くスクリプト：検査してから、上限つきで動かす
- 承認のように、途中で人の入力を待つ、長く続く手続き

## 特徴

- **静的型で、長いビルドが要らない**：局所的な型推論つきの静的型です。型の誤りや未定義の名前は、実行する前に見つかります。エディタにも同じ診断が出ます。台本は読み込むときに 1 ミリ秒ほどでコンパイルされるので、別のビルドの手順は要りません。書き方は Rust の部分集合に寄せています。
- **サンドボックス**：台本ができることは、ホストが登録したコマンドだけです。1 回の実行のステップ数・値の大きさ・変数の大きさの合計・呼び出しの深さに上限があります。守れることと、ホストの側ですることは[セキュリティの方針](SECURITY.md)（英語）に、上限の数・理由・当たったときの直し方は[ガイドの 07](guide/07-running-safely.md)にあります。
- **Rust から使いやすい**：Rust の関数やクロージャを、そのままコマンドとして登録できます。引数と戻り値の型は、シグネチャから決まります。独自の `struct`・`enum` は `#[derive(YomiType)]` で渡せ、失敗は `Result` で返します。
- **safe Rust だけで書かれている**：すべてのクレートが `unsafe` のコードを禁じています。GC はありません（値は参照カウント）。コアと標準パッケージに C のツールチェーンは要りません。要るのは、SQLite を C からビルドする `yomi-store`（feature `sqlite`）と、それを使う `yomi` コマンドだけです。
- **スレッドをまたげる**：`Program`・`Registry`・`Vm` は `Send + Sync` です。コンパイルした台本と登録表を複数のスレッドで共有し、VM をワーカースレッドやゲームエンジンの中で動かせます。
- **国際化**：識別子に日本語などを使えます（UAX #31）。文字列は、画面に見える文字（書記素）の単位でも数えたり切り出したりできます（`s.graphemes()`・`std::text`）。表示する本文は、言語ごとに差し替えられます（キーは安定 ID か、行から導いたキー）。
- **小さな環境でも動く**：コアと標準パッケージは、`no_std` + `alloc` でもビルドできます（比較交換のアトミック命令を持つ 32 ビット以上の環境。Cortex-M4 など）。要るメモリと設定は[ガイドの 13](guide/13-microcontrollers.md)にあります。

## 道具

- **VS Code**：[editors/vscode](editors/vscode) の拡張で、色付け・診断・補完・名前の変更・整形・デバッガが使えます。ほかのエディタは、`yomi lsp`（Language Server）と `yomi dap`（Debug Adapter Protocol）につなげます。
- **AI エージェント**：`yomi mcp` は MCP サーバーです。サンドボックスで台本を検査・修正・実行・テストし、止まる所ごとに動かし、仕様書とガイドを読めます。クライアントの設定に `{ "command": "yomi", "args": ["mcp"] }` を書きます。
- **コマンド**：`yomi check`・`fmt`・`test`・`verify`（契約）・`diagram`（図）・`report`（プロジェクトの品質を一目で）・`debug` などがあります。[`yomi-cli`](crates/yomi-cli/README.ja.md) の README を見てください。

<details>
<summary><b>設定ファイル <code>yomi.toml</code> とライブラリ</b></summary>

`yomi new` が作る `yomi.toml` に、`yomi` コマンド（と Language Server）の引数の既定を書けます。台本のあるディレクトリから親へたどって探し、引数が優先します。読むのは道具だけで、ランタイムは読みません。

```toml
[project]
name = "quest"        # 必須。パッケージの名前（小文字・数字・`_`）
version = "0.1.0"     # 必須。semver

[modules]
root = "src"          # モジュールを探すディレクトリ
entry = "main.yomi"   # 起動ファイル（`yomi check`・`yomi run` でファイルを省ける）

[host]
decls = "target/yomi/decls.json"   # ホストが書いた宣言ファイル

[lints]
unused_variable = "allow"   # "warn"（既定）・"deny" も書ける

[dependencies]   # yomi で書いたライブラリ。モジュールは `use ui_kit::button` で使う
ui_kit = { path = "../ui_kit" }
easing = { git = "https://github.com/someone/easing", tag = "v1.2.0" }
```

ライブラリは `yomi.toml` に `[lib]` を書きます。解決したコミットは `yomi.lock` に記録します（コミットしてください）。`yomi update` でタグがいま指すコミットを取り直し、`yomi fetch` は取得だけ、`yomi vendor <ディレクトリ>` は台本のファイルを読むホスト向けに依存のモジュールを書き出します。git の依存は `git` コマンドで取得し、リポジトリの中からパッケージを名前で探します。ワークスペース（`[workspace]` の `members`）では、パッケージが 1 つの `yomi.lock` を共有します。`-p <名前>` でメンバーを選び、`--workspace` ですべてのメンバーに `check`・`test`・`fmt`・`assign-ids`・`texts`・`allowed` を行います。Rust で書いたコマンドも持つライブラリは、ホストのパッケージにします。そのクレートがコマンドと台本のモジュール（`reg.source`・`reg.module`）を登録し、Cargo で配ります。

</details>

## このリポジトリの中身

| 場所 | 内容 |
| --- | --- |
| [`yomi-core`](crates/yomi-core/README.ja.md) | 言語のコア：解析・型検査・VM・セーブ・コンパイル済みのプログラム |
| [`yomi-std`](crates/yomi-std/README.ja.md) | 標準パッケージ（`flow`・`math`・`json`・`event`・`rand`・`tween`・`color` など） |
| [`yomi-present`](crates/yomi-present/README.ja.md) | 場面の演出：`audio`・`image`・`screen` |
| [`yomi-sketch`](crates/yomi-sketch/README.ja.md) | Processing のように毎フレーム描く：`gfx`・`frame` と、ゲームを動かすテストの `play` |
| [`yomi-ui`](crates/yomi-ui/README.ja.md) | 部品の木で組む HUD と画面 |
| [`yomi-store`](crates/yomi-store/README.ja.md) | 表の行を struct で扱う。保存先はメモリ・SQLite・ホストが選んだ場所 |
| [`yomi-runs`](crates/yomi-runs/README.ja.md) | 休眠する多くの実行を、答え・イベント・期限で再開する |
| [`yomi-otel`](crates/yomi-otel/README.ja.md) | ログ・トレース・メトリクスを OpenTelemetry へ渡す |
| [`yomi-contract`](crates/yomi-contract/README.ja.md) | 台本の契約。`yomi verify` で確かめる（不安定） |
| [`yomi-resolver`](crates/yomi-resolver/README.ja.md) | 道具のための `yomi.toml`・依存・モジュールの読み込み（不安定） |
| [`yomi-diagram`](crates/yomi-diagram/README.ja.md) | 台本の図（SVG とテキスト。文字の幅は `yomi-text-metrics` で測る） |
| [`yomi-bevy`](crates/yomi-bevy/README.ja.md) | Bevy 0.20 のプラグイン（別のワークスペース。Rust 1.97.1 以上） |
| [`yomi-cli`](crates/yomi-cli/README.ja.md) | `yomi` コマンド |
| [`yomi-wasm`](crates/yomi-wasm/README.ja.md) | ブラウザと Node.js 向けの JavaScript API（リポジトリからビルドする） |
| [`playground`](playground/README.ja.md) | ブラウザで Yomi を書いて動かすページ |
| [`guide`](guide/README.md) | ガイド（日本語と[英語](guide/en/README.md)）。[0.4.0 から 0.5.0 への移し方](guide/11-migrate-0-5.md) |
| [`spec`](spec/README.md) | 仕様書（日本語。英語の要約は [`spec/en`](spec/en/README.md)） |
| [`examples`](examples/README.md) | サンプルの台本 |

リポジトリからビルドするときは、`cargo build --release` のあと `./target/release/yomi --help` を実行します。テストは `cargo test` です。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
