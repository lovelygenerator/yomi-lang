# 1. 契約ファイル

## 1.1 書き方

```text
// 購入申請の承認フローの契約
contract approval for approval {
    invariant amount >= 0
    invariant auto_limit > 0
    ensures request != ""
    protocol @shop::approve before @shop::pay
    protocol @shop::pay at most 1

    reach approved where amount > auto_limit
    reach rejected
    terminates within 10
    can always end

    modifies request, amount

    label review {
        uses json::get_int
        modifies amount
    }

    label pay {
        requires price > 0
    }

    event submitted = {"amount": 0}
    event submitted = {"amount": 600000}
    event approved
    input shop::ask_amount in -100..=100
    input shop::approve = true
}
```

```ebnf
contract_file  = { contract } ;
contract       = "contract" identifier "for" name_path "{" newline { contract_item } "}" newline ;
contract_item  = ( "invariant" expression
                 | "ensures" expression
                 | "protocol" protocol_rule
                 | "reach" reach_target [ "where" expression ]
                 | "terminates" "within" int_literal
                 | "can" "always" "end"
                 | uses_line | modifies_line
                 | "input" command_name ( "=" json_value | "in" int_value "..=" int_value )
                 | "event" identifier [ "=" json_value ] ) newline
                 | label_rules ;
label_rules    = "label" identifier "{" newline { ( uses_line | modifies_line | "requires" expression ) newline } "}" newline ;
uses_line      = "uses" ( "-" | command_ref { "," command_ref } ) ;
modifies_line  = "modifies" ( "-" | name_path { "," name_path } ) ;
protocol_rule  = protocol_event "before" command_name
               | protocol_event "at" "most" int_literal
               | command_name "never" "after" protocol_event
               | protocol_event "eventually"
               | command_name "leads" "to" protocol_event ;
protocol_event = command_name [ "returns" json_value ] ;
reach_target   = name_path [ "#" identifier ] ;    (* ラベル、または安定 ID の停止点 *)
command_ref    = command_name | [ "@" ] name_path "::" "*" ;
command_name   = [ "@" ] name_path ;
int_value      = [ "-" ] int_literal ;
json_value     = ? 1 行に書いた JSON の値（host の 2.8 の値の形） ? ;
```

（1 行に 1 つの項目を書く。`expression` は行の残り全体で、コア言語の式（language の 6 章）である。）

- 1 行に 1 つの宣言を書く。空の行と `//` からの行末（文字列 `"…"` の中を除く）は読まない。字下げは自由。 <!-- rule: contract-file.one-per-line -->
- ファイルは、`contract <名前> for <モジュール> {` から `}` までの**契約**を 1 つ以上並べる。`<名前>` は識別子、`<モジュール>` はモジュールの名前（`a::b`）。 <!-- rule: contract-file.block -->
- 契約の中に書けるもの： <!-- rule: contract-file.items -->

| 行 | 意味 |
| --- | --- |
| `invariant <式>` | 不変条件（[3](03-explore.md)）。行の残り全体が式 |
| `ensures <式>` | 終わりで成り立つ式（[3](03-explore.md)） |
| `reach <対象> [where <式>]` | 着けること（[3](03-explore.md)） |
| `terminates within <回数>` | （不安定）どの経路も、この数以内の答えで終わること（[3](03-explore.md)） |
| `can always end` | （不安定）進行不能の状態がないこと（[3](03-explore.md)） |
| `protocol <コマンド> before <コマンド>`<br>`protocol <コマンド> at most <回数>`<br>`protocol <コマンド> never after <コマンド>`<br>`protocol <コマンド> eventually`<br>`protocol <コマンド> leads to <コマンド>` | 停止型コマンドの順序と回数（`eventually` と `leads to` は不安定。[3](03-explore.md)）。答えを見るコマンドには `returns <JSON の値>` を付けられる |
| `uses <コマンド>, …` | モジュールの全体が呼んでよいコマンド（[2](02-static.md)） |
| `modifies <変数>, …` | モジュールの全体が書いてよいモジュール変数（[2](02-static.md)） |
| `label <ラベル> {` … `}` | 1 つのラベルの規則。中には `uses`・`modifies`・`requires <式>`（[3](03-explore.md)）の行だけを書く |
| `input <コマンド> = <JSON の値>` | 停止型コマンドで試す答え（[4](04-answers.md)） |
| `input <コマンド> in <整数>..=<整数>` | `int` を返す停止型コマンドで試す答えの範囲（[4](04-answers.md)） |
| `event <名前> [= <データ>]` | `event::wait` で試すイベント（[4](04-answers.md)）。データを省くと空 |

- **補足**：**不安定**：時間をまたぐ条件（`protocol … eventually`・`protocol … leads to …`・`terminates within`・`can always end`）は不安定で、1.0 の安定の約束に入れない。どの版でも変わりうる。
- コマンドは、パッケージ名つきの正式な名前（`json::get_int`）で書く。先頭の `@` は書いても書かなくてもよい。`<パッケージ>::*` は、そのパッケージのすべてのコマンドである。 <!-- rule: contract-file.command-names -->
- 変数は、モジュールの名前を省くと、契約のモジュールの変数である（`amount` は `approval::amount`）。ほかのモジュールの変数は `モジュール::名前`。 <!-- rule: contract-file.variable-names -->
- `uses -`・`modifies -` は、空の一覧である（何も呼ばない・何も書かない）。同じ場所の `uses`・`modifies` の行を何度も書くと、一覧をつなげる。 <!-- rule: contract-file.empty-list -->

## 1.2 ファイルとモジュール


- 契約のファイルは、ソースではない。`Source::from_path`・`module_from_path` は、`名前.contract.yomi` に `None` を返す（[host の 1.1a](../../host/01-execution/01-basic.md)）。`yomi` コマンドは、モジュールを探すときに契約のファイルを飛ばす（[language の 9.2](../../language/09-modules/02-file-kinds.md)）。 <!-- rule: contract-file.not-source -->
- `contract` は、方言の名前にできない。 <!-- rule: contract-file.not-dialect-name -->

