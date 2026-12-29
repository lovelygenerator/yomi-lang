# 付録. 契約ファイルの文法のまとめ

契約ファイルの文法を、各節の EBNF から集めて、節の順に並べる。規則の意味・制約・エラーは、見出しのリンク先の節に書く。ここでは注釈（`(* … *)`）を省く。記法は [language の 0.2](../../language/00-intro.md#02-ebnf-の記法)。ここにない規則（`expression`・`name_path` など）は、コア言語の規則である（[language の付録 B](../../language/appendix-grammar.md)）。

始まりの規則は、契約ファイル全体の `contract_file`（1.1）である。

この付録は、各節の EBNF から自動で作る（手で直さない）。

## 規則

### [1.1 書き方](01-file.md#11-書き方)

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
reach_target   = name_path [ "#" identifier ] ;
command_ref    = command_name | [ "@" ] name_path "::" "*" ;
command_name   = [ "@" ] name_path ;
int_value      = [ "-" ] int_literal ;
json_value     = ? 1 行に書いた JSON の値（host の 2.8 の値の形） ? ;
```

## 規則の索引

| 規則 | 節 |
| --- | --- |
| `command_name` | [1.1](01-file.md#11-書き方) |
| `command_ref` | [1.1](01-file.md#11-書き方) |
| `contract` | [1.1](01-file.md#11-書き方) |
| `contract_file` | [1.1](01-file.md#11-書き方) |
| `contract_item` | [1.1](01-file.md#11-書き方) |
| `int_value` | [1.1](01-file.md#11-書き方) |
| `json_value` | [1.1](01-file.md#11-書き方) |
| `label_rules` | [1.1](01-file.md#11-書き方) |
| `modifies_line` | [1.1](01-file.md#11-書き方) |
| `protocol_event` | [1.1](01-file.md#11-書き方) |
| `protocol_rule` | [1.1](01-file.md#11-書き方) |
| `reach_target` | [1.1](01-file.md#11-書き方) |
| `uses_line` | [1.1](01-file.md#11-書き方) |
