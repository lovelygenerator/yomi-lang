# yomi-wasm

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-wasm/README.md) | 日本語

Web（WebAssembly。`wasm-bindgen`）向けの Yomi の JavaScript API です。ブラウザや Node.js で、Yomi の台本を検査・整形・コンパイル・実行・セーブ・ロードし、エディタの問い合わせ（補完・ホバー・引数の案内・定義・名前の変更・コードアクション）に答えられます。

crates.io には公開していません。リポジトリからビルドします（[ビルド](#ビルド)）。

```js
import init, { Yomi } from "./pkg/yomi_wasm.js";

await init();
const decls = JSON.stringify({
  format: "yomi-decls", version: 3,
  commands: [{ name: "ui::say", kind: "stop", params: [{ name: "text", type: "str" }], returns: null }],
});
const yomi = new Yomi({ lang: "ja", decls });
const program = yomi.compile([{ name: "main", text: 'label start {\n  @ui::say("こんにちは")\n}\n' }]);
const run = program.start();
run.next();       // { kind: "stop", command: "ui::say", args: ["こんにちは"], id: null, position: { … }, fiber: 0 }
const save = run.save();  // Uint8Array
run.resume(null);
run.next();       // { kind: "end" }
```

- `Yomi` は登録表と文面の言語（`en`・`ja`）を持ちます。`yomi-std`・`yomi-present`・`yomi-sketch`・`yomi-ui` のパッケージはすべて登録します。`yomi-store` の `store` も登録し、`Program` がメモリの SQLite で答えます（表は `storeMigrate` で作り、中身は `storeExport`・`storeImport` のバイト列で残し・戻します）。ホストのコマンドは宣言ファイル（JSON）で渡します。停止型のコマンドには JavaScript が `Run.resume` で答えます。宣言した副作用型・問い合わせ型のコマンドは、戻り値の型の初期値を返す代わりの関数で動きます。
- `check` は文面つきの診断を返し、`format` はモジュールを整形し、`compile` は `Program` を作ります。`Program.start`・`Program.load` は `Run` を作ります（`next`・`resume`・`save`・`startLabel`・`callFn`・`isIdle`、ファイバー向けの `waiting`・`resumeFiber`・`failedFibers`（実行時エラーで終わったもの）・`fibers`（生きているもの）・`fiberEvents`（始まったものと終わったもの。`recordFibers: true` のとき）・`commandWarnings`（台本を止めずにコマンドが残した警告。空の枠への `image::move` など）。`flow::wait` の時間を進める `elapse`、`frame::next` の図形を数の配列で返す `shapes`）。
- 値は、JSON の形（宣言ファイルの `default` と同じ書き方）の JavaScript の値で受け渡します。**±(2^53 − 1) を超える `int` は JavaScript の数で正確に表せないので、丸められます。**
- VM の時計には、JavaScript の `Date.now()` を渡します。
- エディタの問い合わせは、台本の並び・台本の名前・1 始まりの行と文字の列を受け取ります：`complete`・`hover`・`signatureHelp`・`inlayHints`・`definition`・`references`・`prepareRename`・`rename`・`highlights`・`outline`・`workspaceSymbols`・`codeActions`・`dialectActions`（方言の変換がその位置で出す書き換え）。補完とホバーは、コマンド・型・組み込みのメソッドを、`lang` の言語で説明します（記載例つき。`setLang` で替えます）。
- `report(sources, { start, maxStates })` は、`yomi report` の確認のうち台本だけでできるもの（検査・整形・テスト・経路・網羅・契約の属性）を行い、総合の判定と、項目ごとの状態・数・見る所を返します。長くかかることがあるので、Worker で呼びます。
- `dialectLower(sources, name)` は、方言のファイルの変換の結果（変換したコアのソース・行番号・区間・変換の誤り・ファイルに合わない対応）を返します（不安定）。
- 誤りは、名前が `YomiError` の `Error` で投げます。`kind`（`compile`・`decls`・`format`・`value`・`runtime`・`load`・`rename`）と、`diagnostics` か `code` を持ちます。

## ビルド

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <Cargo.lock の wasm-bindgen の版>
cargo build -p yomi-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/yomi_wasm.wasm
```

Node.js には `--target nodejs`、バンドラーには `--target bundler` を使います。仕様は[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/16-wasm.md` です。

0.x の間は、API が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
