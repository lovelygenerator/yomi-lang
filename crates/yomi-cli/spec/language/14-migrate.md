# 14. セーブの移行（migrate）

台本を更新したあとも、古いセーブを読めるようにする仕組みを定める。値を失わない `struct`・`enum` の変更（既定値のあるフィールドの追加・バリアントの追加・順序の変更）は、ロードが値を合わせる（[host の 4.6](../host/04-save/06-load.md) の「型の形の合わせ方」）。それ以外の、変数の名前の変更、型の変更、値の意味の変更を、台本の外の宣言ではなく、**凍結したスキーマ**と、手で書く **`migrate`** で表す。ロードでの適用の順序と `LoadPolicy` は、[host の 4.6](../host/04-save/06-load.md) で定める。

## 14.1 全体像

- **スキーマの版**：パッケージ（`yomi.toml` の 1 つ。ルートのパッケージと、依存のパッケージのそれぞれ。[host の 6.23](../host/06-cli/23-dependencies.md)）ごとの連番（`u32`）。パッケージの現在の版は、そのパッケージの `migrations` モジュール（[14.4](14-migrate.md#144-migrations-モジュール)）の `migrate N` のうち最大の `N`（なければ 1）。セーブと永続データは、保存したときの各パッケージの版を持つ（[host の 4.3](../host/04-save/03-body.md)）。ライブラリを書く人は、自分の変数と型の移行を、自分のパッケージの `migrations` と凍結スキーマに書いて配る。 <!-- rule: migrate.schema-version -->
- **パッケージの範囲**：パッケージの `migrations` と凍結スキーマには、そのパッケージの変数・型・モジュールだけを書ける（ルートのパッケージでは、依存のパッケージのものでない名前。依存のパッケージでは、名前がパッケージの名前で始まるもの。`ui_kit::button::count`）。ルートのパッケージがライブラリのときは、凍結スキーマと、凍結のあとの変更の検査（[14.5](14-migrate.md#145-検査と警告)）は、名前がパッケージの名前で始まる変数だけを対象にする（依存のパッケージとして読まれるときと同じ範囲）。ほかのパッケージの名前を書くと、エラー（`migrate_foreign_package`。引数 `name`、`package` は名前のパッケージで、ルートのパッケージは `crate`。その文は検査しない）。ほかのパッケージの型と、ホストが登録した型で凍結スキーマにモジュールのないものの値は、今の形として扱う（ロードでは、依存されるパッケージを先に移行する。[host の 4.6](../host/04-save/06-load.md)）。 <!-- rule: migrate.package-scope -->
- **凍結スキーマ**（`schema/vN.schema.yomi`。[14.3](14-migrate.md#143-凍結スキーマ)）：リリースした版の、`save var`・`persistent var`・ホストが宣言した変数と、そこから到達できる `struct`・`enum` の宣言（フィールドの既定値を含む）。凍結のあとは変えない。 <!-- rule: migrate.frozen-schema -->
- **`migrations` モジュール**（`名前.migrations.yomi`。[14.4](14-migrate.md#144-migrations-モジュール)）：`min_save_version`（サポートの下限）と、版ごとの `migrate N { … }`（変数・型・フィールド・バリアントの `rename`・`convert`・`drop` と、`fn` とラベルの `rename`）。手で書く。 <!-- rule: migrate.module -->
- 版 `N-1` から版 `N` へ移すとき、旧い側は凍結スキーマ `vN-1`、新しい側は凍結スキーマ `vN`（`N` が最新の未リリースの版のときは、現在の台本）として、`migrate N` を型検査する。 <!-- rule: migrate.sides -->

## 14.2 版の名前空間と書き方

- 凍結スキーマの名前は、そのパッケージの版の名前空間 `vN` の下に置く（依存のパッケージ `ui_kit` の版 2 は `v2::ui_kit::button::count`）。`v2::game::favor`（変数）、`v2::game::Item`（型）、`v2::story::ch1::seen`（モジュールのパスと最後の名前を、どちらも `::` でつなぐ。最後の語が名前で、その前がモジュールのパス。[9.1](09-modules/01-modules.md)・[9.4](09-modules/04-paths.md)）。 <!-- rule: migrate.names.version-namespace -->
- 接頭辞のない名前は、現在の台本を指す。 <!-- rule: migrate.names.bare-is-current -->
- `vN::` の名前は、`migrations` モジュールの中でだけ書ける。ほかのモジュールで書くとエラー（`schema_name_outside_migrations`。引数 `name`）。 <!-- rule: migrate.names.only-in-migrations -->
- `migrate N` の中で書ける接頭辞は、旧い側の `v{N-1}::` と、新しい側の `v{N}::`（`N` が最新の未リリースの版のときは、接頭辞なし）だけである。 <!-- rule: migrate.names.allowed-prefixes -->

## 14.3 凍結スキーマ

```ebnf
schema_file   = schema_header { schema_module } ;
schema_header = "schema" int_literal "hash" string_literal ;
schema_module = "module" module_path "{" { schema_item } "}" ;
module_path   = identifier { "::" identifier } ;
schema_item   = struct_decl | enum_decl | schema_var ;
schema_var    = ( "save" | "persistent" ) "var" identifier ":" type ;
```

```
schema 2 hash "0123456789abcdef"

module game {
    struct Item { id: str, count: int, rarity: int = 0 }
    enum Mood { Happy, Sad(int) }
    save var bag: list<game::Item>
    save var favor: int
}
module story::ch1 {
    persistent var seen_intro: bool
}
module ui {
    persistent var text_speed: int
}
```

- **置き場所**：コンパイルの入力の、ルートの `schema/` ディレクトリの下の `vN.schema.yomi`（`N` は 1 以上の整数。先頭に 0 を付けない。旧い名前の `vN.yomi` はエラー。[9.2](09-modules/02-file-kinds.md)）。`schema` は、モジュールの名前（パスの最初の語）に使えない（`invalid_module_name`）。ホストは、ほかのモジュールと同じように、これらのファイルを渡す。VM は、凍結スキーマを実行しない。 <!-- rule: frozen-schema.location -->
- **ファイル名と版**：ヘッダの `integer` は、ファイル名の `N` と同じでなければならない。違う、ヘッダが先頭の行にない、`schema/` の下のファイル名が `vN.schema.yomi`（か `vN.yomi`）の形でない、`.schema.yomi` のファイルが `schema/` の直下にない、のいずれも、エラー（`invalid_schema_file`。引数 `path`）。同じ版のファイルが 2 つ（新旧の名前）あるときも、同じ。 <!-- rule: frozen-schema.file-name -->
- **内容**：`module` のブロックが、台本のモジュールを、パスのまま再現する。変数の宣言には、初期値を書かない。型の名前は、常に `モジュール名::型名`（`struct`・`enum` を含むモジュールの名前を付ける）で書く。ホストが登録した型（[host の 2.5](../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）は、パッケージ名のモジュールのブロックに、`struct`・`enum` の宣言として再現する。ホストが宣言した変数（[host の 2.7](../host/02-registry.md#27-変数の宣言)）も、パッケージ名のモジュールのブロックに、`save var`（`Kind::Save`）・`persistent var`（`Kind::Persistent`）として再現する。 <!-- rule: frozen-schema.contents -->
- **フィールドの既定値**：既定値のあるフィールド（[3.4](03-items/04-structs-enums.md)。ホストの型は [host の 2.5](../host/02-registry.md#25-rust-の型と-yomi-の型の対応) の `default`）は、`名前: 型 = 値` と、求めた値をリテラルで書く（`${}` ではなく、台本に書くときの形。`struct`・`enum` の値は、型の名前を付けたリテラル）。移行の途中の版で値を合わせるときに使う（[host の 4.6](../host/04-save/06-load.md)）。ホストの型の旧い名前（`alias`）は書かない（ロードは、今の登録表の旧い名前を使う）。 <!-- rule: frozen-schema.field-defaults -->
- **並び**（`yomi schema freeze` が出力する並び）：モジュールは、パスの昇順（コードポイントの順）。各モジュールの中は、`struct`・`enum` を名前の昇順、そのあとに変数を名前の昇順。字下げは 4 つの半角スペース。行は LF で終える。 <!-- rule: frozen-schema.order -->
- **ハッシュ**：ヘッダの `hash` は、ヘッダの行（改行を含む）を除いた残り全体の、FNV-1a 64 ビット（[host の 4.4](../host/04-save/04-position.md) と同じ初期値・乗数。バイトは UTF-8、改行は LF にそろえてから混ぜる）を、小文字の 16 桁の 16 進数にしたもの（[host の 4.4](../host/04-save/04-position.md) の「部分のあとの `0xFF`」は混ぜない）。`yomi check` が、ファイルの内容から計算した値と比べる。違えば、エラー（`schema_hash_mismatch`。引数 `version`）。 <!-- rule: frozen-schema.hash -->
- **パッケージと同じ名前の型**：モジュールの型とパッケージの型の名前が同じとき（[9.3](09-modules/03-use.md)）、モジュールの型は `module crate::gfx { struct Shape { … } }` に、`crate::gfx::Shape` の名前で入る。`migrations` モジュールでも、`v1::crate::gfx::Shape`・`crate::gfx::Shape` と書く。`module gfx { … }` には、パッケージの型と、名前の重ならないモジュールの型・モジュールの変数が入り、どちらも `v1::gfx::Bag`・`gfx::Bag` と書く。パッケージに同じ名前の型ができる前に凍結したスキーマの `gfx::Shape` は、同じ名前の型が `module crate::gfx` になく、形がパッケージの型だけと同じでなければ、モジュールの型として読む。 <!-- rule: frozen-schema.same-name-as-package -->
- 凍結スキーマの `module パス { … }` は、`vパス` ではなく `vN::パス` のモジュールとして扱う（[14.2](14-migrate.md#142-版の名前空間と書き方) の名前）。中の名前は、同じファイルの中だけで解決する。宣言の文法と型の規則は、台本と同じ（[4.1](04-types/01-overview.md)・[3.4](03-items/04-structs-enums.md)）。 <!-- rule: frozen-schema.module-path -->
- 凍結スキーマは、`yomi schema freeze` が作る。手で直さない（直すと、ハッシュが合わない）。 <!-- rule: frozen-schema.not-hand-edited -->

## 14.4 `migrations` モジュール

- 探すディレクトリの直下の `名前.migrations.yomi`（名前は自由。旧い名前の `migrations.yomi` はエラー。[9.2](09-modules/02-file-kinds.md)）。プロジェクトに、1 つだけ置ける。2 つ以上あると、エラー（`duplicate_migrations`。引数 `path` は 2 つめのファイル）。サブディレクトリに置くと、エラー（`misplaced_migrations`。引数 `path`）。どのファイル名でも、診断の位置のモジュール名は `migrations` である。ホストは、台本のモジュールとは別に、コンパイルの設定で渡す（[14.6](14-migrate.md#146-ホストrustへの渡し方)）。台本からの `use` は要らない。 <!-- rule: migrate.file.location -->
- `migrations`、および `v` に数字が続く名前（`v2` など）は、台本のモジュールの名前（パスの最初の語）に使えない（`invalid_module_name`）。 <!-- rule: migrate.file.reserved-names -->
- このモジュールには、ラベル・変数・型・コマンドを書けない（`unexpected_token`）。書けるのは、次のものだけである。 <!-- rule: migrate.file.no-other-items -->

```ebnf
migrations_file = [ min_decl ] { migrate_block } ;
min_decl        = "min_save_version" int_literal ;
migrate_block   = "migrate" int_literal "{" { migrate_stmt } "}" ;
migrate_stmt      = rename_stmt | convert_type_stmt | convert_stmt | drop_stmt ;
rename_stmt       = "rename" ( ( "fn" | "label" ) var_ref "->" var_ref | member_ref "->" member_ref ) ;
convert_stmt      = "convert" var_ref ":" type "->" [ var_ref ":" ] type "=" lambda ;
convert_type_stmt = "convert" "type" type "->" type "=" lambda ;
drop_stmt         = "drop" member_ref ;
member_ref        = var_ref [ "." identifier ] ;   (* `.名前` はフィールド。最後の語の前が enum ならバリアント *)
var_ref           = [ version_prefix ] [ module_path "::" ] identifier ;   (* module_path は `::` 区切り *)
version_prefix  = "v" digit { digit } "::" ;
```

- `migrate`・`rename`・`convert`・`drop`・`min_save_version` は、このモジュールの中だけで意味を持つ語である。ほかのモジュールの識別子には、何の制限もない。 <!-- rule: migrate.stmt.only-here -->
- 文は、行で区切る。`convert` は、ラムダ式の終わりまでが 1 文である。`=` のあとがラムダ式でなければ、構文エラーである（`unexpected_token`）。 <!-- rule: migrate.stmt.lines -->

```
min_save_version 2

migrate 3 {
    rename v2::game::favor -> game::affection
    convert v2::game::hp: int -> float = |v| to_float(v)
    convert v2::game::score: int -> game::score: int = |v| v * 10
    drop v2::game::old_flag
    drop v2::game::Item.legacy_id
    rename v2::game::Item.hp -> game::Item.health
    rename v2::game::Mood::Sad -> game::Mood::Blue
    convert type v2::game::Quest -> game::Quest =
        |q| game::Quest { id: q.id, state: if q.done { game::QuestState::Done } else { game::QuestState::Open } }
    rename v2::ui::speed -> ui::text_speed
    rename fn v2::game::heal -> game::recover
    rename label v2::game::town -> game::village
}
```

### 文の意味

- `rename 旧 -> 新`：変数の名前（モジュールの移動を含む）を変える。値と型は変えない。旧い変数と新しい変数の型は、同じでなければならない。種類（`save var` か `persistent var` か）も同じでなければならない。 <!-- rule: migrate.rename -->
- `rename fn 旧 -> 新`・`rename label 旧 -> 新`：`fn`・ラベルの名前（モジュールの移動を含む）を変える。関数の値（[6.4](06-expressions/04-lambdas.md)）・ラベルの値（[10.6](10-labels.md#106-ラベルの値)）と、止まっている位置は、セーブに名前で入るので、名前を変えたら書く。
  - `rename fn` は、セーブと永続データの中のどこにある関数の値（変数・ローカル変数・ほかの流れ・チャネルの中と、入れ子の中）でも、名前を変える。その `fn` の中に書いたラムダ式の値も続く。`impl` とトレイトの `impl` のメソッドは、`game::Pen::hit` と書く。 <!-- rule: migrate.rename-fn -->
  - `rename label` は、ラベルの値に加えて、止まっている位置（現在のラベル・コールスタック・ほかの流れ）と、`visited`・`seen`・選択肢の `once`・履歴の記録の名前も変える。 <!-- rule: migrate.rename-label -->
  - 旧い名前は、凍結スキーマに `fn` とラベルの名前がないので、接頭辞だけを確かめる。新しい名前は、後の版の `rename` をたどって最後に行き着く名前が、現在の台本になければエラー（`fn` は `unknown_function`、ラベルは `unknown_label`。引数 `name`、近い名前があれば `suggestions`）。使わなくなって消した名前の文は、消してよい。 <!-- rule: migrate.rename-fn.old-name -->
  - 引数と戻り値の型は、変えられない。型が違う `fn`・ラベルを指すことになった値と位置は、名前を変えていないときと同じに扱う（[host の 4.6](../host/04-save/06-load.md) の「変数の互換」、[4.4](../host/04-save/04-position.md)）。 <!-- rule: migrate.rename-fn.same-signature -->
- `convert 旧: 旧型 -> 新: 新型 = ラムダ式`：値を変換する。名前が同じ（同じモジュールの同じ名前）なら、`新:` を省略できる。名前を変えながら変換するときも、この文 1 つで書く（`rename` と併用しない）。 <!-- rule: migrate.convert -->
- `drop 旧`：変数を捨てる。 <!-- rule: migrate.drop -->
- ホストが宣言した変数（[host の 2.7](../host/02-registry.md#27-変数の宣言)）は、`パッケージ名::変数名`（旧い側は `v{N-1}::パッケージ名::変数名`）で書き、台本の変数と同じに扱う。 <!-- rule: migrate.host-variables -->
- `drop 旧型.フィールド`：旧い型のフィールドの値を捨てる（型の形を合わせるとき、そのフィールドを合わせられないものとしない。[host の 4.6](../host/04-save/06-load.md)）。新しい側の型に同じ名前のフィールドがあれば、そのフィールドは既定値で埋める（既定値がなければ、エラー `missing_field_default`。引数 `name`）。 <!-- rule: migrate.drop-field -->
- `rename 旧型.フィールド -> 新型.フィールド`：フィールドの名前を変える。型は同じでなければならない（違えば `rename_type_mismatch`）。`rename 旧型::バリアント -> 新型::バリアント` は、バリアントの名前を変える（引数の個数と型は同じでなければならない。違えば `rename_type_mismatch`）。どちらも、旧型と新型は、名前を合わせたあとの同じ型（下の `convert type` を書いていない型）でなければならない。 <!-- rule: migrate.rename-field -->
- `convert type 旧型 -> 新型 = ラムダ式`：旧い型の値を、新しい型の値に変える。値がどこに現れても（変数の値の中・入れ子・ローカル変数・コールスタックのフレーム）変換する。型の名前を変えてもよい（`v2::game::Item -> game::Gear`）。変数の `convert`・`drop` を書いた変数の中の値は、変数の文が扱うので、型の文は適用しない。
  - ラムダ式の引数の型は旧型、戻り値の型は新型である（変換の式の規則は、下の「変換の式」と同じ）。引数の値の中のほかの型の値も、旧い版の型のまま受け取る（ほかの型の `convert type` は、適用する前の値）。戻り値の中の値は、新しい版の型で作る。 <!-- rule: migrate.convert-type.lambda -->
  - 型引数を持つ型は、型引数を書いた型（`v2::store::Table<int>`）だけを書ける。型引数のない型名だけを書くと、エラー（`convert_type_needs_args`。引数 `name`）。型引数を持つ型の変換は、型の分かる値（変数・ローカル変数・コールスタックのフレーム・ほかの流れのローカル変数・チャネルに入っている値）に適用する。停止点の引数・履歴・流れの結果の値は、型を持たないので変換しない（停止点の引数は、今の台本の引数の型と合わなければ、流れを始め直すか取り消す。[host の 4.6](../host/04-save/06-load.md)）。 <!-- rule: migrate.convert-type.generic -->
  - ローカル変数などの値の変換が実行時エラーになったときは、その値を持つローカル変数の型が合わなくなったものとして、位置をラベルの先頭へ戻す。 <!-- rule: migrate.convert-type.runtime-error -->
  - 自分自身を（入れ子で）含む型は、書けない（`convert_type_recursive`。引数 `name`）。 <!-- rule: migrate.convert-type.recursive -->
  - `convert type` を書いた型には、フィールド・バリアントの `rename`・`drop` を書けない（`duplicate_migrate_target`）。 <!-- rule: migrate.convert-type.exclusive -->
- 変数の `rename`・`convert` の型の検査（`rename_type_mismatch`・`migrate_type_mismatch`）では、`convert type` を書いた旧型を新型と、`rename` したフィールド・バリアントを新しい名前と、`drop` したフィールドをないものと、値を合わせられる変更（[host の 4.6](../host/04-save/06-load.md)）をした型を新しい型と、同じものとして比べる。 <!-- rule: migrate.type-check -->
- 1 つの `migrate N` の中の文は、旧い側の値を基準に、互いに独立して扱う（書く順序で結果は変わらない）。同じ旧い変数・`fn`・ラベルを 2 回扱う、同じ新しい変数・`fn`・ラベルを 2 回作る、はエラー（`duplicate_migrate_target`。引数 `name`）。 <!-- rule: migrate.independent -->
- 変数の名前は、モジュールのパスを付けて書く（`main::hp`）。モジュールのパスのない名前、接頭辞が合わない名前（旧い側で `v{N-1}::` がない、新しい側が凍結スキーマ `vN` のときに `vN::` がない、など）は、その側のスキーマにない名前として扱う。 <!-- rule: migrate.variable-paths -->
- 旧い名前（変数・型・フィールド・バリアント）は、`v{N-1}` の凍結スキーマになければならない。なければ、エラー（`unknown_schema_name`。引数 `name`、`version`。近い名前があれば `suggestions`）。新しい名前も、新しい側のスキーマになければならない。 <!-- rule: migrate.old-names -->
- `convert` に書く型は、スキーマの型と同じでなければならない（旧型は旧い側、新型は新しい側）。違えば、エラー（`migrate_type_mismatch`。引数 `name`、`expected`、`found`）。`rename` の旧い変数と新しい変数の型が違うときは、`rename_type_mismatch`（引数は同じ）。種類が違うときは、エラー（`migrate_kind_mismatch`。引数 `name`）。 <!-- rule: migrate.convert.schema-types -->
- 型は、`int`・`float`・`bool`・`str`・`Option`・`list`・`map`・`struct`・`enum`・タプル（入れ子を含む）を扱える。タプルの値は、`convert` のラムダ式で `(a, b)` と作り、`.0` か分解で読む。 <!-- rule: migrate.types -->

### 変換の式

- `convert` の式は、**ラムダ式**で、引数を 1 つ（旧い値）取り、新しい型の値を返す。引数の型は、旧型のとおりで、書かなくてよい。 <!-- rule: migrate.lambda.form -->
- 本体の名前は、新しい側のスキーマの型を指す。旧い型の名前を書くときは、`v{N-1}::` を付ける。 <!-- rule: migrate.lambda.names -->
- 使えるのは、引数、リテラル、演算、組み込みのメソッド（`list`・`map` の高階メソッドを含む）、`struct`・`enum` の構築、ラムダ式である。 <!-- rule: migrate.lambda.allowed -->
- 台本の `fn`・モジュール変数・ホストが宣言した変数・ホストのコマンド・乱数・`visited`・停止するものは、使えない（`migrate_impure_expr`。引数 `what` は `fn`・`variable`・`host_variable`・`command`・`random`・`visited`）。移行の結果が、台本の後の変更や、そのときの実行の状態に左右されないようにするためである。共通の変換は、`migrate` ごとにラムダ式を書く。 <!-- rule: migrate.lambda.not-allowed -->
- 実行時エラー（0 による割り算・整数の桁あふれなど）は、ロードの失敗または初期値への補い（[host の 4.6](../host/04-save/06-load.md)）になる。 <!-- rule: migrate.lambda.runtime-error -->

```
migrate 4 {
    convert v3::game::bag: list<v3::game::Item> -> list<game::Item> =
        |items| items.map(|it| game::Item { id: it.id, count: it.count, rarity: 0 })
}
```

### 版の規則

- `migrate N` の `N` は、2 以上の整数。重なると、エラー（`duplicate_migrate`。引数 `version`）。1 以下は、エラー（`invalid_migrate_version`。引数 `version`）。書く順序は問わない。 <!-- rule: migrate.version.number -->
- `min_save_version N`：サポートする最も古い版。モジュールの先頭（コメントを除く）に、1 回だけ書ける。書かなければ 1。`N` は、1 以上、台本の現在の版以下でなければならない（`invalid_min_save_version`。引数 `version`）。保存した版が `N` より古いセーブは、ロードできない（[host の 4.6](../host/04-save/06-load.md)）。 <!-- rule: migrate.version.min-save-version -->
- 版 `K`（`min_save_version` ≦ `K` ≦ 台本の現在の版）の凍結スキーマ `schema/vK.schema.yomi` が欠けるときは、最新の版を除いて、エラー（`missing_frozen_schema`。引数 `version`）。最新の版（台本の現在の版）の凍結スキーマは、リリースのときに作るので、なくてよい。 <!-- rule: migrate.version.schema-required -->
- `migrate K`（`min_save_version` < `K` ≦ 台本の現在の版）が欠けるときは、エラー（`missing_migrate`。引数 `version`）。変更のない版も、空のブロック（`migrate 5 {}`）を書く。台本の現在の版より大きい凍結スキーマ `vK.schema.yomi` があるときも、同じ。 <!-- rule: migrate.version.migrate-required -->
- `min_save_version` より古い版の凍結スキーマと `migrate` は、削除してよい。 <!-- rule: migrate.version.old-removable -->

## 14.5 検査と警告

- 次の場合に、警告を出す。
  - 版 `N-1` から版 `N` の間で、型が変わった変数があるのに、`migrate N` が、その変数も、変わった型も扱っていない（`unhandled_type_change`。引数 `name`、`version`）。値を合わせられる変更（[host の 4.6](../host/04-save/06-load.md)）だけの型は、変わった型に数えない。フィールドを消した型は、`drop 型.フィールド` を書けば扱ったことになる。`Strict` では、この変数を含むセーブを読めない。 <!-- rule: migrate.warn.type-changed -->
  - 最新の凍結スキーマと、現在の台本のスキーマに差があるのに、それより新しい `migrate` がない（`schema_changed_since_freeze`。引数 `version`）。診断の位置は、最新の凍結スキーマのファイルの 1 行目である。 <!-- rule: migrate.warn.schema-drift -->
- 追加された変数・消えた変数は、`migrate` がなくても、警告にならない（追加は初期値になり、消えたものは捨てる。[host の 4.6](../host/04-save/06-load.md)）。ホストが宣言した変数も同じ。 <!-- rule: migrate.warn.added-removed -->

## 14.6 ホスト（Rust）への渡し方

移行のファイルと凍結スキーマは、モジュールと同じく、`compile` に渡すソースの並び（`Source`）に入れる。種類は `SourceKind::Migrations`・`SourceKind::Schema`、名前は探すディレクトリからの相対パス（区切りは `/`）である（[host の 1.1a](../host/01-execution/01-basic.md#11a-コンパイル)。`Source::from_path` は、ファイル名からこの種類とパスを決める）。

- 依存のパッケージの移行のファイルと凍結スキーマは、名前の前にパッケージの名前と `::` を付ける（`ui_kit::save.migrations.yomi`・`ui_kit::schema/v2.schema.yomi`）。パッケージは、`CompileOptions::package` で渡したもの（渡していない名前の前置きは、ルートのパッケージのパスとして読む）。ルートのパッケージがライブラリのときは、`CompileOptions::root_package` で渡し、前置きなしで渡す。診断の位置のモジュール名は、`ui_kit::migrations`・`ui_kit::schema/v2`。 <!-- rule: migrate.deps.prefix -->
- 移行のファイル：名前は `save.migrations.yomi` の形。`/` を含むと `misplaced_migrations`、2 つめのファイルは `duplicate_migrations`、ファイル名が `migrations.yomi` ならエラー `legacy_migration_file`。なければ、`migrate` のないプロジェクト。 <!-- rule: migrate.deps.file-name -->
- 凍結スキーマ：名前は `schema/v2.schema.yomi` の形（旧い名前の `schema/v2.yomi` は、エラー `legacy_migration_file`）。いくつでも渡せる。ファイル名の `vN` から版 `N` を読み、ヘッダの版と合わなければ、`invalid_schema_file`（[14.3](14-migrate.md#143-凍結スキーマ)）。 <!-- rule: migrate.deps.schema-name -->
- 診断の位置のモジュール名は、`migrations` と、凍結スキーマの `path`（`.schema.yomi`・`.yomi` を除く。`schema/v2`）。 <!-- rule: migrate.deps.diag-module -->
- `Program::schema_version() -> u32`、`Program::min_save_version() -> u32`：ルートのパッケージの現在の版と、サポートの下限（[host の 4.3](../host/04-save/03-body.md)・[4.6](../host/04-save/06-load.md)）。`Program::package_schema_versions() -> Vec<(String, u32)>`：ほかのパッケージの名前と現在の版（移行の順）。 <!-- rule: migrate.deps.program-api -->
- `yomi` の CLI は、探すディレクトリの移行のファイルと凍結スキーマを、ほかのファイルと一緒にソースの並びに入れる（[language の 9.2](09-modules/02-file-kinds.md)）。依存のパッケージのものも、名前に前置きを付けて入れる（[host の 6.23](../host/06-cli/23-dependencies.md)）。`yomi schema freeze` などの凍結は、ルートのパッケージの変数と型だけを書く。 <!-- rule: migrate.deps.cli -->

## 14.7 診断のコード

| コード | 引数 | 重大度 | 意味 |
| --- | --- | --- | --- |
| `schema_name_outside_migrations` | `name` | エラー | `migrations` モジュールの外で、`vN::` の名前を書いた |
| `invalid_schema_file` | `path` | エラー | 凍結スキーマのファイル名・ヘッダが正しくない |
| `schema_hash_mismatch` | `version` | エラー | 凍結スキーマの内容が、記録したハッシュと合わない |
| `duplicate_migrate` | `version` | エラー | 同じ版の `migrate` が複数ある |
| `duplicate_migrations` | `path` | エラー | 移行のファイルが 2 つ以上ある |
| `misplaced_migrations` | `path` | エラー | 移行のファイルが、探すディレクトリの直下にない |
| `legacy_migration_file` | `path` | エラー | 旧い名前（`migrations.yomi`・`schema/vN.yomi`）のファイル |
| `invalid_migrate_version` | `version` | エラー | `migrate` の版が 2 未満 |
| `invalid_min_save_version` | `version` | エラー | `min_save_version` が正しくない（範囲外・2 回目・先頭でない） |
| `unknown_schema_name` | `name`、`version` | エラー | 旧い側（または新しい側）のスキーマにない名前（変数・型・フィールド・バリアント） |
| `migrate_kind_mismatch` | `name` | エラー | `rename` で、`save var` と `persistent var` をまたいだ |
| `migrate_type_mismatch` | `name`、`expected`、`found` | エラー | `convert` に書いた型が、スキーマの型と違う |
| `rename_type_mismatch` | `name`、`expected`、`found` | エラー | `rename` の旧い変数と新しい変数の型が違う |
| `unknown_function`・`unknown_label` | `name` | エラー | `rename fn`・`rename label` で最後に行き着く名前が、台本にない |
| `duplicate_migrate_target` | `name` | エラー | 同じ変数・型・フィールド・バリアント・`fn`・ラベルを、1 つの `migrate` の中で 2 回扱った |
| `missing_field_default` | `name` | エラー | `drop 型.フィールド` の新しい側の同じ名前のフィールドに、既定値がない |
| `convert_type_needs_args` | `name` | エラー | `convert type` に、型引数を持つ型を、型引数なしで書いた |
| `convert_type_recursive` | `name` | エラー | `convert type` に、自分自身を含む型を書いた |
| `migrate_impure_expr` | `what` | エラー | 変換の式に、使えないもの（`fn`・変数・ホストの変数・コマンド・乱数・`visited`）を書いた |
| `missing_frozen_schema` | `version` | エラー | 必要な版の凍結スキーマがない |
| `missing_migrate` | `version` | エラー | 必要な版の `migrate` がない |
| `migrate_foreign_package` | `name`、`package` | エラー | パッケージの移行・凍結スキーマに、ほかのパッケージの名前を書いた（[14.1](14-migrate.md#141-全体像)） |
| `unhandled_type_change` | `name`、`version` | 警告 | 型が変わった変数を、`migrate` が扱っていない（値を合わせられる変更を除く） |
| `schema_changed_since_freeze` | `version` | 警告 | 凍結したあとにスキーマが変わったが、`migrate` がない |

- 変換の式の型が合わないときは、型の不一致の診断（[13.3](13-diagnostics/03-type-check.md)）である（引数は、期待した型と見つかった型）。 <!-- rule: migrate.diag.type-mismatch -->
- 凍結スキーマの文法の誤りは、`unexpected_token` などの、一般の構文の診断である。 <!-- rule: migrate.diag.schema-syntax -->
