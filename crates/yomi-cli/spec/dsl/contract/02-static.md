# 2. `uses` と `modifies`

`uses` と `modifies` は、台本を動かさずに、コンパイルしたプログラムの一覧（[host の 13 章](../../host/13-source-map.md)）で確かめる。一覧にない呼び出し・書き込みを、**違反**として、その位置と一緒に返す。

## 2.1 `uses`

- 契約の直下の `uses` は、モジュールのすべてのラベルと `fn` の、コマンドの呼び出し（[host の 13.4](../../host/13-source-map.md#134-コマンドの呼び出しの一覧programcommand_calls)）を対象にする。 <!-- rule: contract-uses.module -->
- `label` の中の `uses` は、そのラベルの中の呼び出しと、そのラベルが呼ぶ `fn`（呼ぶ `fn` がさらに呼ぶ `fn` も、モジュールによらず）の中の呼び出し（[host の 13.6](../../host/13-source-map.md#136-ラベルfn-の呼び出しの一覧programunit_calls)）を対象にする。`call`・`jump`・`spawn` の先のラベルは含めない（そのラベルにも `label` を書く）。 <!-- rule: contract-uses.label -->
- インラインの `spawn { … }` とラベルに渡すブロックの中は、それを書いたラベルに含める。 <!-- rule: contract-uses.spawn-blocks -->
- 13.4 の一覧にない呼び出し（台本DSLの糖衣から展開された呼び出し・メソッドの形で書いた問い合わせ型の呼び出し）は、確かめない。 <!-- rule: contract-uses.sugar-calls -->

## 2.2 `modifies`

- 契約の直下の `modifies` は、モジュールのすべてのラベルの、モジュール変数（`save var`・`persistent var`）への書き込み（[host の 13.10](../../host/13-source-map.md#1310-モジュール変数への書き込みの一覧programvariable_writes)）を対象にする。`fn` はモジュール変数に書けない（[language の 3.3](../../language/03-items/03-module-variables.md)）。 <!-- rule: contract-modifies.module -->
- `label` の中の `modifies` は、そのラベルの中の書き込みを対象にする。 <!-- rule: contract-modifies.label -->
- `&mut` で渡したモジュール変数は、渡した所での書き込みとする（呼ばれた側が書かなくても）。 <!-- rule: contract-modifies.mut-ref -->
- 契約の直下と `label` の中の両方に書いたときは、両方の規則を確かめる。 <!-- rule: contract-modifies.both -->

