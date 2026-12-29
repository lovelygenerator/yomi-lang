## 13.4 未宣言の名前と、近い綴り

- 宣言されていない名前（変数、ラベル、コマンド、identity、型）を、式・`call`・`@` の中で使うと、エラー。 <!-- rule: suggest.undeclared -->
- 未宣言の名前が、宣言済みの名前に**近い綴り**のとき、診断の引数に、候補の名前を持つ（表示する側が「もしかして：〇〇」にする）。 <!-- rule: suggest.near-spelling -->
- **近い綴り**の判定は、次のとおりとする。 <!-- rule: suggest.distance -->
  1. 名前を NFC に正規化して比べる（[1.4](../01-lexical.md#14-識別子)）。候補の名前も、NFC の形で返す。
  2. 比べるのは、Unicode のスカラ値の列の、**レーベンシュタイン距離**（挿入・削除・置換を、それぞれ 1 と数える）。
  3. 次の距離以内のとき、近いとする。
     - 2 つの名前のうち、短い方が 4 文字以下：距離 1 <!-- rule: suggest.distance.short -->
     - 短い方が 5 文字以上：距離 2 <!-- rule: suggest.distance.long -->
  4. 候補が複数あるときは、距離の小さい順に、最大 3 つまで示す。同じ距離のときは、名前の順（コードポイントの順）。
- 同じ種類の名前だけを比べる。種類は、式の中の名前（変数）・呼び出しの名前（関数）・ラベル・ループのラベル・コマンド・identity・モジュール、その型のフィールド・バリアント・メソッドの名前、スキーマの名前。ただし、`@` の呼び出しの名前（`unknown_command`）は、コマンドと、その場で `@` で呼べる `fn` と、文として呼ぶ組み込み関数の名前を、まとめて比べる（[language の 2.2](../02-lines.md#22-コマンド行)）。 <!-- rule: suggest.same-kind -->
- **呼び出しの名前**（`unknown_function`・`unknown_command`）には、近い綴りの候補の後ろに、次の順で候補を足す（合わせて最大 3 つ。同じ順位の中は名前の順）。 <!-- rule: suggest.call-names -->
  1. 同じパッケージ・モジュールで、書いた名前の最後の語（3 文字以上のとき）で始まる名前（`input::int` に `input::integer`）。
  2. ほかのパッケージの、最後の語が同じコマンド（`@say` に `ui::say`）。`パッケージ::名前` で示す。
  3. ここまでの候補が 1 つもないときだけ、ほかのパッケージの、最後の語（3 文字以上のとき）で始まるコマンド。
- 1〜3 は、`print`・`println`・`max`・`min` には足さない（文面が書き方を示す）。 <!-- rule: suggest.call-names.not-for-print -->
- 距離が 0 の名前（同じ名前）は、候補にしない。名前が 64 文字を超えるときは、候補を探さない。 <!-- rule: suggest.limits -->
- 近い名前がないときは、候補を持たない（引数 `suggestions` を付けない）。 <!-- rule: suggest.none -->
- 候補は、診断の引数 `suggestions`（文字列の並び）で渡す。付くコードは、`unknown_name`・`unknown_function`・`unknown_label`・`unknown_loop_label`・`unknown_command`・`unknown_module`・`unknown_field`・`unknown_variant`・`unknown_method`・`unknown_schema_name`・`identity_typo`・`possible_mistyped_statement`（候補は文の予約語）。許す値・キーの印のある引数の `value_not_allowed`・`key_not_allowed` も、許す値・キーのうち近い綴りのものを、同じ判定で `suggestions` に持つ。 <!-- rule: suggest.argument -->
