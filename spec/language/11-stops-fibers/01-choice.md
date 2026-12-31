## 11.1 選択

`choice` は、選択肢を出して止まり、ホストが返した選択に応じて分岐する。選択肢には条件（`if`）を付けられる。

```yomi
save var gold: int = 50

pub label start {
    choice {
        "薬草（10 G）" if gold >= 10 => {
            gold -= 10
        }
        "やめておく" => end
    }
    end
}
```

```ebnf
choice_stmt   = "choice" "{" { choice_option } "}" ;
choice_option = expression [ "if" expression ] "=>" ( block | statement ) ;
```

```
choice {
    "依頼を受ける" => { favor += 1; call quest() }
    "断る" => end
    "扉を開ける" if has_key => call vault()
}
```

- `choice { }` の中の行は、選択の文法で読む（[2.1](../02-lines.md#21-判定の順序)）。 <!-- rule: choice.grammar -->
- 選択肢の文は `str` の式で書く（`"依頼を受ける" => call quest()`）。式は、`choice` に着いたときに、上から順に評価する（その選択肢の `if` の条件の前）。 <!-- rule: choice.text-expr -->
- 選択肢の文を並べた `list<str>` と、同じ並びの選択肢の ID の `list<Option<str>>`（コア言語のファイルでは、すべて `None`）を、ホストが選択（`Choice`）に束縛した停止型コマンドに渡す（束縛は [host の 2.6](../../host/02-registry.md#26-糖衣の束縛)。束縛がなければ `unbound_sugar`。コマンドの型が引数 `(options: list<str>, ids: list<Option<str>>)`・戻り値 `int` に合わなければエラー）。戻り値の番号の選択肢の文またはブロックを、実行する。 <!-- rule: choice.stop-args -->
- 選ばれた文を実行し終えたら、`choice` の次の文へ進む（`return` / `end` で抜けない場合）。 <!-- rule: choice.continue -->
- `if` の条件（`bool` の式）は、`choice` に着いたときに、上から順に評価する。偽の選択肢は、渡す `list<str>` に含めない。戻り値の番号は、渡した一覧の中の番号で、VM が元の選択肢に対応づける。 <!-- rule: choice.if -->
- すべての選択肢が、一覧に含まれないとき（`if` がすべて偽）は、実行時エラー（`NoChoiceAvailable`）。 <!-- rule: choice.none-available -->
- 束縛されたコマンドが、渡した一覧の範囲の外の番号を返したときは、実行時エラー（`ChoiceOutOfRange`）。 <!-- rule: choice.out-of-range -->
- 選択肢の本体は、複数行のブロック（`{ … }` を `}` の行で閉じる）か、1 つの文。1 行に書くブロック `{ 文; 文 }` に書ける文は、[5.1](../05-statements/01-overview.md) の「1 行の文のブロック」と同じ（`if` などのブロックを持つ文は、その行の中で閉じるときだけ書ける）。 <!-- rule: choice.body -->
- 本体の文には、`choice` を書ける（入れ子）。`choice` は、ブロックの入れ子の深さを 1 段分に数える（`if`・`while` と同じ。[13.5](../13-diagnostics/05-codes.md) の `block_too_deep`）。 <!-- rule: choice.nested -->
- `choice` は 1 つの停止点である。セーブからの復元では、選択肢の原文から作るハッシュと、保存したラベルの停止点の指紋との突き合わせで、停止点を見つける（[host の 4.4](../../host/04-save/04-position.md)）。 <!-- rule: choice.stop-point -->
- 選択肢が 0 個の `choice` は、エラー。 <!-- rule: choice.empty -->
- コア言語のファイル（[9.2](../09-modules/02-file-kinds.md)）で、選択肢の文を `「…」` で書くとエラー（`script_syntax_in_core`。`what` は `choice_text`）。選択肢に `once` を書いたときも同じ（`what` は `once`）。`"…"` 1 つだけの選択肢も式である。 <!-- rule: choice.core-file -->
- 停止点の指紋（[host の 4.4](../../host/04-save/04-position.md)）には、式で書いた選択肢の文の、式の標準の書式を使う（コマンドの引数と同じ）。 <!-- rule: choice.fingerprint -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`block_too_deep`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ブロックの入れ子が深すぎる（`label`・`if`・`else`・`while`・`choice` を、それぞれ 1 段に数える） |
| [`choice_out_of_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `resume` に渡した選択の番号が、渡した一覧の範囲の外 |
| [`empty_choice`](../13-diagnostics/07-codes-modules.md) | エラー | 選択肢が 1 つもない `choice` |
| [`invalid_escape`](../13-diagnostics/05-codes.md) | エラー | 使えないエスケープ |
| [`no_choice_available`](../13-diagnostics/08-runtime-codes.md) | エラー | `choice` の選択肢が、すべて一覧に含まれない |
| [`script_syntax_in_core`](../13-diagnostics/07-codes-modules.md) | エラー | コア言語のファイルに、コア言語の文法にない行・構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`・`jump`・`once`） |

### Rust との違い

- Rust に同じものはない（プレイヤーの選択で止まる文）。
