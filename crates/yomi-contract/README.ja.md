# yomi-contract

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-contract/README.md) | 日本語

Yomi の台本の契約を、台本を書き換えずに確かめます。契約のファイル（`名前.contract.yomi`）は、モジュールを名前で指し、守ることを書きます。

```text
contract approval for approval {
    invariant amount >= 0           // 停止点・待機中・終わりのたびに真
    ensures request != ""           // 終わりで真
    protocol @shop::approve returns true before @shop::pay   // 止まる順序（答えの値も）
    protocol @shop::ask leads to @shop::pay     // 経路の終わりで確かめる
    reach approved where amount > 0 // どれかの経路で着ける（最短の経路が証拠）
    terminates within 10            // どの経路も 10 個以内の答えで終わる
    can always end                  // どの状態からも終わりに着ける
    modifies request, amount        // ラベルが書いてよいモジュール変数
    label review {
        uses json::get_int          // ラベル（と、呼ぶ fn）が呼んでよいコマンド
        modifies amount
        requires amount >= 0        // ラベルに入るたびに真（引数も使える）
    }
    event submitted = {"amount": 0} // 探索で試す答え
    input shop::ask_amount in -100..=100
}
```

- `uses` と `modifies` は、コンパイルしたプログラムで、台本を動かさずに確かめます（`check_static`）。
- ほかの規則は、台本の分岐を探索しながら確かめます（`ContractHost`。`yomi_core::tools::explore` の `ExploreHost`）。破れた規則は、そこへの最短の経路（種・答え・その時点のモジュール変数）と一緒に返ります。満たした `reach` は、そこへ着く最短の経路と一緒に返ります（`reach_outcomes`）。どの経路も試さなかった規則は、成り立つとは言えないので、`untried` で分かります。
- ほかに答えの決め方のない停止型コマンドは、戻り値の型と台本のリテラルから作った値で試せます（`auto_answers`）。
- 契約は、コードでも組み立てられ（`Contract::new("approval", "approval").with_invariant("amount >= 0")`）、契約のファイルの形で書き出せます（`to_source`）。
- `format` は契約ファイルを標準書式に整え（行の並びとコメントは保ちます）、`editor` はエディタに、行の中の名前・その位置で補完できるもの・アウトラインを渡します。
- 契約は、コンパイルした後も残る名前（モジュール・ラベル・モジュール変数・コマンド・停止点）だけで対象を指すので、コア言語・台本DSL・方言のどれで書いたモジュールにも、同じ契約を掛けられます。

`yomi` コマンドの `yomi verify` が、これをまとめて行います。`yomi fmt` で契約ファイルを整形し、`yomi lsp` でエディタに渡します。仕様は[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/dsl/contract/`（契約ファイル）と `spec/host/22-contract.md`（API）です。

0.x の間は、API とファイルの形が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
