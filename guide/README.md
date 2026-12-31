# Yomi ガイド

> 詠めば、動く。

English: [guide/en/](en/README.md)

Yomi を、Rust のアプリケーションに組み込んで使うための入門です。台本（Yomi のスクリプト）の書き方から、Rust 側のホストの書き方、セーブと再開、外部イベント待ち、安全な実行、テストとデバッグまでを、1 つの例で順にたどります。

通しの例は、**購入申請の承認フロー**です（09 章のスケッチと 10 章の保存先は、別の例です。11 章は、0.4.0 から移す人のための手順、12 章は、流れの行き詰まりを防ぐ手順、13 章は、マイコンで動かす手順です）。申請（JSON）を受け取り、金額で承認者を決め、承認を待ち（休眠して、セーブに残し）、結果を知らせます。

| 章 | 内容 |
| --- | --- |
| [00 早見表](00-one-page.md) | 書き方を 1 ページにまとめた台本（生成 AI に渡すときにも） |
| [01 はじめに](01-getting-started.md) | ブラウザで試す・`yomi` コマンドを入れる・プロジェクトを作って動かしたまま書き換える・承認フローを動かす |
| [02 台本の基本](02-script-basics.md) | ラベル・変数・型・`match`・`fn`・`call`・書き換える引数（`&mut`）・list のメソッドと Option の書き方・ブロック引数・ブロックを受け取るラベル |
| [03 Rust に組み込む](03-embedding.md) | 登録表・コンパイル・VM・停止点 |
| [04 保存して再開する](04-save-and-resume.md) | セーブ・ロード・安定 ID・台本の書き換え・翻訳表の更新 |
| [05 外部イベントを待つ](05-waiting-for-events.md) | `event::wait`・期限・休眠中のセーブから待ち条件を読む・多くの実行をまとめて扱う（`yomi-runs`） |
| [06 JSON を扱う](06-json.md) | `json` パッケージ |
| [07 安全に動かす](07-running-safely.md) | 実行の上限と要るスタック・中断・検査してから動かす |
| [08 テストとデバッグ](08-test-and-debug.md) | `yomi test`（ホストのコマンドを使う台本を含む）・`yomi verify`（契約）・`yomi model`・`yomi diagram`（図）・`yomi report`（結果を一目で）・`yomi debug`（実行時エラーでの停止を含む）・`yomi dap`・`--watch` |
| [09 スケッチを描く](09-sketch.md) | `gfx`・`frame` で毎フレーム描く・入力・線と塗り・`style`・`place`・パス・トゥイーン（`tween`）・Bevy で描く |
| [10 データを保存する](10-store.md) | `store` パッケージ・条件と並び・まとめて書く（`apply`）・`yomi` で試す（`--store`・`[store]`）・Rust で答える（`StoreHost`・SQLite） |
| [11 0.4.0 から 0.5.0 へ移す](11-migrate-0-5.md) | `yomi fix --migrate` で直るもの・手で直すもの・エラーにならずに変わるもの・ホストの直し方・セーブの扱い |
| [12 行き詰まり（deadlock）を防ぐ](12-deadlock.md) | 流れが待ち合ったまま止まるのを防ぐ書き方・ホストからの取り消し・起きたときの戻し方・`yomi test` での見つけ方 |
| [13 マイコンで動かす](13-microcontrollers.md) | 要るスタックとヒープ・下げる上限・スタックを使わない書き方・時間の区切り方・フラッシュへのセーブ |

## 例のファイル

- 台本：[`examples/approval/approval.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/examples/approval/approval.script.yomi)
- ホスト（Rust）：[`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs)（`cargo run -p yomi-std --example approval`）
- 多くの実行をまとめて扱うホスト（05 章）：[`crates/yomi-runs/examples/approval_runs.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-runs/examples/approval_runs.rs)（`cargo run -p yomi-runs --example approval_runs`）
- スケッチ（09 章）：[`crates/yomi-bevy/assets/bouncing.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/assets/bouncing.yomi)・[`crates/yomi-bevy/examples/bouncing.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/examples/bouncing.rs)
- 保存先（10 章）：[`crates/yomi-store/examples/shop.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.script.yomi)・[`crates/yomi-store/examples/shop.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.rs)（`cargo run -p yomi-store --example shop`）

本文のコードは、台本は `yomi check` に通るもの、Rust はこれらのホストの抜き出しです。テストが、実装とずれていないことを確かめています。

## 前提

Rust を書ける人を想定します。Yomi は 0.x で、文法・API が変わることがあります。0.5.0 以降のセーブは、後の版でも読めます。決まりの全体は、仕様書（[`spec/`](../spec/language/01-lexical.md)）にあります。このガイドは、仕様書を読む前に、全体の流れをつかむためのものです。
