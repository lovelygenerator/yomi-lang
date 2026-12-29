## 13.3 型検査

- 型は静的に検査する（[4.1](../04-types/01-overview.md)）。検査の対象は、式、代入、条件式、関数・ラベルの引数と戻り値、コマンドの引数、`${式}`、`choice` の束縛の呼び出し（[11.1](../11-stops-fibers/01-choice.md)）である。 <!-- rule: type-check.static -->
- 型が合わないときは、エラー。診断の引数に、期待した型と、見つかった型を持つ。呼び出しの引数の型が合わないときは、呼び出し先と引数も持つ（`arg_type_mismatch`）。 <!-- rule: type-check.mismatch -->
- 暗黙の型変換はしない（`int` と `float`、条件式の `bool`。[4.1](../04-types/01-overview.md)、[5.1](../05-statements/01-overview.md)）。 <!-- rule: type-check.no-implicit -->
- 登録されていないコマンドの名前、型が合わない引数、数が合わない引数は、エラー（[2.2](../02-lines.md#22-コマンド行)）。 <!-- rule: type-check.commands -->
- `choice` に束縛された停止型コマンドがないときは、エラー（`unbound_sugar`。[11.1](../11-stops-fibers/01-choice.md)）。束縛されたコマンドの型が、`choice` の引数の形に合わないときも、エラー。 <!-- rule: type-check.unbound-sugar -->
- `read_only` の変数への代入は、エラー（[3.3](../03-items/03-module-variables.md)）。 <!-- rule: type-check.read-only -->
- ラベルに戻り値の型があるとき、`return` の式の型が合わなければ、エラー（[10.2](../10-labels.md#102-呼び出しcall)）。 <!-- rule: type-check.return -->
- 複合値（`list`・`Option`・`struct`・`enum`。[4.1](../04-types/01-overview.md)、[3.4](../03-items/04-structs-enums.md)）：要素の型がそろわないリテラル・フィールドの型が合わない値・型の合わないパターンは `type_mismatch`。空の `[]`・`None` の型が決まらないときは `cannot_infer_type`。無いフィールド・バリアント・メソッドは、`unknown_field`・`unknown_variant`・`unknown_method`。`struct` のリテラルのフィールドの過不足・繰り返しは `missing_field`・`duplicate_field`。既定値が作れない型の再帰は `recursive_type`。 <!-- rule: type-check.compound -->
- `match` は、網羅しているかを検査する（`non_exhaustive_match`）。到達しないアームは、警告（`unreachable_pattern`。[7.1](../07-patterns.md)）。 <!-- rule: type-check.match -->
