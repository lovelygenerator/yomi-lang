# 7. REPL

この章は、REPL（対話の実行環境）の約束を定める。式を評価し、文を実行し、台本DSLの行（素の行・引用行・`choice`）を入力して、動いている台本の変数・`fn`・型の上で試せる。試した結果は、既定では台本に影響せず、`:apply` で明示したときだけ、停止中の台本へ書き戻せる（[7.3.6](03-state.md#736-apply台本本体への反映)）。コマンドラインの `yomi repl` と、`yomi run` の停止中に入る `:repl`（[7.1](01-overview.md)・[7.6](06-commands.md)）、ホストが自分の REPL を作るためのコアの API（[7.8](08-core-api.md)）を定める。

REPL は、台本を動かす道具（[6.3](../06-cli/03-run.md)）と同じ登録表・同じ表示の規則を使う。台本の文法は、[language/](../../language/README.md) の各章のとおりで、この章は、REPL の入力として足す規則だけを書く。この章の Rust のコードは、形を示すためのもので、型の細部は rustdoc を正とする。文中の出力例は、表示言語が `en` のときのものである（[host/06-cli/](../06-cli/README.md) の冒頭）。

## 節

- [7.1 概要と起動](01-overview.md)
- [7.2 入力の種類と判定](02-input-kinds.md)
- [7.3 状態と有効範囲](03-state.md)
- [7.4 台本DSLの行と停止の流れ](04-script-lines.md)
- [7.5 複数行入力と継続の判定](05-multiline.md)
- [7.6 対話コマンド](06-commands.md)
- [7.7 エラー表示](07-errors.md)
- [7.8 コア API](08-core-api.md)
