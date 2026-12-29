## 9.1 モジュール

1 つのファイルが 1 つのモジュールである。モジュールの名前は、ファイルのパスから決まる（`story/ch1.yomi` は `story::ch1`）。

- 1 つのファイル（`.yomi`・`.script.yomi`）が、1 つのモジュールである（[1 章](../01-lexical.md)）。 <!-- rule: module.one-file -->
- モジュールの名前（パス）は、探すディレクトリからの相対パスの、ファイル名の最初の `.` から後ろ（`.yomi`・`.script.yomi`）を除いたもので、区切りを `::` にする。`story/ch1.yomi` と `story/ch1.script.yomi` は、どちらも `story::ch1`、ルート直下の `main.yomi` は `main`。パスの各語は、識別子の規則（[1.4](../01-lexical.md#14-識別子)）に従う（日本語も使える）。識別子にならない語、予約語（`label` など）と同じ語は、エラー（`invalid_module_name`。ディレクトリの名前が識別子でなければ、その下のファイルがこのエラーになる）。組み込みの型の名前（`int` `fixed` `String` など。[1.5](../01-lexical.md#15-予約語と名前の種類)）は使える（`fixed.yomi` は `fixed`）。そのモジュールの中では、自分の名前を書かないので（[9.3](03-use.md)）、`fixed::MAX` は組み込みの型を指す。ほかのモジュールからは、`as` で別の名前を付けて `use` する（[9.3](03-use.md) の `import_hides_builtin_type`）。名前は、NFC に直して扱う（ファイルシステムによって、ファイル名の正規化の形が違うため。[1.4](../01-lexical.md#14-識別子)）。 <!-- rule: module.name-from-path -->
- 同じ名前のモジュールが複数あれば、エラー（`duplicate_module`）。ファイルの種類（[9.2](02-file-kinds.md)）が違っても、名前が同じならエラー（`intro.yomi` と `intro.script.yomi`）。ディレクトリが違えば、ファイル名が同じでも、別のモジュールである（`a/util.yomi` は `a::util`、`b/util.yomi` は `b::util`）。 <!-- rule: module.duplicate -->
- セーブ・差し替え表のキー・`visited` の文字列・開始位置（[10.5](../10-labels.md#105-開始位置)）には、パス全体を使う（`story::ch1::start`）。 <!-- rule: module.name-in-saved-keys -->
- **補足**：モジュールの最上位には、次のものを書ける。

```ebnf
module = { inner_attribute } { top_item } ;   (* inner_attribute は 3.10 *)
top_item = ( use_decl | { attribute } [ visibility ] decl | impl_decl | inherent_impl | embed_decl ) [ ";" ] ;   (* 行末の `;` は、あってもなくても同じ（1.7）。 impl は 3.6・3.7、embed_decl は 3.8、attribute は 3.9 *)
visibility = "pub" [ "(" ( "crate" | "super" | "self" | "in" vis_path ) ")" ] ;   (* 9.5 *)
vis_path   = ( "crate" | "self" | "super" ) { "::" ( "super" | identifier ) } ;
decl     = identity_decl | save_decl | persistent_decl | const_decl
         | enum_decl | struct_decl | type_alias | trait_decl | fn_decl | label_decl ;
```

- `use` は、ほかの宣言より前に書く。後ろに書くとエラー（`import_not_first`）。方言の埋め込みを変換したソースの `use` は、[3.8](../03-items/08-embed.md) の規則による。 <!-- rule: module.use-first -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`duplicate_module`](../13-diagnostics/07-codes-modules.md) | エラー | 同じ名前のモジュールが複数ある |
| [`import_hides_builtin_type`](../13-diagnostics/07-codes-modules.md) | エラー | `use` で使う名前が組み込みの型の名前（`use fixed`） |
| [`import_not_first`](../13-diagnostics/07-codes-modules.md) | エラー | `use` が、ほかの宣言より後ろにある |
| [`invalid_module_name`](../13-diagnostics/07-codes-modules.md) | エラー | モジュールの名前（パスの各語）が識別子でない、または予約語 |

### Rust との違い

- ファイルとディレクトリの置き場所でモジュールが決まる。`mod` の宣言は書かない。
