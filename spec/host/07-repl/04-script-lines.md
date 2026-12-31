## 7.4 台本DSLの行と停止の流れ

素の行・引用行（入力の種類が台本DSLのとき。コア言語では、エラー `script_syntax_in_core`。[language の 9.2](../../language/09-modules/02-file-kinds.md)）・`choice { }`・停止型コマンド（`@flow::wait(1.0)`・`let n = @input::integer(…)`）、また、`call` したラベルの中の停止点で、実行が止まる。止まった入力は、`yomi run` と同じ流れで進める（[6.3.1](../06-cli/03-run.md#631-停止点の表示)・[6.3.2](../06-cli/03-run.md#632-入力)）。

次の例は、`:dsl script` で入力を台本DSLとして読む（`yomi repl --dsl script` で始めても同じ）。

```
yomi> :dsl script
yomi> 案内人「信頼度は${favor}」
リオン「信頼度は3」

yomi> choice {
...>   「買う」 => favor += 1
...>   「帰る」 => favor -= 1
...> }
1: 「買う」
2: 「帰る」
1
yomi> favor
4
```

（1 つ目の停止点（本文）の次の空行は、停止点の待ちに Enter だけを打った入力。`1` は、選択の答え。停止点の待ちでは、プロンプト `yomi> ` を出さない。`yomi run` と同じ）

- **表示**：停止点は、[6.3.1](../06-cli/03-run.md#631-停止点の表示) の表のとおりに、標準出力に表示する。音・画像の合図も、同じ位置（停止点の前、入力の終わりの前）に出す。 <!-- rule: repl-stop.display -->
- **入力**：停止点ごとに、標準入力から 1 行読む。停止点の待ちには、プロンプト（`yomi> `・`...> `）を出さない（`yomi run` と同じ。[6.3.2](../06-cli/03-run.md#632-入力)）。規則は、[6.3.2](../06-cli/03-run.md#632-入力) のとおり（本文・待ちは空行で進む。選択は番号。`input.*` は値。ホストのコマンド（`--decls`。[6.10](../06-cli/10-repl.md)）は、戻り値の JSON）。EOF のときの既定の答えも同じ。
  - REPL の入力には、安定 ID がない。選択を `#id` で答えることは、できない（番号だけ）。`call` したラベルの中の選択肢の ID は、台本のとおりに持つので、`#id` でも答えられる。 <!-- rule: repl-stop.no-stable-id -->
- **`--auto`**：`yomi run --auto` の中の REPL でも、停止点では入力を読む。 <!-- rule: repl-stop.auto -->
- **入力の誤り**：`yomi run` では終了コード 1 になる入力の誤り（`input::integer` に整数でない入力、`input::confirm` に正しくない入力、範囲の外の値、`input::text` の長すぎる入力）は、REPL では終了せず、エラーを標準エラーに出して、その入力の実行を取り消す（[7.7](07-errors.md)）。選択の答えの誤り（範囲外・一覧にない ID）は、`yomi run` と同じに、同じ停止点で求め直す。 <!-- rule: repl-stop.bad-input -->
- **停止点での対話コマンド**：REPL の中の停止点では、`:vars`・`:abort`・`:quit`・`:help` を使える（[7.6](06-commands.md)）。`:apply`・`:reset`・`:exit` などは、入力を終えてから（プロンプトで）打つ。 <!-- rule: repl-stop.interactive-commands -->
- **`call`**：`call ラベル(引数)` は、台本のラベルを、一時的に呼ぶ。ラベルの中の素の行・引用行・`choice` は、停止点になり、`jump` は、ラベルの中で台本のとおりに働く。ラベルが `return` かラベルの末尾に着くと、`call` の次へ戻る（その入力の終わり）。ラベルの中で `end` に達すると、`(end)` を表示して、その入力を終える（REPL は続く）。 <!-- rule: repl-stop.call -->
- **台本の位置**：REPL の入力は、台本の実行位置にならない。`call` したラベルに入っても、台本の停止点の履歴・`seen`・`visited` は、変わらない（[7.3.4](03-state.md#734-台本への影響)）。 <!-- rule: repl-stop.not-script-position -->
- **差し替え表**：`yomi run` で設定している本文の差し替え表（[host/05-texts.md](../05-texts.md)）は、`call` したラベルの中の行に効く（安定 ID のない行は、導出キーで引く）。REPL の入力そのものの本文は、表のキーにならないので、差し替えられない。 <!-- rule: repl-stop.texts -->
- **ホストの責務**：**ホストが作る REPL** は、停止型で止まったとき `Yield::Stop` と同じ形の知らせを受け、ホストが処理して、`Input::Return` で再開する（[7.8](08-core-api.md)）。
