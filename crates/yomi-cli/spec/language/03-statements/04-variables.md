## 3.4 変数の宣言

```ebnf
save_decl       = "save" "var" identifier ":" type "=" expression ;
persistent_decl = "persistent" "var" identifier ":" type "=" expression ;
```

- ホストが宣言した変数も、同じ種類（セーブ・永続）を持つ（host/02-registry.md の 2.7）。
- `save var` と `persistent var` は、モジュールの最上位にだけ書ける。型注釈と初期値が必須。初期値は、定数式（下の「定数」）である（`not_constant`）。ラベルの中に書くと、エラー（`declaration_not_allowed`）。
- `save var` の値は、セーブに入り、ロールバックで元に戻る。`persistent var` の値は、**永続データ**に入り（host/04-save/ の 4.5）、セーブには入らず、ロールバックでも元に戻らない。台本からは、どちらも同じように読み書きできる（モジュールの外からは、`モジュール名::変数名`）。
- `save var` と `persistent var` は、同じ名前の表に入る。同じモジュールの中で、同じ名前を二度宣言するとエラー（`duplicate_name`。種類が違っても同じ）。ラベルの名前・`let` の名前とも、重ならない。
- **同名の宣言**：`let` で宣言する名前が、見えている `let` の変数・モジュール変数（`save var`）と同じときは、エラー（`duplicate_name`）。ラベルの名前と同じでも、エラーにしない。
- ラベルの中の `let` は、ローカル変数である。`jump` で破棄される（4 章）。

### 定数（const）

```ebnf
const_decl = "const" identifier [ ":" type ] "=" expression ;   (* 定数式 *)
```

```
const MAX_HP = 100
const HALF = MAX_HP / 2
const ORIGIN = Point { x: 0.0, y: 0.0 }
const NAMES: list<str> = ["a", "b"]
```

- `const` は、モジュールの最上位にだけ書ける（ラベル・`fn` の中は `declaration_not_allowed`）。値は、コンパイルのときに 1 度だけ計算する。セーブには入らない（台本を書き換えて値が変われば、ロードのあとは新しい値になる）。
- 右辺は**定数式**：リテラル、ほかの `const`（同じモジュールは名前、ほかのモジュールは `モジュール名::名前`）、単項・二項の演算子（組み込みの型どうしの演算だけ。演算子のトレイトの実装や `impl Ord` の `cmp` を使う演算は `not_constant`。3.10）、文字列の `${}`（中も定数式）、`list`・`map`・`struct`・`enum`・`Some`・`None`・`Ok`・`Err` の組み立て、式の `if`（3.2。条件と値は定数式で、値のブロックには式だけを書ける。`if let` は書けない。選ばれなかった分岐は、型を確かめるためだけに評価し、その実行時のエラーは報告しない）。変数・`fn`・コマンド・組み込み関数・ラムダ式・メソッドは書けない（`not_constant`）。
- 計算が実行時エラーになるとき（0 での割り算・桁あふれ・値の大きさの上限など）は、コンパイルエラー（`const_eval_failed`。引数 `error` は、実行時エラーのコード。6.6）。`const` どうしが循環するときは、`const_cycle`（引数 `names` は、循環する名前の並び）。
- 型注釈は省ける（右辺から決める）。空の `[]`・`map {}`・`None` などで決まらないときは、`cannot_infer_type`。注釈を書けば、`float` が求められる位置の整数リテラルの規則（3.1）に従う。関数の型を含む型は持てない（`type_mismatch`）。
- `const` は、式の中のどこでも、引数の既定値（3.5）、`save var`・`persistent var` の初期値に使える。`struct` の値の `const` は、式の中で `名前.フィールド` と書いてフィールドを読める（定数式の中では読めない）。代入・更新はできない（`assign_to_const`。引数 `name`）。パターンには書けない。
- 名前は、同じモジュールの変数・ラベル・`fn`・型などと、同じ表に入る（`duplicate_name`）。
