## 7.2 入力の種類と判定

REPL は、1 つの**入力**を、1 行、または複数行（[7.5](05-multiline.md)）で読む。入力は、次のいずれかとして処理する。

| 種類 | 例 | 結果 |
| --- | --- | --- |
| 対話コマンド | `:vars` | [7.6](06-commands.md) |
| 式 | `favor`・`mood_of(favor)` | 値を表示する |
| 文 | `favor += 1`・`let x = 3`・`for … { }`・`@flow::wait(1.0)` | 実行する。`let` は、変数を表示する |
| 宣言 | `fn …`・`struct …`・`enum …`・`trait …`・`impl …`・`use …`・`identity …` | REPL の宣言に足す（[7.3](03-state.md)） |
| 台本DSLの行 | 素の行・引用行・`choice { }` | 停止点を作り、[7.4](04-script-lines.md) の流れで処理する |

### 7.2.1 判定の規則

入力の判定は、**入力の文字だけ**で決まる。どの名前が宣言されているかには、よらない。次の順に調べ、最初に当てはまったものにする。

| 順 | 条件 | 種類 |
| --- | --- | --- |
| ① | 空行、または行頭（空白を除く）が `//` | 無視する。何も表示しない（入力の途中の空行は、入力の一部。[7.5](05-multiline.md)） |
| ② | 行頭（空白を除く）が `:` | 対話コマンド |
| ③ | 入力が 1 行で、全体が 1 つの式（[language の 6.1](../../language/06-expressions/01-overview.md) の `expression`）として読める | 式 |
| ④ | それ以外 | [language の 2.1](../../language/02-lines.md#21-判定の順序) の ②〜⑥ の順に分類する（コマンド行・文の行・引用行・素の行） |

- ③は、式を、②〜⑥より先に調べる。`true`・`None`・`Some(3)`・`map { "a": 1 }` のように、予約語で始まる式も、式として読む。 <!-- rule: repl-input.expr-first -->
- 式として読めるが、名前が宣言されていないときは、素の行にはならず、`unknown_name` などの診断になる（`gld` を入力したら、素の行ではなく、書き間違いとして報告する。[language の 13.4](../../language/13-diagnostics/04-suggestions.md)）。 <!-- rule: repl-input.undeclared-name -->
- `None` や `map {}` のように、型を決められない式は、診断（型を決められない。[language の 13.3](../../language/13-diagnostics/03-type-check.md)）になる。`let` に型注釈を付けて宣言する（`let m: map<str, int> = map {}`）。 <!-- rule: repl-input.untyped-expr -->
- 素の行にしたい入力は、行頭に `\` を付ける（[台本DSL の 1.5](../../dsl/script/01-lines.md#15-本文)）。`\はい` は、本文 `はい` の素の行になる。`:` で始まる素の行も、`\:` で始める。 <!-- rule: repl-input.backslash -->
- ④の分類は、台本DSLのファイルに書いたときと同じである。`案内人「…」`（④）は、宣言された identity の名前のときだけ引用行になる（[language の 2.5](../../language/02-lines.md#25-identity-の宣言)）。使える identity は、[7.3](03-state.md) の環境で決まる。 <!-- rule: repl-input.script-lines -->
- 入力に、安定 ID（`#id`）は付けられない（[7.7](07-errors.md) の `repl_not_allowed`）。 <!-- rule: repl-input.no-stable-id -->

### 7.2.2 式

- 式は、型検査をして（[language の 13.3](../../language/13-diagnostics/03-type-check.md)）、評価し、値を標準出力に 1 行で表示する（[7.2.4](#724-値の表示形)）。 <!-- rule: repl-expr.type-checked -->
- 式の中で呼べるのは、台本の式と同じ（問い合わせ型のコマンド・組み込み関数・`fn`・変数・リテラル。[language の 6.1](../../language/06-expressions/01-overview.md)、[language の 12.8](../../language/12-builtins/08-functions.md)）。副作用型・停止型のコマンドを呼ぶときは、文として `@` で書く。値を見たいときは、`let v = @cmd(…)` で受けてから `v` と書く。 <!-- rule: repl-expr.callable -->
- 戻り値のない呼び出しだけの入力は、値 `()` の式として表示する（`()`）。台本と違い、`call_without_value` の警告は出さない。 <!-- rule: repl-expr.unit-call -->
- 式の評価は、台本の実行と同じに、仕事の量・値の大きさ・呼び出しの深さの上限を受ける（[1.9](../01-execution/09-limits.md#19-実行の上限)）。 <!-- rule: repl-expr.limits -->

### 7.2.3 文・宣言

- 文は、台本の文（[language の 5.1](../../language/05-statements/01-overview.md)、[language の 7.1](../../language/07-patterns.md)）と同じに書く。`let`・代入・`if`・`while`・`for`・`match`・`break`・`continue`・更新するメソッド（`push` など）・`@` のコマンド・`call`・`choice` を書ける。`call` は、ラベルを一時的に呼ぶ（[7.4](04-script-lines.md)）。 <!-- rule: repl-stmt.statements -->
- `let` は、REPL の変数を宣言し、宣言した変数を `名前 = 値` の形で 1 行、標準出力に表示する（`let bonus = 25` → `bonus = 25`）。値は、[7.2.4](#724-値の表示形) の表示形。型注釈は、台本と同じに書ける。 <!-- rule: repl-stmt.let -->
- 代入・`push` などの更新は、何も表示しない。値を見るときは、変数を式として入力する。 <!-- rule: repl-stmt.silent-updates -->
- `if`・`while`・`for`・`match` の中にある式は、表示しない。表示するのは、入力全体が 1 つの式のときだけである。 <!-- rule: repl-stmt.nested-exprs -->
- 宣言は、`fn`・`struct`・`enum`・`trait`・`impl`・`use`・`identity`。台本の宣言と同じに書く（[language の 3.1](../../language/03-items/01-functions.md)、[language の 3.4](../../language/03-items/04-structs-enums.md)、[language の 3.6](../../language/03-items/06-traits.md)、[language の 9.3](../../language/09-modules/03-use.md)、[language の 2.5](../../language/02-lines.md#25-identity-の宣言)）。何も表示しない。`use` は、台本と違い、いつでも書ける（`import_not_first` にならない）。`struct`・`enum`・`fn`・`trait`・`impl` は、複数行にまたがってよい（[7.5](05-multiline.md)）。 <!-- rule: repl-stmt.declarations -->
- 書けないもの：`save var`・`persistent var`・`const`・`private`・`label`・`jump`・`end`・`return`（`fn` の中の `return` を除く）・`defer`・`once` つきの選択肢。`repl_not_allowed`（[7.7](07-errors.md)）。 <!-- rule: repl-stmt.not-allowed -->
- 宣言の前の `pub` は書けるが、何も変えない（REPL は、どのモジュールの非公開の宣言とフィールドも使える。[language の 9.5](../../language/09-modules/05-visibility.md)）。 <!-- rule: repl-stmt.pub -->
- 1 行の入力は、1 つの式か、1 つの文（または宣言）である。複数の文は、1 行ずつ別の入力にする。 <!-- rule: repl-stmt.one-per-line -->

### 7.2.4 値の表示形

式の値・`let` の値・`:vars` の値は、次の形で表示する。[language の 6.1](../../language/06-expressions/01-overview.md) の `${}` に埋め込む文字列と同じ形だが、`str` は、入れ子の中も含めて、引用符で囲む。`yomi run` の `:vars`（[6.3.4](../06-cli/03-run.md#634-対話コマンド)）も、同じ形で表示する。

| 型 | 表示 | 例 |
| --- | --- | --- |
| `int` | 10 進数 | `-3` |
| `float` | 元の値に戻る最短の 10 進表記。整数値には `.0` を付ける | `2.5`・`3.0` |
| `bool` | `true`・`false` | `true` |
| `str` | `"` で囲み、`\"`・`\\`・`\n`・`\t`・`\r`・`\0`・`\$` でエスケープし、ほかの制御文字は `\u{…}` で書く | `"お面"` |
| `list<T>` | `[要素, …]` | `["お面", "札0"]` |
| `map<K, V>` | `map { キー: 値, … }`。挿入順。空は `map {}` | `map { "a": 1 }` |
| `Option<T>` | `Some(値)`・`None` | `Some(3)` |
| `struct` | `型名 { フィールド: 値, … }`。宣言の順 | `Prize { name: "お面", hp: 3 }` |
| `enum` | `型名::バリアント`、引数があれば `型名::バリアント(値, …)` | `Mood::Happy` |
| `Identity` | `Identity { id: "案内人", name: "リオン" }` | |
| 関数の型 | `<fn>` | |

- モジュールの名前は付けない（`game::Mood::Happy` ではなく `Mood::Happy`）。 <!-- rule: repl-display.no-module-name -->
- 最上位の `let` に、関数の型（それを含む型）の値は入れられない（`fn_not_saveable`。`what` は `repl`。REPL の変数は入力をまたいで残るが、関数の値は、次の入力では別のプログラムを指しうるため）。式の値として表示するのは構わない。`:repl` で入るときも、関数の型のローカル変数は、REPL の変数にしない。 <!-- rule: repl-display.fn-values -->
- この表示形は、`yomi run` の `:vars` と、REPL の `:vars`・`:apply`（[7.3.6](03-state.md#736-apply台本本体への反映)・[7.6](06-commands.md)）で共通である。`${}` に埋め込む文字列（`Value::to_text`）は、これとは別で、変わらない。 <!-- rule: repl-display.shared -->
