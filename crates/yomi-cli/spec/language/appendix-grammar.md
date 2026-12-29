# 付録 B. 文法のまとめ

Yomi の文法の全体を、各節の EBNF から集めて、節の順に並べる。規則の意味・制約・診断は、見出しのリンク先の節に書く。ここでは注釈（`(* … *)`）を省く。記法は [0.2](00-intro.md#02-ebnf-の記法)。始まりの規則は、ソースファイルの `module`（9.1）、凍結スキーマの `schema_file` と移行ファイルの `migrations_file`（14 章）である。

この付録は、各節の EBNF から自動で作る（手で直さない）。

## 規則

### [1.1 ソース](01-lexical.md#11-ソース)

```ebnf
newline = "\n" | "\r\n" ;
sep     = newline | ";" ;
```

### [1.4 識別子](01-lexical.md#14-識別子)

```ebnf
identifier     = [ "r#" ] ident_start { ident_continue } ;
ident_start    = XID_Start | "_" ;
ident_continue = XID_Continue ;
```

### [1.5 予約語と名前の種類](01-lexical.md#15-予約語と名前の種類)

```ebnf
any_name      = identifier | reserved_word ;
reserved_word = ? 上の予約語のどれか ? ;
```

### [1.6 リテラル](01-lexical.md#16-リテラル)

```ebnf
int_literal   = digit { digit | "_" }
              | "0x" hex_digit { hex_digit | "_" }
              | "0o" oct_digit { oct_digit | "_" }
              | "0b" bin_digit { bin_digit | "_" } ;
float_literal = digit { digit | "_" } [ "." digit { digit | "_" } ] [ exponent ] ;
exponent      = ( "e" | "E" ) [ "+" | "-" ] digit { digit | "_" } ;
number_literal = ( int_literal | float_literal ) [ number_suffix ] ;
number_suffix = [ "_" ] ( "i64" | "f64" | "fx" ) ;
bool_literal  = "true" | "false" ;
digit         = "0" … "9" ;
nonzero_digit = "1" … "9" ;
hex_digit     = digit | "a" … "f" | "A" … "F" ;
oct_digit     = "0" … "7" ;
bin_digit     = "0" | "1" ;
```

```ebnf
string_literal = '"' { string_char | string_escape | interpolation } '"' | raw_string ;
string_char    = ? '"'・'\\'・'$' 以外の文字（改行を含む） ? ;
string_escape  = "\\" ( '"' | "\\" | "n" | "t" | "r" | "0" | "'" | "$" )
               | "\\x" oct_digit hex_digit
               | "\\u{" hex_digit { hex_digit } "}" ;
raw_string     = "r" { "#" } '"' { raw_char } '"' { "#" } ;
raw_char       = ? 閉じの '"' と "#" の並び以外の文字 ? ;
interpolation  = "${" expression "}" ;
```

```ebnf
char_literal = "'" ( char_char | string_escape ) "'" ;
char_char    = ? "'"・改行・'\\' 以外の 1 文字 ? ;
```

### [2.2 コマンド行](02-lines.md#22-コマンド行)

```ebnf
command_line = command_call | "@" method_line ;
command_call = "@" name_path ( call_args [ block_arg ] | block_arg ) [ "?" ] ;
```

### [2.3 コマンドの戻り値を受ける](02-lines.md#23-コマンドの戻り値を受ける)

```ebnf
bind_value = expression | stop_call | spawn_expr ;
stop_call  = command_call | label_call | wait_expr ;
```

### [2.4 @ なしの呼び出しの文](02-lines.md#24--なしの呼び出しの文)

```ebnf
bare_call_line = name_path [ turbofish ] ( call_args [ block_arg ] | block_arg ) [ "?" ] | method_line ;
method_line    = target { postfix_op } "." any_name [ turbofish ] ( call_args [ block_arg ] | block_arg ) [ "?" ] ;
```

### [2.5 identity の宣言](02-lines.md#25-identity-の宣言)

```ebnf
identity_decl = "identity" identifier "=" string_literal ;
```

### [3.1 関数](03-items/01-functions.md#31-関数)

```ebnf
fn_decl = [ "const" ] [ "infix" ] "fn" identifier [ type_params ] "(" [ param { "," param } [ "," ] ] ")" [ "->" type ] [ where_clause ] block ;
type_params = "<" type_param { "," type_param } ">" ;
where_clause = "where" where_item { "," where_item } [ "," ] ;
where_item  = identifier ":" constraint { "+" constraint } ;
type_param  = identifier [ ":" constraint { "+" constraint } ] [ "=" type ] ;
constraint  = "Eq" | "Ord" | "Key" | "Lerp" | op_constraint | trait_path [ "<" trait_arg { "," trait_arg } ">" ] ;
trait_path  = ( identifier | "self" "::" any_name ) { "::" any_name } ;
trait_arg   = type | identifier "=" type ;
op_constraint = op_trait [ "<" [ type "," ] "Output" "=" type ">" ] ;
op_trait    = "Add" | "Sub" | "Mul" | "Div" | "Rem" | "BitAnd" | "BitOr" | "BitXor" | "Shl" | "Shr" | "Neg" | "Not" | "Pos" ;
param   = ( [ "mut" ] identifier | "_" ) ":" [ "&" ] type [ "=" expression ]
        | ( identifier | "_" ) ":" "&" "mut" type ;
```

### [3.2 定数と定数の関数](03-items/02-constants.md#32-定数と定数の関数)

```ebnf
const_decl = "const" identifier [ ":" type ] "=" expression ;
```

### [3.3 モジュール変数（save var・persistent var）](03-items/03-module-variables.md#33-モジュール変数save-varpersistent-var)

```ebnf
save_decl       = "save" "var" identifier ":" type "=" expression ;
persistent_decl = "persistent" "var" identifier ":" type "=" expression ;
```

### [3.4 struct と enum](03-items/04-structs-enums.md#34-struct-と-enum)

```ebnf
enum_decl   = "enum" identifier [ type_params ] "{" variant { "," variant } [ "," ] "}" ;
variant     = identifier [ "(" type { "," type } ")" | "{" [ vfield { "," vfield } [ "," ] ] "}" | "=" expression ] ;
vfield      = any_name ":" type [ "=" expression ] ;
struct_decl = "struct" identifier [ type_params ]
              [ "{" [ field { "," field } [ "," ] ] "}" | "(" tuple_field { "," tuple_field } [ "," ] ")" ] ;
tuple_field = [ visibility ] type ;
field       = [ visibility ] any_name ":" type [ "=" expression ] ;
```

### [3.5 型の別名](03-items/05-type-aliases.md#35-型の別名)

```ebnf
type_alias = "type" identifier [ "<" identifier { "," identifier } ">" ] "=" type ;
```

### [3.6 トレイト](03-items/06-traits.md#36-トレイト)

```ebnf
trait_decl  = "trait" identifier [ type_params ] [ ":" bounds ] [ where_clause ] "{" { trait_item } "}" ;
bounds      = constraint { "+" constraint } ;
trait_item  = { attribute } ( trait_fn | assoc_const ) | assoc_type ;
trait_fn    = "fn" identifier [ type_params ] "(" ( self_param { "," param } [ "," ] | [ param { "," param } [ "," ] ] ) ")" [ "->" type ] [ where_clause ] [ block ] [ ";" ] ;
assoc_const = "const" identifier ":" type [ "=" expression ] [ ";" ] ;
assoc_type  = "type" identifier [ ":" bounds ] [ ";" ] ;
impl_decl   = "impl" [ type_params ] trait_ref "for" impl_target [ "by" "self" "." identifier ] [ where_clause ] "{" { impl_item } "}" ;
trait_ref   = trait_path [ "<" type { "," type } ">" ] ;
impl_target = type_name [ "<" identifier { "," identifier } ">" ] ;
impl_item   = impl_fn | impl_const | type_def ;
impl_const  = "const" identifier ":" type "=" expression [ ";" ] ;
type_def    = "type" identifier "=" type [ ";" ] ;
impl_fn     = [ "const" ] "fn" identifier [ type_params ] "(" ( self_param { "," param } [ "," ] | [ param { "," param } [ "," ] ] ) ")" [ "->" type ] [ where_clause ] block [ ";" ] ;
self_param  = [ "&" [ "mut" ] | "mut" ] "self" ;
type_name   = name_path ;
```

### [3.7 固有のメソッド](03-items/07-impl.md#37-固有のメソッド)

```ebnf
inherent_impl = "impl" [ type_params ] impl_target [ where_clause ] "{" { { attribute } ( inherent_fn | inherent_const ) } "}" ;
inherent_fn   = [ visibility ] [ "const" ] "fn" identifier [ type_params ] "(" [ ( self_param | param ) { "," param } [ "," ] ] ")" [ "->" type ] [ where_clause ] block [ ";" ] ;
inherent_const = [ visibility ] "const" identifier [ ":" type ] "=" expression [ ";" ] ;
```

### [3.8 ブロックの埋め込み（script）](03-items/08-embed.md#38-ブロックの埋め込みscript)

```ebnf
embed_decl    = "script" [ identifier ] "{" embed_content "}" ;
embed_content = { ? 行 ? } ;
```

### [3.9 属性（#[deprecated]・#[non_exhaustive]）](03-items/09-attributes.md#39-属性deprecatednon_exhaustive)

```ebnf
attribute   = "#[" ( deprecated | "non_exhaustive" | test_attr | label_attr ) "]" | contract_attr ;
deprecated  = "deprecated" [ "=" string_literal | "(" [ dep_arg { "," dep_arg } ] ")" ] ;
dep_arg     = ( "since" | "note" ) "=" string_literal ;
```

### [3.10 契約（#[requires]・#[ensures]・#![invariant]）](03-items/10-contracts.md#310-契約requiresensuresinvariant)

```ebnf
contract_attr    = requires_attr | ensures_attr ;
requires_attr    = "#[" "requires" "(" expression ")" "]" ;
ensures_attr     = "#[" "ensures" "(" "|" ( identifier | "_" ) "|" expression ")" "]" ;
inner_attribute  = "#![" "invariant" "(" expression ")" "]" ;
```

### [3.11 テスト（#[test]）](03-items/11-tests.md#311-テストtest)

```ebnf
test_attr = "test" [ "(" "seed" "=" int_literal ")" ] ;
```

### [3.12 ラベルの属性（#[history(local)]・#[explore(skip)]）](03-items/12-label-attributes.md#312-ラベルの属性historylocalexploreskip)

```ebnf
label_attr = "history" "(" "local" ")" | "explore" "(" "skip" ")" ;
```

### [4.1 型の一覧](04-types/01-overview.md#41-型の一覧)

```ebnf
type = "int" | "i64" | "float" | "f64" | "fixed" | "bool" | "char" | "str"
     | "list" "<" type ">"
     | "map" "<" type "," type ">"
     | "Option" "<" type ">"
     | "Result" "<" type "," type ">"
     | "Range" | "Iter" "<" type ">"
     | "(" type ")"
     | "(" ")"
     | "(" type "," [ type { "," type } [ "," ] ] ")"
     | "fn" "(" [ fn_type_param { "," fn_type_param } ] ")" [ "->" type ]
     | "label" "(" [ type { "," type } ] ")" [ "->" type ]
     | "dyn" name_path [ "<" trait_arg { "," trait_arg } ">" ]
     | "impl" constraint { "+" constraint }
     | "<" type "as" name_path [ "<" type { "," type } ">" ] ">" "::" any_name { "::" any_name }
     | "!"
     | name_path [ "<" type { "," type } ">" ] ;
fn_type_param = [ "&" [ "mut" ] ] type ;
```

### [4.4 型引数](04-types/04-generics.md#44-型引数)

```ebnf
turbofish = "::" "<" type_arg { "," type_arg } [ "," ] ">" ;
type_arg  = type | "_" ;
```

### [5.1 文の一覧とブロック](05-statements/01-overview.md#51-文の一覧とブロック)

```ebnf
block        = "{" { statement } "}" ;
statement    = let_stmt | let_else_stmt | let_struct_stmt | let_tuple_stmt | assign_stmt | if_stmt
             | [ loop_label ":" ] ( while_stmt | for_stmt | loop_stmt )
             | match_stmt | break_stmt | continue_stmt | return_stmt | defer_stmt
             | command_line | bare_call_line
             | label_call_stmt | end_stmt | yield_stmt
             | choice_stmt | spawn_stmt | wait_expr | select_stmt | scope_stmt
             | fn_decl | use_stmt
             | expression ;
let_stmt     = "let" [ "mut" ] ( identifier | "_" ) [ ":" type ] "=" bind_value ;
assign_stmt  = target assign_op expression
             | target "=" bind_value ;
target       = name_path { "." any_name | "." tuple_index | "[" expression "]" } ;
assign_op    = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" ;
let_else_stmt = "let" let_pattern "=" bind_value "else" block ;
let_pattern  = pattern ;
let_tuple_stmt = "let" ( tuple_pat | tuple_struct_pat ) [ ":" type ] "=" bind_value ;
let_struct_stmt = "let" [ type ] "{" field_bind { "," field_bind } [ "," [ ".." ] ] "}" "=" bind_value ;
field_bind   = "mut" identifier | any_name [ "as" [ "mut" ] ( identifier | "_" ) ] | any_name ":" "_" ;
if_stmt      = "if" condition block [ "else" ( if_stmt | block ) ] ;
while_stmt   = "while" condition block ;
condition    = cond_term { "&&" cond_term } ;
cond_term    = "let" pattern "=" scrutinee | expression ;
scrutinee    = expression | stop_call | mut_head ;
mut_head     = "&" "mut" target ;
for_stmt     = "for" loop_vars "in" ( [ "&" ] expression | mut_head ) block
             | postfix "." "each" "{" loop_vars "=>" { statement } "}" ;
use_stmt     = "use" import_tree ;
loop_vars    = [ loop_name "," ] ( loop_name | tuple_pat ) ;
loop_name    = [ "mut" ] identifier | "_" ;
return_stmt  = "return" [ expression | stop_call ] ;
loop_stmt    = "loop" block ;
loop_label   = "'" identifier ;
break_stmt   = "break" [ loop_label ] [ expression ] ;
continue_stmt = "continue" [ loop_label ] ;
defer_stmt   = "defer" ( statement | block ) ;
```

### [6.1 式の構文と優先順位](06-expressions/01-overview.md#61-式の構文と優先順位)

```ebnf
expression = range_expr ;
range_expr = or_expr [ ( ".." | "..=" ) or_expr ] ;
or_expr    = and_expr { "||" and_expr } ;
and_expr   = eq_expr  { "&&" eq_expr } ;
eq_expr    = cmp_expr [ ( "==" | "!=" ) cmp_expr ] ;
cmp_expr   = infix_expr [ ( "<" | "<=" | ">" | ">=" ) infix_expr ] ;
infix_expr = bor_expr { identifier bor_expr } ;
bor_expr   = bxor_expr { "|" bxor_expr } ;
bxor_expr  = band_expr { "^" band_expr } ;
band_expr  = shift_expr { "&" shift_expr } ;
shift_expr = add_expr { ( "<<" | ">>" ) add_expr } ;
add_expr   = mul_expr { ( "+" | "-" ) mul_expr } ;
mul_expr   = unary    { ( "*" | "/" | "%" ) unary } ;
unary      = ( "-" | "!" | "+" ) unary | postfix ;
postfix    = primary { postfix_op } ;
postfix_op = call_args [ block_arg ] | "." any_name [ turbofish ] [ block_arg ] | "." tuple_index | "[" index "]" | "?" ;
index      = expression | [ expression ] ".." | ( ".." | "..=" ) expression ;
tuple_index = "0" | nonzero_digit { digit } ;
call_args  = "(" [ call_arg { "," call_arg } [ "," ] ] ")" ;
call_arg   = [ any_name ":" ] ( index | mut_arg | "&" expression ) ;
mut_arg    = "&" "mut" target ;
primary    = number_literal | bool_literal | string_literal | char_literal
           | path [ block_arg ] | "(" expression ")"
           | "(" ")"
           | "(" expression "," [ expression { "," expression } [ "," ] ] ")"
           | list_literal | map_literal | struct_literal
           | "Some" "(" expression [ "," ] ")" | "None"
           | lambda | if_expr | match_expr | loop_expr | block_expr | labeled_block ;
if_expr      = "if" condition value_block
               "else" ( if_expr | value_block ) ;
match_expr   = "match" expression "{" { expr_arm } "}" ;
loop_expr    = [ loop_label ":" ] "loop" "{" { statement } "}" ;
block_expr   = "{" block_items "}" ;
block_items  = { statement sep } [ expression [ sep ] ] ;
labeled_block = loop_label ":" "{" block_items "}" ;
expr_arm     = pattern [ "if" expression ] "=>" ( value_block | expression | exit_stmt ) [ "," ] ;
value_block  = "{" { statement sep } ( expression | exit_stmt ) [ sep ] "}" ;
exit_stmt    = return_stmt | break_stmt | continue_stmt | end_stmt ;
lambda       = ( "||" | "|" [ lambda_param { "," lambda_param } ] "|" ) ( expression | [ "->" type ] lambda_block ) ;
lambda_block = "{" block_items "}" ;
lambda_param = ( [ "mut" ] identifier | "_" | tuple_pat ) [ ":" [ "&" "mut" ] type ] ;
list_literal = "[" [ expression { "," expression } [ "," ] ] "]" ;
map_literal  = "map" "{" [ map_entry { "," map_entry } [ "," ] ] "}" ;
map_entry    = expression ":" expression ;
```

### [6.2 リテラルと値の式](06-expressions/02-literals.md#62-リテラルと値の式)

```ebnf
struct_literal = path "{" [ field_init { "," field_init } [ "," rest ] [ "," ] | rest [ "," ] ] "}" ;
rest           = ".." expression | ".." ;
field_init     = any_name ":" expression | identifier ;
```

### [7.1 match とパターン](07-patterns.md#71-match-とパターン)

```ebnf
match_stmt = "match" ( expression | stop_call | mut_head ) "{" { match_arm } "}" ;
match_arm  = pattern [ "if" expression ] "=>" ( block | statement ) [ "," ] ;
pattern    = alt { "|" alt } ;
alt        = "_" | literal | range_pat | identifier
           | "Some" "(" pattern ")" | "None"
           | ( pat_path | "Self" ) "(" pattern { "," pattern } ")"
           | pat_path
           | [ pat_path | "Self" ] "{" [ field_pats ] "}"
           | ( identifier | "_" ) ":" type_name
           | "(" pattern ")"
           | "(" ")"
           | "(" pattern "," [ pattern { "," pattern } [ "," ] ] ")"
           | "[" [ list_elem { "," list_elem } [ "," ] ] "]"
           | identifier "@" alt
           | "mut" identifier [ "@" alt ] ;
pat_path   = ( identifier | ( "self" | "Self" ) "::" any_name ) { "::" any_name } ;
list_elem  = pattern | [ identifier "@" ] ".." ;
tuple_pat  = "(" ")" | "(" bind_pat "," [ bind_pat { "," bind_pat } [ "," ] ] ")" ;
bind_pat   = [ "mut" ] identifier | "_" | tuple_pat | tuple_struct_pat ;
tuple_struct_pat = ( pat_path | "Self" ) "(" bind_pat { "," bind_pat } ")" ;
field_pats = field_pat { "," field_pat } [ "," [ ".." ] ] | ".." ;
field_pat  = any_name [ ":" pattern | "as" [ "mut" ] identifier ] | "mut" identifier ;
literal    = [ "-" ] int_literal | char_literal | string_literal | bool_literal ;
range_pat  = range_end ( ".." | "..=" ) range_end | range_end ".." | ( ".." | "..=" ) range_end ;
range_end  = int_lit | char_literal ;
int_lit    = [ "-" ] int_literal ;
```

### [8.1 ブロック引数](08-block-args.md#81-ブロック引数)

```ebnf
block_arg  = "{" [ block_params "=>" ] { block_item sep } [ block_item [ sep ] ] "}" ;
block_params = ( identifier | "_" ) { "," ( identifier | "_" ) } ;
block_item = statement | expression | spread ;
spread     = ".." expression ;
```

### [9.1 モジュール](09-modules/01-modules.md#91-モジュール)

```ebnf
module = { inner_attribute } { top_item } ;
top_item = ( use_decl | { attribute } [ visibility ] decl | impl_decl | inherent_impl | embed_decl ) [ ";" ] ;
visibility = "pub" [ "(" ( "crate" | "super" | "self" | "in" vis_path ) ")" ] ;
vis_path   = ( "crate" | "self" | "super" ) { "::" ( "super" | identifier ) } ;
decl     = identity_decl | save_decl | persistent_decl | const_decl
         | enum_decl | struct_decl | type_alias | trait_decl | fn_decl | label_decl ;
```

### [9.3 use](09-modules/03-use.md#93-use)

```ebnf
use_decl    = [ visibility ] "use" import_tree ;
import_tree = import_path [ "as" identifier ]
            | import_path "::" "*"
            | [ import_path "::" ] "{" import_tree { "," import_tree } [ "," ] "}"
            | "self" [ "as" identifier ] ;
import_path = [ path_head "::" ] identifier { "::" identifier } ;
path_head   = "self" | "crate" | "super" { "::" "super" } ;
```

### [9.4 名前空間をたどる参照（::）](09-modules/04-paths.md#94-名前空間をたどる参照)

```ebnf
path       = path_start [ turbofish ] { "::" any_name [ turbofish ] } ;
name_path  = path_start { "::" any_name } ;
path_start = identifier | "self" | "Self" ;
```

### [10.1 ラベル](10-labels.md#101-ラベル)

```ebnf
label_decl = "label" identifier [ "(" [ label_param { "," label_param } [ "," ] ] ")" [ "->" type ] [ yields ] ] block ;
yields     = "yields" [ "(" [ type { "," type } ] ")" ] ;
label_param = ( [ "mut" ] identifier | "_" ) ":" [ "&" ] type [ "=" expression ] ;
label_path = name_path ;
```

### [10.2 呼び出し：call](10-labels.md#102-呼び出しcall)

```ebnf
label_call      = "call" target call_args [ "?" | label_block ] ;
label_block     = "{" [ block_params "=>" ] { statement } "}" ;
label_call_stmt = label_call ;
```

### [10.3 ブロックを受け取るラベル](10-labels.md#103-ブロックを受け取るラベル)

```ebnf
yield_stmt = "yield" [ call_args ] ;
```

### [10.4 return と end](10-labels.md#104-return-と-end)

```ebnf
end_stmt = "end" ;
```

### [11.1 選択](11-stops-fibers/01-choice.md#111-選択)

```ebnf
choice_stmt   = "choice" "{" { choice_option } "}" ;
choice_option = expression [ "if" expression ] "=>" ( block | statement ) ;
```

### [11.4 ファイバー](11-stops-fibers/04-fibers.md#114-ファイバー)

```ebnf
spawn_expr = "spawn" ( target call_args | block ) ;
spawn_stmt = spawn_expr ;
scope_stmt = "scope" block ;
wait_expr  = expression "." ( "join" | "recv" | "join_next" ) "(" ")" [ "?" ] | ( "join" | "recv" ) wait_place ;
wait_place = ( identifier | "self" ) { "." any_name | "." tuple_index | "[" expression "]" } ;
```

### [11.6 select](11-stops-fibers/06-select.md#116-select)

```ebnf
select_stmt = "select" "{" select_arm { select_arm } [ select_else ] "}" ;
select_arm  = [ "let" pattern "=" ] select_wait [ "if" expression ] "=>" ( block | statement ) [ "," ] ;
select_wait = expression "." ( "recv" "(" ")" | "join" "(" ")" | "join_next" "(" ")" | "send" "(" expression ")" )
            | ( "join" | "recv" ) wait_place
            | select_command ;
select_command = "@" name_path ( call_args [ block_arg ] | block_arg ) ;
select_else = "else" "=>" ( block | statement ) [ "," ] ;
```

### [14.3 凍結スキーマ](14-migrate.md#143-凍結スキーマ)

```ebnf
schema_file   = schema_header { schema_module } ;
schema_header = "schema" int_literal "hash" string_literal ;
schema_module = "module" module_path "{" { schema_item } "}" ;
module_path   = identifier { "::" identifier } ;
schema_item   = struct_decl | enum_decl | schema_var ;
schema_var    = ( "save" | "persistent" ) "var" identifier ":" type ;
```

### [14.4 migrations モジュール](14-migrate.md#144-migrations-モジュール)

```ebnf
migrations_file = [ min_decl ] { migrate_block } ;
min_decl        = "min_save_version" int_literal ;
migrate_block   = "migrate" int_literal "{" { migrate_stmt } "}" ;
migrate_stmt      = rename_stmt | convert_type_stmt | convert_stmt | drop_stmt ;
rename_stmt       = "rename" ( ( "fn" | "label" ) var_ref "->" var_ref | member_ref "->" member_ref ) ;
convert_stmt      = "convert" var_ref ":" type "->" [ var_ref ":" ] type "=" lambda ;
convert_type_stmt = "convert" "type" type "->" type "=" lambda ;
drop_stmt         = "drop" member_ref ;
member_ref        = var_ref [ "." identifier ] ;
var_ref           = [ version_prefix ] [ module_path "::" ] identifier ;
version_prefix  = "v" digit { digit } "::" ;
```

## 規則の索引

| 規則 | 節 |
| --- | --- |
| `add_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `alt` | [7.1](07-patterns.md#71-match-とパターン) |
| `and_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `any_name` | [1.5](01-lexical.md#15-予約語と名前の種類) |
| `assign_op` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `assign_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `assoc_const` | [3.6](03-items/06-traits.md#36-トレイト) |
| `assoc_type` | [3.6](03-items/06-traits.md#36-トレイト) |
| `attribute` | [3.9](03-items/09-attributes.md#39-属性deprecatednon_exhaustive) |
| `band_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `bare_call_line` | [2.4](02-lines.md#24--なしの呼び出しの文) |
| `bin_digit` | [1.6](01-lexical.md#16-リテラル) |
| `bind_pat` | [7.1](07-patterns.md#71-match-とパターン) |
| `bind_value` | [2.3](02-lines.md#23-コマンドの戻り値を受ける) |
| `block` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `block_arg` | [8.1](08-block-args.md#81-ブロック引数) |
| `block_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `block_item` | [8.1](08-block-args.md#81-ブロック引数) |
| `block_items` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `block_params` | [8.1](08-block-args.md#81-ブロック引数) |
| `bool_literal` | [1.6](01-lexical.md#16-リテラル) |
| `bor_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `bounds` | [3.6](03-items/06-traits.md#36-トレイト) |
| `break_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `bxor_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `call_arg` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `call_args` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `char_char` | [1.6](01-lexical.md#16-リテラル) |
| `char_literal` | [1.6](01-lexical.md#16-リテラル) |
| `choice_option` | [11.1](11-stops-fibers/01-choice.md#111-選択) |
| `choice_stmt` | [11.1](11-stops-fibers/01-choice.md#111-選択) |
| `cmp_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `command_call` | [2.2](02-lines.md#22-コマンド行) |
| `command_line` | [2.2](02-lines.md#22-コマンド行) |
| `cond_term` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `condition` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `const_decl` | [3.2](03-items/02-constants.md#32-定数と定数の関数) |
| `constraint` | [3.1](03-items/01-functions.md#31-関数) |
| `continue_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `contract_attr` | [3.10](03-items/10-contracts.md#310-契約requiresensuresinvariant) |
| `convert_stmt` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `convert_type_stmt` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `decl` | [9.1](09-modules/01-modules.md#91-モジュール) |
| `defer_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `dep_arg` | [3.9](03-items/09-attributes.md#39-属性deprecatednon_exhaustive) |
| `deprecated` | [3.9](03-items/09-attributes.md#39-属性deprecatednon_exhaustive) |
| `digit` | [1.6](01-lexical.md#16-リテラル) |
| `drop_stmt` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `embed_content` | [3.8](03-items/08-embed.md#38-ブロックの埋め込みscript) |
| `embed_decl` | [3.8](03-items/08-embed.md#38-ブロックの埋め込みscript) |
| `end_stmt` | [10.4](10-labels.md#104-return-と-end) |
| `ensures_attr` | [3.10](03-items/10-contracts.md#310-契約requiresensuresinvariant) |
| `enum_decl` | [3.4](03-items/04-structs-enums.md#34-struct-と-enum) |
| `eq_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `exit_stmt` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `exponent` | [1.6](01-lexical.md#16-リテラル) |
| `expr_arm` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `expression` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `field` | [3.4](03-items/04-structs-enums.md#34-struct-と-enum) |
| `field_bind` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `field_init` | [6.2](06-expressions/02-literals.md#62-リテラルと値の式) |
| `field_pat` | [7.1](07-patterns.md#71-match-とパターン) |
| `field_pats` | [7.1](07-patterns.md#71-match-とパターン) |
| `float_literal` | [1.6](01-lexical.md#16-リテラル) |
| `fn_decl` | [3.1](03-items/01-functions.md#31-関数) |
| `fn_type_param` | [4.1](04-types/01-overview.md#41-型の一覧) |
| `for_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `hex_digit` | [1.6](01-lexical.md#16-リテラル) |
| `ident_continue` | [1.4](01-lexical.md#14-識別子) |
| `ident_start` | [1.4](01-lexical.md#14-識別子) |
| `identifier` | [1.4](01-lexical.md#14-識別子) |
| `identity_decl` | [2.5](02-lines.md#25-identity-の宣言) |
| `if_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `if_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `impl_const` | [3.6](03-items/06-traits.md#36-トレイト) |
| `impl_decl` | [3.6](03-items/06-traits.md#36-トレイト) |
| `impl_fn` | [3.6](03-items/06-traits.md#36-トレイト) |
| `impl_item` | [3.6](03-items/06-traits.md#36-トレイト) |
| `impl_target` | [3.6](03-items/06-traits.md#36-トレイト) |
| `import_path` | [9.3](09-modules/03-use.md#93-use) |
| `import_tree` | [9.3](09-modules/03-use.md#93-use) |
| `index` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `infix_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `inherent_const` | [3.7](03-items/07-impl.md#37-固有のメソッド) |
| `inherent_fn` | [3.7](03-items/07-impl.md#37-固有のメソッド) |
| `inherent_impl` | [3.7](03-items/07-impl.md#37-固有のメソッド) |
| `inner_attribute` | [3.10](03-items/10-contracts.md#310-契約requiresensuresinvariant) |
| `int_lit` | [7.1](07-patterns.md#71-match-とパターン) |
| `int_literal` | [1.6](01-lexical.md#16-リテラル) |
| `interpolation` | [1.6](01-lexical.md#16-リテラル) |
| `label_attr` | [3.12](03-items/12-label-attributes.md#312-ラベルの属性historylocalexploreskip) |
| `label_block` | [10.2](10-labels.md#102-呼び出しcall) |
| `label_call` | [10.2](10-labels.md#102-呼び出しcall) |
| `label_call_stmt` | [10.2](10-labels.md#102-呼び出しcall) |
| `label_decl` | [10.1](10-labels.md#101-ラベル) |
| `label_param` | [10.1](10-labels.md#101-ラベル) |
| `label_path` | [10.1](10-labels.md#101-ラベル) |
| `labeled_block` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `lambda` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `lambda_block` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `lambda_param` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `let_else_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `let_pattern` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `let_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `let_struct_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `let_tuple_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `list_elem` | [7.1](07-patterns.md#71-match-とパターン) |
| `list_literal` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `literal` | [7.1](07-patterns.md#71-match-とパターン) |
| `loop_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `loop_label` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `loop_name` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `loop_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `loop_vars` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `map_entry` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `map_literal` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `match_arm` | [7.1](07-patterns.md#71-match-とパターン) |
| `match_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `match_stmt` | [7.1](07-patterns.md#71-match-とパターン) |
| `member_ref` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `method_line` | [2.4](02-lines.md#24--なしの呼び出しの文) |
| `migrate_block` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `migrate_stmt` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `migrations_file` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `min_decl` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `module` | [9.1](09-modules/01-modules.md#91-モジュール) |
| `module_path` | [14.3](14-migrate.md#143-凍結スキーマ) |
| `mul_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `mut_arg` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `mut_head` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `name_path` | [9.4](09-modules/04-paths.md#94-名前空間をたどる参照) |
| `newline` | [1.1](01-lexical.md#11-ソース) |
| `nonzero_digit` | [1.6](01-lexical.md#16-リテラル) |
| `number_literal` | [1.6](01-lexical.md#16-リテラル) |
| `number_suffix` | [1.6](01-lexical.md#16-リテラル) |
| `oct_digit` | [1.6](01-lexical.md#16-リテラル) |
| `op_constraint` | [3.1](03-items/01-functions.md#31-関数) |
| `op_trait` | [3.1](03-items/01-functions.md#31-関数) |
| `or_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `param` | [3.1](03-items/01-functions.md#31-関数) |
| `pat_path` | [7.1](07-patterns.md#71-match-とパターン) |
| `path` | [9.4](09-modules/04-paths.md#94-名前空間をたどる参照) |
| `path_head` | [9.3](09-modules/03-use.md#93-use) |
| `path_start` | [9.4](09-modules/04-paths.md#94-名前空間をたどる参照) |
| `pattern` | [7.1](07-patterns.md#71-match-とパターン) |
| `persistent_decl` | [3.3](03-items/03-module-variables.md#33-モジュール変数save-varpersistent-var) |
| `postfix` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `postfix_op` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `primary` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `range_end` | [7.1](07-patterns.md#71-match-とパターン) |
| `range_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `range_pat` | [7.1](07-patterns.md#71-match-とパターン) |
| `raw_char` | [1.6](01-lexical.md#16-リテラル) |
| `raw_string` | [1.6](01-lexical.md#16-リテラル) |
| `rename_stmt` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `requires_attr` | [3.10](03-items/10-contracts.md#310-契約requiresensuresinvariant) |
| `reserved_word` | [1.5](01-lexical.md#15-予約語と名前の種類) |
| `rest` | [6.2](06-expressions/02-literals.md#62-リテラルと値の式) |
| `return_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `save_decl` | [3.3](03-items/03-module-variables.md#33-モジュール変数save-varpersistent-var) |
| `schema_file` | [14.3](14-migrate.md#143-凍結スキーマ) |
| `schema_header` | [14.3](14-migrate.md#143-凍結スキーマ) |
| `schema_item` | [14.3](14-migrate.md#143-凍結スキーマ) |
| `schema_module` | [14.3](14-migrate.md#143-凍結スキーマ) |
| `schema_var` | [14.3](14-migrate.md#143-凍結スキーマ) |
| `scope_stmt` | [11.4](11-stops-fibers/04-fibers.md#114-ファイバー) |
| `scrutinee` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `select_arm` | [11.6](11-stops-fibers/06-select.md#116-select) |
| `select_command` | [11.6](11-stops-fibers/06-select.md#116-select) |
| `select_else` | [11.6](11-stops-fibers/06-select.md#116-select) |
| `select_stmt` | [11.6](11-stops-fibers/06-select.md#116-select) |
| `select_wait` | [11.6](11-stops-fibers/06-select.md#116-select) |
| `self_param` | [3.6](03-items/06-traits.md#36-トレイト) |
| `sep` | [1.1](01-lexical.md#11-ソース) |
| `shift_expr` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `spawn_expr` | [11.4](11-stops-fibers/04-fibers.md#114-ファイバー) |
| `spawn_stmt` | [11.4](11-stops-fibers/04-fibers.md#114-ファイバー) |
| `spread` | [8.1](08-block-args.md#81-ブロック引数) |
| `statement` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `stop_call` | [2.3](02-lines.md#23-コマンドの戻り値を受ける) |
| `string_char` | [1.6](01-lexical.md#16-リテラル) |
| `string_escape` | [1.6](01-lexical.md#16-リテラル) |
| `string_literal` | [1.6](01-lexical.md#16-リテラル) |
| `struct_decl` | [3.4](03-items/04-structs-enums.md#34-struct-と-enum) |
| `struct_literal` | [6.2](06-expressions/02-literals.md#62-リテラルと値の式) |
| `target` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `test_attr` | [3.11](03-items/11-tests.md#311-テストtest) |
| `top_item` | [9.1](09-modules/01-modules.md#91-モジュール) |
| `trait_arg` | [3.1](03-items/01-functions.md#31-関数) |
| `trait_decl` | [3.6](03-items/06-traits.md#36-トレイト) |
| `trait_fn` | [3.6](03-items/06-traits.md#36-トレイト) |
| `trait_item` | [3.6](03-items/06-traits.md#36-トレイト) |
| `trait_path` | [3.1](03-items/01-functions.md#31-関数) |
| `trait_ref` | [3.6](03-items/06-traits.md#36-トレイト) |
| `tuple_field` | [3.4](03-items/04-structs-enums.md#34-struct-と-enum) |
| `tuple_index` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `tuple_pat` | [7.1](07-patterns.md#71-match-とパターン) |
| `tuple_struct_pat` | [7.1](07-patterns.md#71-match-とパターン) |
| `turbofish` | [4.4](04-types/04-generics.md#44-型引数) |
| `type` | [4.1](04-types/01-overview.md#41-型の一覧) |
| `type_alias` | [3.5](03-items/05-type-aliases.md#35-型の別名) |
| `type_arg` | [4.4](04-types/04-generics.md#44-型引数) |
| `type_def` | [3.6](03-items/06-traits.md#36-トレイト) |
| `type_name` | [3.6](03-items/06-traits.md#36-トレイト) |
| `type_param` | [3.1](03-items/01-functions.md#31-関数) |
| `type_params` | [3.1](03-items/01-functions.md#31-関数) |
| `unary` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `use_decl` | [9.3](09-modules/03-use.md#93-use) |
| `use_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `value_block` | [6.1](06-expressions/01-overview.md#61-式の構文と優先順位) |
| `var_ref` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `variant` | [3.4](03-items/04-structs-enums.md#34-struct-と-enum) |
| `version_prefix` | [14.4](14-migrate.md#144-migrations-モジュール) |
| `vfield` | [3.4](03-items/04-structs-enums.md#34-struct-と-enum) |
| `vis_path` | [9.1](09-modules/01-modules.md#91-モジュール) |
| `visibility` | [9.1](09-modules/01-modules.md#91-モジュール) |
| `wait_expr` | [11.4](11-stops-fibers/04-fibers.md#114-ファイバー) |
| `wait_place` | [11.4](11-stops-fibers/04-fibers.md#114-ファイバー) |
| `where_clause` | [3.1](03-items/01-functions.md#31-関数) |
| `where_item` | [3.1](03-items/01-functions.md#31-関数) |
| `while_stmt` | [5.1](05-statements/01-overview.md#51-文の一覧とブロック) |
| `yield_stmt` | [10.3](10-labels.md#103-ブロックを受け取るラベル) |
| `yields` | [10.1](10-labels.md#101-ラベル) |
