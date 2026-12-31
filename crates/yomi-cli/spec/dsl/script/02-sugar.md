# 2. 糖衣の展開

台本DSLの素の行・引用行・選択は、構文解析のあとで、登録済みの停止型コマンドの呼び出しに展開される。台本DSL は、糖衣の種類と引数の形だけを定め、意味（どのコマンドを呼ぶか）は、パッケージやホストが束縛する。選択（`choice`）はコア言語の文で（[language の 11.1](../../language/11-stops-fibers/01-choice.md)）、`「文」` と、`"文"` 1 つだけで書く選択肢の文が台本DSLの構文である。

## 2.1 展開の原則

- 糖衣は、3 つの種類（素の行・引用行・選択）に分かれる。 <!-- rule: script-sugar.three-kinds -->
- 各種類は、ホストが登録した**停止型コマンド**に**束縛**される（[2.3](#23-束縛)）。展開したあとの呼び出しが、型検査と実行の対象である。 <!-- rule: script-sugar.bound-to-stop -->
- 停止型コマンドは、呼ぶと VM が止まる（`Yield`）。ホストが再開の入力を返すと、それがコマンドの戻り値になる。 <!-- rule: script-sugar.stop-command -->
- 停止点は、停止型コマンドの呼び出しである。安定 ID（`#id`）を付けられるのは、停止型コマンドの呼び出しにあたる行だけ（[1.4](01-lines.md#14-安定-id)）。 <!-- rule: script-sugar.stop-point -->

## 2.2 糖衣の種類と引数の形

| 種類 | 書き方 | 引数 | 戻り値 |
| --- | --- | --- | --- |
| 素の行 | 素の行 | `(text: str)` | なし |
| 引用行 | `identity「…」`、`「…」`、`identity "…"`、`"…"` | `(identity: Option<Identity>, text: str)` | なし |
| 選択 | `choice { … }`（[language の 11.1](../../language/11-stops-fibers/01-choice.md)） | `(options: list<str>, ids: list<Option<str>>)` | `int`（選ばれた番号） |

- `Identity` は、コアの組み込みの型で、`{ id: str, name: str }` を持つ（[language の 4.1](../../language/04-types/01-overview.md)）。`id` は宣言の名前（`案内人`）、`name` は宣言で与えた表示名（`identity 案内人 = "案内人"` の `"案内人"`）。 <!-- rule: script-sugar.identity-type -->
- 引用行の `identity` は、identity つきなら宣言に対応する `Identity`、identity なしの引用行（`「…」`）なら `None`。 <!-- rule: script-sugar.quote-identity -->
- 束縛されたコマンドは、この引数の形と戻り値に、型が合っていなければならない。合わなければ、束縛（`Registry::bind`）がその場でエラーを返す（`RegistryError::SugarMismatch`。コンパイルまで進まない）。 <!-- rule: script-sugar.bound-shape -->
- `ids` は、`options` と同じ並び・同じ長さで、選択肢の安定 ID を渡す。`#id` のない選択肢は `None`。 <!-- rule: script-sugar.choice-ids -->

## 2.3 束縛

- 束縛は、ホストが、登録表に対して行う（形は host の部で定める）。例：会話を表示するホストは、素の行を `ui::say` に、引用行を `ui::say_as` に、選択を `ui::choose` に束縛する。 <!-- rule: script-sugar.host-binds -->
- 素の行・引用行・選択は、引数の形が違うので、それぞれ別のコマンドに束縛する。 <!-- rule: script-sugar.per-kind -->
- 束縛できるのは、停止型コマンドだけである。 <!-- rule: script-sugar.stop-only -->
- **束縛のない糖衣を台本DSLに書くと、コンパイルエラー**にする。 <!-- rule: script-sugar.unbound -->
- ホストが、種類ごとに「無視」を明示的に指定できる。無視された種類の行は、構文と型は検査されるが、コードを生成せず、停止点にもならない（検査だけを行うツールなどのため）。 <!-- rule: script-sugar.ignore -->

## 2.4 本文

- 本文（素の行・引用行）は、Yomi が解釈せず、文字列として、束縛されたコマンドに渡す。ただし、次の 3 つだけは処理する。 <!-- rule: script-sugar.body-opaque -->
  1. `${式}` を、式の値を文字列にして埋め込む。
  2. 本文のエスケープ（[1.5](01-lines.md#15-本文)）を解く（`\「` → `「`、`\"` → `"`、`\=` → `=`、`\#` → `#` など）。
  3. 複数行の引用行の、ソース上の改行と、その直後の行頭の半角スペース・タブを取り除く（[1.2](01-lines.md#12-引用行)）。
- ホストが差し替え表（[host/05-texts.md](../../host/05-texts.md)）を渡しているときは、安定 ID をキーに、本文（または選択肢の文）を、表の訳文に差し替えてから、束縛されたコマンドに渡す。訳文の中の `${1}` `${2}` は、原文の 1 番目・2 番目の `${式}` の値に置き換える。式は、原文のものを、一度だけ評価する（訳文のために評価し直さない）。差し替えるのは、糖衣の展開で渡す本文だけで、`@` のコマンドの引数は対象にしない。 <!-- rule: script-sugar.texts-replace -->
- ほかのもの（装飾のマークアップなど）は、そのまま文字列として渡す。解釈は、束縛されたコマンドを提供するパッケージが行う。 <!-- rule: script-sugar.markup-kept -->
- 引用行の本文は、書かれた `「` `」` を含めて、そのまま渡す。コアは、括弧を補わず、取り除きもしない。括弧の扱いは、束縛されたコマンドを提供するパッケージが決める。外して表示するホストは、`yomi_core::text::unquote`（全体を囲む `「` `」` の 1 組だけを外す。囲んでいなければそのまま）を使える。選択肢の `「…」` の文も同じ。 <!-- rule: script-sugar.quote-brackets -->
- `"…"` で書いた引用行の `"` は、文字列リテラルと同じく区切りで、本文に含めない（`guide "Hi"` の本文は `Hi`）。 <!-- rule: script-sugar.double-quote -->
