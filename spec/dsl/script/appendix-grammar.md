# 付録. 台本DSLの文法のまとめ

台本DSLが足す文法を、各節の EBNF から集めて、節の順に並べる。規則の意味・制約・診断は、見出しのリンク先の節に書く。ここでは注釈（`(* … *)`）を省く。記法は [language の 0.2](../../language/00-intro.md#02-ebnf-の記法)。ここにない規則（`statement`・`expression` など）は、コア言語の規則である（[language の付録 B](../../language/appendix-grammar.md)）。

始まりの規則は、台本DSLのファイルのラベル・ブロックの中の行 `script_statement` と、選択肢 `script_choice_option`（1.6）と、`select` の停止型コマンドの腕 `script_select_arm`（1.4）と、`call` の `script_label_call`（1.4）である。

この付録は、各節の EBNF から自動で作る（手で直さない）。

## 規則

### [1.1 行の判定](01-lines.md#11-行の判定)

```ebnf
script_statement = statement [ stable_id ]
                 | quote_line | plain_line
                 | jump_stmt ;
```

### [1.2 引用行](01-lines.md#12-引用行)

```ebnf
quote_line    = [ identity_name ] quoted_text [ stable_id ] ;
identity_name = name_path ;
quoted_text   = "「" { body_char | body_escape | interpolation } "」"
              | '"' { body_char | body_escape | interpolation } '"' ;
```

### [1.3 素の行](01-lines.md#13-素の行)

```ebnf
plain_line = plain_text [ stable_id ] ;
plain_text = ? 1.1 の④⑤に当たらない行の、行末の安定 ID とコメントを除いた本文 ? ;
```

### [1.4 安定 ID](01-lines.md#14-安定-id)

```ebnf
stable_id = "#" id_char { id_char } ;
script_select_arm = [ "let" pattern "=" ] select_command [ stable_id ] [ "if" expression ] "=>" ( block | script_statement ) [ "," ] ;
script_label_call = "call" target call_args ( [ "?" ] [ stable_id ] | [ stable_id ] label_block ) ;
id_char   = "a" … "z" | "0" … "9" | "_" ;
```

### [1.5 本文](01-lines.md#15-本文)

```ebnf
body_char   = ? 改行・"\\"・"${" の始まりと、区切り（「」・閉じの "）以外の文字 ? ;
body_escape = "\\" ( "「" | "」" | '"' | "$" | "\\" | "=" | "#" ) ;
```

### [1.6 コア言語の構文の、台本DSLでの違い](01-lines.md#16-コア言語の構文の台本dslでの違い)

```ebnf
script_choice_option = ( quoted_text | expression ) [ "once" ] [ "if" expression ] [ stable_id ] "=>" ( block | script_statement ) ;
```

### [1.7 遷移：jump](01-lines.md#17-遷移jump)

```ebnf
jump_stmt = "jump" label_path ;
```

## 規則の索引

| 規則 | 節 |
| --- | --- |
| `body_char` | [1.5](01-lines.md#15-本文) |
| `body_escape` | [1.5](01-lines.md#15-本文) |
| `id_char` | [1.4](01-lines.md#14-安定-id) |
| `identity_name` | [1.2](01-lines.md#12-引用行) |
| `jump_stmt` | [1.7](01-lines.md#17-遷移jump) |
| `plain_line` | [1.3](01-lines.md#13-素の行) |
| `plain_text` | [1.3](01-lines.md#13-素の行) |
| `quote_line` | [1.2](01-lines.md#12-引用行) |
| `quoted_text` | [1.2](01-lines.md#12-引用行) |
| `script_choice_option` | [1.6](01-lines.md#16-コア言語の構文の台本dslでの違い) |
| `script_label_call` | [1.4](01-lines.md#14-安定-id) |
| `script_select_arm` | [1.4](01-lines.md#14-安定-id) |
| `script_statement` | [1.1](01-lines.md#11-行の判定) |
| `stable_id` | [1.4](01-lines.md#14-安定-id) |
