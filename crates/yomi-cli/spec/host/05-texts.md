# 5. 本文の差し替え（多言語化）

複数形・性による変化は、v0 では持たない（[5.9](#59-複数形)）。

この章は、台本の本文（素の行・引用行・選択肢の文）と、identity の表示名・入力の促しを、言語ごとの訳文に差し替える約束を定める。差し替えは、キーを使って、コアが行う。

## 5.1 基本の形

- **補足**：本文は、台本に**原文**として書く。訳文は、ホストが、言語ごとの**差し替え表**（`TextTable`）として渡す。
- VM は、糖衣を停止型コマンドに展開するとき（[台本DSL の 2.1](../dsl/script/02-sugar.md#21-展開の原則)）、本文のキーが表にあれば、訳文に差し替えて、コマンドへ渡す。表になければ、原文をそのまま渡す。 <!-- rule: texts.replace-on-expand -->
- 差し替えの対象は、素の行・引用行の本文と、選択肢の文に、[5.2a](#52a-identity-の表示名とコマンドの訳せる引数) の 2 つ（引用行の identity の表示名と、登録表で「訳せる」と印を付けた `@` のコマンドの引数。入力の促しなど）を加えたものである。それ以外の `@` のコマンドの引数（`@flow::wait` など）と、データ中の文字列リテラルは、対象にしない。選択肢の文を式で書いたもの（[language の 11.1](../language/11-stops-fibers/01-choice.md)。コア言語のファイルの書き方と、台本DSLのファイルで `"…"` 1 つではない式）も、対象にしない。ホストが登録表で束縛した糖衣のコマンドの引数の形（本文は `str`、選択肢は `list<str>`）は、変わらない。 <!-- rule: texts.targets -->
- 言語の選択は、ホストが決める。コアは、言語を知らない。セーブには、言語を含めない。表を設定しても、位置・変数・ハッシュ・通過済みの停止点（`seen`）・ロールバック・履歴は変わらない。 <!-- rule: texts.host-picks-language -->
- 停止点の履歴は、原文と評価済みの値を持ち、表示のとき、今の言語で引く（[4.3](04-save/03-body.md)、[5.6](#56-履歴を今の言語で引く)）。 <!-- rule: texts.history-keeps-source -->

## 5.2 キー

- キーは、本文の行の安定 ID から作る：`モジュール名::ラベル名#id`（[host/04-save/](04-save/README.md) の通過済みの停止点と同じ形）。選択肢の文は、選択肢の `#id` から作る（同じラベルの中の ID は、素の行・引用行・選択肢で重ならない。[台本DSL の 1.4](../dsl/script/01-lines.md#14-安定-id)）。 <!-- rule: texts-key.from-stable-id -->
- 安定 ID のない本文の行は、**導出キー**で差し替える：`モジュール名::ラベル名@ハッシュ`。ハッシュは、その行の `hash`（[4.4](04-save/04-position.md)）を、16 桁の小文字の 16 進で書いたもの。同じラベルの中で `hash` が同じ行が複数あるときは、2 つ目以降に `~2`・`~3`（書かれた順）を付ける。選択肢の文は、選択肢ごとの本文のハッシュで同じように作る（選択肢の ID があれば、明示のキーのほうが先）。 <!-- rule: texts-key.derived -->
- 表を引くときは、明示のキー（`#id`）、なければ導出キーの順に探す。安定 ID を書いた行は、導出キーでも引ける（表に導出キーしかなくても、差し替わる）。 <!-- rule: texts-key.lookup-order -->
- 導出キーは、本文を直すと変わる。直した行の訳は、表の側から見ると、台本にないキー（余った訳）と、表にないキー（足りない訳）に分かれる（[5.4](#54-表の検査)）。キーを付け替えるのは、翻訳のツールの仕事で、この章は定めない。直しても訳を追従させたい行には、`#id` を書く。 <!-- rule: texts-key.derived-changes -->
- ホストは、コンパイルの設定 `require_text_ids` で、ID のない本文の行を、コンパイルエラーにできる（[5.5](#55-id-の必須化)）。ID を必須にしない（既定）ときは、導出キーで差し替える。 <!-- rule: texts-key.require-ids -->
- 台本の更新で、明示した ID は変わらないので、訳文が追従する。identity の表示名は、宣言の名前（`案内人`）で追従する。本文の内容が変わっても、同じ ID の訳文が使われる（訳文の更新は、翻訳のツールの仕事。[5.4](#54-表の検査) の `stale` で、直した原文を見つけられる）。 <!-- rule: texts-key.stable-across-edits -->

### 訳したときの原文の指紋

- 表の項目は、訳文のほかに、訳したときの**原文の指紋**（`u64`）を持てる。原文の指紋は、その行の本文（選択肢の文は、その選択肢の本文）を、文字（エスケープを外したもの）の並びにして、`${式}` を U+0001 の 1 文字に置き換えた文字列から、`hash` と同じ FNV-1a の規則で、その文字列だけを 1 つの部分として作った値（`TextTable::source_hash(文字列)`）。選択肢の導出キーのハッシュも、この値である。 <!-- rule: texts-stale.fingerprint -->
- 指紋は、`TextTable::insert_with_source(キー, 訳文, 指紋)` で入れ、`source(キー)` で読む（`insert` で入れた項目は、指紋を持たない）。差し替えには使わない（訳文は、指紋が合わなくても使う）。検査（[5.4](#54-表の検査)）が、直した原文を見つけるのに使う。 <!-- rule: texts-stale.insert-with-source -->

## 5.2a identity の表示名と、コマンドの訳せる引数

### identity の表示名

- 引用行の identity（`案内人「…」`）の表示名（`identity 案内人 = "リオン"` の `"リオン"`）は、差し替え表で訳せる。キーは `identity:モジュール名::名前`（`identity:chara::案内人`）。宣言したモジュールの名前で決まる（`use` 先の identity も同じ）。行のキー（`モジュール::ラベル#id`）には `#` があるので、重ならない。 <!-- rule: texts-identity.display-name -->
- 引用行の停止の知らせの `identity`（`Option<Identity>`）の `name` だけが、訳文になる（`id` は変わらない）。引用行に安定 ID がなくても、表示名は訳せる。 <!-- rule: texts-identity.yield-name -->
- 訳文は、文字列そのもの（`「」` は付けない）。`${n}` は使えない（原文に `${式}` がないので、`bad_number`）。 <!-- rule: texts-identity.value-shape -->
- 引用行の `Identity` 以外は、訳せない。式の中の `案内人.name`・`${案内人.name}`、変数・引数・戻り値に入れた `Identity`、`@` のコマンドへ渡す `Identity` は、原文の表示名のままである（言語はセーブに含めないので、変数の値は変えない）。 <!-- rule: texts-identity.only-quote -->

### コマンドの訳せる引数（入力の促しなど）

- ホストは、停止型コマンドの `str` の引数を 1 つ、「訳せる」と登録できる（[2.2](02-registry.md#22-コマンドの名前)。`PackageReg::text_param`・`Registry::text_param`）。組み込みの `input` パッケージは、`input::text`・`input::integer`・`input::confirm` の `prompt`（0 番目）を、訳せるようにしている。 <!-- rule: texts-param.mark -->
- 台本が、その引数を**文字列リテラル**で書いたときだけ、差し替えの対象になる。キーは、本文の行と同じ形で、行に安定 ID があれば `モジュール::ラベル#id`（同じラベルの中の ID は、すべての行で重ならない）、なければ導出キー（[5.2](#52-キー)）。 <!-- rule: texts-param.literal-only -->
- 訳文は、原文と同じ形（文字列リテラルの中身）。`${n}` は、その引数の原文の `n` 番目の `${式}` の値を、文字列にして埋め込む。ほかの引数（`default` など）は、変えない。 <!-- rule: texts-param.value-shape -->
- 引数が変数・式のときは、差し替えない（原文のまま）。訳せると登録していないコマンドの引数も、表にキーがあっても、差し替えない。 <!-- rule: texts-param.not-for-expr -->
- 戻り値・引数の検査（`max_len` など）・履歴の「原文と評価済みの値」・位置のハッシュは、原文で決まる。訳文は、停止の知らせの引数にだけ入る。 <!-- rule: texts-param.checks-on-source -->

## 5.3 差し替え表と VM

```rust
let mut table = TextTable::new("en");
table.insert("chapter1::start#a3f9k2", "${1}: Good morning.")?;
vm.set_texts(Some(table))?;      // None で、原文に戻す
```

### 差し替え表（`TextTable`）

- `TextTable::new(言語名)`：空の表。言語名（`en` など）は、コアが意味を決めない。`language()` で読める。 <!-- rule: texts-table.new -->
- `insert(キー, 訳文)`：訳文を入れる。同じキーがあれば置き換える（入れた順は変わらない）。訳文は、入れるときに解析して持つ。誤りは `TextError`（コードと引数だけ。表は変わらない）。`get(キー)`・`len()`・`is_empty()`・`iter()`（入れた順）で読める。 <!-- rule: texts-table.insert -->
- 値は、**原文と同じ形の本文**である。引用行・選択肢の文は、`「` `」` を含めて書く（[台本DSL の 2.4](../dsl/script/02-sugar.md#24-本文)）。`"…"` で書いた引用行・選択肢の文は、`"` を含めずに書く。 <!-- rule: texts-table.value-shape -->
- 値の中では、本文のエスケープ（[台本DSL の 1.5](../dsl/script/01-lines.md#15-本文)）が使える（`\「` `\」` `\"` `\$` `\\` `\=` `\#`）。これ以外の `\` の組み合わせは、誤り（`invalid_escape`）。`\n` も書けない。訳文の改行は、原文と同じく `[br]` で書き、表示するホストが改行にする。`\$` に続く `{` は、ただの文字である（`\${` は文字の `${`）。`$` の直後が `{` でないときの `$` は、文字の `$`。 <!-- rule: texts-table.escapes -->
- 値の中の `${n}`（`n` は 1 以上の整数）は、原文の `n` 番目の `${式}` の値を、文字列にして埋め込む。語順が違う言語でも、変数の位置を変えられる。
  - 原文の `${式}` を、訳文で使わなくてもよい。同じ `n` を、複数回使ってもよい。 <!-- rule: texts-table.placeholders-free -->
  - `${n}` の形でない `${…}`（`${name}`・`${0}`・`${ 1 }`・`${}`・閉じていない `${`）は、誤り（`invalid_placeholder`）。 <!-- rule: texts-table.bad-placeholder -->
  - `${n}` の `n` が、原文の `${式}` の個数を超えるときは、表を設定するとき（`set_texts`）と検査（[5.4](#54-表の検査)）で、エラー（`bad_number`）になる。原文は、コンパイルした台本から分かる。台本にないキーの訳文は、設定のときには、誤りにしない（[5.4](#54-表の検査) の警告）。 <!-- rule: texts-table.number-out-of-range -->

### VM

- `vm.set_texts(Option<TextTable>) -> Result<(), Vec<TextIssue>>`：いつでも呼べる。次の停止点から、差し替えが変わる。今の停止点の `Yield`（`vm.current()`）は、変わらない。`None` で、原文に戻す。番号の誤りがあるときは、すべての誤りを返し、表は設定しない（前の表のまま）。`vm.texts()` で、今の表を読める。 <!-- rule: texts-set.any-time -->
- 差し替えるのは、停止の知らせの引数だけである（変数・セーブ・履歴は、原文）。VM は、停止点に着くとき、原文の引数と、`${式}` の評価済みの値を持つ（履歴の記録と同じもの）。 <!-- rule: texts-set.only-yield-args -->

### 停止中の言語切り替え

```rust
vm.set_texts(Some(table_en))?;
let y = vm.refresh_current()?;   // 今の停止点を、新しい表で作り直す
```

- `vm.refresh_current()` は、停止中だけ呼べる（そうでなければ実行時エラー `NotStopped`）。今の停止点の本文を、今の差し替え表で作り直した `Yield` を返す。返した `Yield` が、以後の `vm.current()` になる。 <!-- rule: texts-refresh.when -->
- VM は、今の停止点の、原文と、`${式}` の評価済みの値を、持っている。作り直すとき、式は、評価し直さない（変数の値が、変わっていても、同じ値を使う）。乱数も引かない。ロードした直後の停止点でも、同じである（ロードで引数を作り直したときの値を持つ）。 <!-- rule: texts-refresh.keeps-source -->
- 作り直すのは、本文（素の行・引用行・選択肢の文）の引数と、引用行の identity の表示名と、訳せる引数（[5.2a](#52a-identity-の表示名とコマンドの訳せる引数)）だけである。ほかの引数と、`id` は、そのまま。 <!-- rule: texts-refresh.rebuilds -->
- 位置・変数・通過済みの停止点・履歴・乱数・セーブは、変わらない。履歴に、記録を足さない。 <!-- rule: texts-refresh.state-unchanged -->
- 本文を持たない停止点（`flow::wait` など）では、同じ `Yield` を返す。 <!-- rule: texts-refresh.no-body -->
- ロールバック（`vm.restore`）で戻した停止点の本文は、**戻すときの**差し替え表で作り直す（スナップショットは、原文の引数と値を持つ。言語は、状態に含めない）。ロード（`Vm::load`）は新しい VM を返すので、ホストが、新しい VM に `set_texts` と `refresh_current` を呼ぶ。 <!-- rule: texts-refresh.after-restore -->
- 永続データの読み込み（`load_persistent`）が停止点の引数を作り直すときも、いまの表で作り直す。 <!-- rule: texts-refresh.after-load-persistent -->

## 5.4 表の検査

- `TextTable::check(&program) -> Vec<TextIssue>` は、台本の本文のキーと、表を突き合わせる。結果は、台本の順（足りない訳・番号の誤り）、続いて表の順（余った訳）に並ぶ。
  - **足りない訳**（`missing`。警告）：台本の本文（[5.2a](#52a-identity-の表示名とコマンドの訳せる引数) の identity の表示名と、訳せる引数を文字列リテラルで書いた行を含む）にあって、表にないキー。安定 ID のない行は、導出キーで調べる（明示のキーと導出キーのどちらかがあればよい）。 <!-- rule: texts-check.missing -->
  - **余った訳**（`unused`。警告）：表にあって、台本にないキー。 <!-- rule: texts-check.unused -->
  - **古い訳**（`stale`。警告）：表の項目が原文の指紋を持ち、台本の同じキーの本文の指紋と違う（原文を直したあとに、訳が追従していない）。指紋のない項目は、対象にしない。 <!-- rule: texts-check.stale -->
  - **番号の誤り**（`bad_number`。エラー）：`${n}` が、原文の個数を超える。引数 `number`（超えている最大の `n`）・`count`（原文の個数）。 <!-- rule: texts-check.bad-number -->
- `TextIssue` は、重大度・キー・種類（`TextIssueKind`。コード `code()` と引数）を持つ。文面は持たない。 <!-- rule: texts-check.issue -->
- **補足**：検査は、ツール（`yomi-cli` の `yomi texts check`。[5.8](#58-yomi-cli-の対応)）からも使える（翻訳の抜けの確認）。
- `TextTable::template(&program, 言語名)` は、台本の本文のすべて（安定 ID のない行は、導出キー。identity の表示名と、訳せる引数を含む。並びは、宣言の順の identity、続いて台本の順）について、原文を値にした表（ひな形）を作る。各項目は、原文の指紋を持つ。`${式}` は、番号つきの `${n}`（書かれた順）になり、`\` と `{` の前の `$` はエスケープする。ひな形は、そのまま `set_texts` できて、設定すると、原文と同じ本文になる。 <!-- rule: texts-check.template -->

### 表の更新（`TextTable::update`）

`TextTable::update(&self, &program) -> (TextTable, TextUpdate)` は、表を台本に合わせて作り直す。

- 台本の本文を、台本の順に見る。表に（明示のキーか導出キーで）あれば、その項目を残す（訳と原文の指紋は、そのまま）。 <!-- rule: texts-update.match -->
- 表にない導出キーの本文と、台本にない導出キーの項目は、**同じラベル**（キーの `@` の前）ごとに、数が同じなら、並び順で組にして、項目のキーを導出キーに付け替える（訳と原文の指紋は変えない。直した本文は、`stale` のまま残る）。数が違うラベルでは、付け替えない。明示の ID のキーは、付け替えない。 <!-- rule: texts-update.rekey -->
- それでも表にない本文は、原文を値にした項目（[5.4](#54-表の検査) のひな形と同じ。指紋つき）を足す。台本にない項目は、表の最後に残す（`unused`）。 <!-- rule: texts-update.add -->
- `TextUpdate` は、付け替えた組（旧キー・新キー）・足したキー・台本にないまま残したキーを持つ。 <!-- rule: texts-update.report -->

## 5.4a 外部の資産のキー

ボイス・立ち絵・効果音のように、行に紐づく外部の資産は、[5.2](#52-キー) のキーで引く。コアは資産を持たない。

- `Vm::stop_key(&self) -> Result<Option<String>, VmError>`：停止中の停止点のキー。`#id` があれば明示のキー、なければ導出キー。`choice` は、先頭の選択肢のキー。本文のない停止点（訳せる引数のない `@` のコマンド）は `None`。ホストは、これで資産を引く。停止していないときは `NotStopped`。 <!-- rule: texts-assets.stop-key -->
- `Vm::stop_key_of(&self, fiber: FiberId) -> Result<Option<String>, VmError>`：流れ `fiber` が止まっている停止点のキー（決まりは `stop_key` と同じ）。その流れが停止点で止まっていなければ `fiber_not_stopped`。 <!-- rule: texts-assets.stop-key-of -->
- **補足**：安定 ID を書いた行は、明示のキーが変わらないので、本文を直しても同じ資産を引く。ID のない行は、本文を直すと導出キーが変わるので、資産が見つからなくなる。固定したい行には `#id` を書く（`assign-ids`。[5.10](#510-安定-id-の自動付与assign-ids)）。
- **補足**：資産の対応表は、表のファイルの形式（[5.7](#57-表のファイルの形式ツール用)）をそのまま使える。値は、資産の名前（パスなど）。`yomi texts check`（[5.8](#58-yomi-cli-の対応)）が、足りない資産（`missing`）・余った資産（`unused`）・原文の指紋が合わない資産（`stale`。声が台詞と食い違う）を報告する。`stale` を調べるには、項目に原文の指紋を持たせる（`yomi texts template` の出力の `@…` の部分）。
- キーの一覧は、`yomi texts template <台本> --keys-only` で書き出す。値が空で、原文の指紋だけを持つ表になる（[5.8](#58-yomi-cli-の対応)）。 <!-- rule: texts-assets.keys-only -->

## 5.5 ID の必須化

- ホストは、コンパイルの設定 `CompileOptions::require_text_ids(true)` を、有効にできる（既定は無効）。`compile` に渡す（[1.1a](01-execution/01-basic.md#11a-コンパイル)）。 <!-- rule: texts-require-ids.option -->
- 有効なとき、安定 ID のない素の行・引用行・選択肢の文は、コンパイルエラー（診断 `missing_text_id`。引数 `kind` は `plain`・`quote`・`choice`）。`@` のコマンドの行は、訳せる引数（[5.2a](#52a-identity-の表示名とコマンドの訳せる引数)）を文字列リテラルで書いたときだけ、同じエラー（`kind` は `command`）にする。それ以外の `@` のコマンドの行は、対象にしない。 <!-- rule: texts-require-ids.error -->
- 糖衣が「無視」に指定されている（[台本DSL の 2.3](../dsl/script/02-sugar.md#23-束縛)）ときも、書き方の検査として、同じエラーにする。 <!-- rule: texts-require-ids.ignored-sugar -->
- `assign-ids`（[5.10](#510-安定-id-の自動付与assign-ids)）は、ID のない本文の行に、自動の ID を書き戻す。書き戻したあとの台本は、`require_text_ids` が通る。 <!-- rule: texts-require-ids.assign-ids -->

## 5.6 履歴を今の言語で引く

- `vm.render(&StopRecord) -> Vec<Value>`：履歴の 1 件の引数を、今の差し替え表で作り直して返す（表になければ原文）。引用行の identity の表示名と、訳せる引数（[5.2a](#52a-identity-の表示名とコマンドの訳せる引数)）も、作り直す。停止点は、履歴の `label` と `hash` で、台本から探す（同じ `hash` が複数あるときは、記録した序数（`ordinal`）に近いもの）。安定 ID のない行も、導出キーで引けるそれ以外の `@` のコマンドは、そのままの引数。 <!-- rule: texts-history.render -->
- `vm.history_text(&StopRecord) -> Option<String>`：素の行・引用行の本文を、今の表で作り直した文字列で返す（identity の表示名は含まない。`render` の 0 番目の引数）。`@` のコマンドと選択は `None`（選択は、`render` の 0 番目の引数が、選択肢の文の `list`）。 <!-- rule: texts-history.history-text -->
- 履歴は、原文と評価済みの値を持ち（[4.3](04-save/03-body.md)）、ラベル（`label`）と種類（`kind`。`StopKind`）も持つ。そのため、ロードしたあとの履歴でも、今の言語で引ける。履歴そのものは、言語を切り替えても変わらない。 <!-- rule: texts-history.source-and-values -->

## 5.7 表のファイルの形式（ツール用）

`yomi-cli` が読み書きする、行指向の形式（`TextTable::from_file`・`to_file`）。コアのほかのツールも、同じ形式を使える。

```
# コメント
@lang en
chapter1::start#a3f9k2<TAB>${1}: Good morning.
chapter1::start#b8x2m1<TAB>「Hi\nthere」
chapter1::start@3fa81c0d92b7e645<TAB>Good morning.<TAB>@0d41c7e2a9b35f68
```

- 文字コードは UTF-8。行の終わりは、`\n` か `\r\n`。先頭の BOM は読み飛ばす。 <!-- rule: texts-file.encoding -->
- 空行は、読み飛ばす。行頭が `#` の行は、コメント（`#` は行頭のときだけ。キーの途中や訳文の途中の `#` は、ふつうの文字）。 <!-- rule: texts-file.blank-and-comment -->
- `@lang 言語名` の行で、言語名を決める（なければ、言語名は空）。ほかの `@…` の行は、誤り（`unknown_directive`）。 <!-- rule: texts-file.lang -->
- ほかの行は、`キー` TAB `訳文`（最初の TAB で分ける）。訳文のあとに TAB と `@` と 16 桁の小文字の 16 進を続けると、その項目の原文の指紋になる（`insert_with_source`。[5.2](#52-キー)）。訳文の中の TAB は、`\t` と書くので、最後の TAB が、指紋の区切りになる。TAB がない行は誤り（`missing_tab`）、キーが空は誤り（`empty_key`）、同じキーが 2 度あるのも誤り（`duplicate_key`）。訳文の前後の空白は、そのまま残す。 <!-- rule: texts-file.entry -->
- 訳文の中の改行・TAB・復帰は、`\n`・`\t`・`\r` で書く（読むときに、改行・TAB・復帰にする）。それ以外の `\` の組み合わせは、訳文のエスケープ（[5.3](#53-差し替え表と-vm)。`\\` が `\`）として、そのまま `insert` に渡す。 <!-- rule: texts-file.escapes -->
- 誤りは、`TextError`（コード・引数・キー・行）で返す。 <!-- rule: texts-file.errors -->

## 5.8 `yomi-cli` の対応

- `yomi run <台本> --texts <表>`：起動時に表を読んで設定する。読めない・設定できないときは、標準エラーに書いて、実行せずに終了コード 1。 <!-- rule: texts-cli.run-texts -->
- `yomi run <台本> --auto`：自動プレイ。本文（素の行・引用行）と `flow::wait`・`flow::wait_input` の停止点では、入力を読まずに進む。選択（`choice`）と `input.*` の停止点だけ、標準入力から 1 行読む。選択の答えは、一覧の番号か、選択肢の安定 ID（`#a3f9k2`。`#` つき）。一覧にない ID・選択の答えにならない入力・選択の前に入力が尽きたときは、続けずに、標準エラーに書いて終了コード 1。`:save`・`:load`・`:back`・`:texts`・`:vars` などの対話コマンドは、入力を読む停止点で使える。選択肢の ID（ない選択肢は、なし）を、表示の行の終わりに ` #id` として出す（`--auto` では常に出る）。台本の回帰テストの入力を、`if`・`once` による選択肢の番号のずれに影響されずに書ける。 <!-- rule: texts-cli.run-auto -->
- `yomi run <台本> --show-ids`：選択肢の安定 ID を表示に出す（`--auto` でなくても。選択は、番号のほかに `#id` でも答えられる。一覧にない ID は、番号と同じく、求め直す）。 <!-- rule: texts-cli.show-ids -->
- 対話コマンド `:texts <ファイルまたは off>`：停止中に表を切り替え、`refresh_current` で今の停止点を作り直して、もう一度表示する（`off` は原文）。表が読めない・設定できないときは、標準エラーに書いて、同じ停止点で待つ。`:back`・`:load` のあとも、今の表で出る。 <!-- rule: texts-cli.texts-command -->
- `yomi texts check <台本> <表> [--root ディレクトリ]`：足りない訳・余った訳・古い訳（警告）・番号の誤り（エラー）を、標準エラーに 1 件 1 行で出し、標準出力に件数を出す。エラーがあれば終了コード 1、警告だけなら 0。 <!-- rule: texts-cli.check -->
- `yomi texts template <台本> [--root ディレクトリ] [--text-language 言語名]`：ひな形（[5.4](#54-表の検査)）を、表のファイルの形式で、標準出力に書く。 <!-- rule: texts-cli.template -->
- `yomi texts template <台本> --keys-only`：`--text-language` を除き、値を空にした表（キーと原文の指紋だけ）を書く。資産の対応表のひな形（[5.4a](#54a-外部の資産のキー)）に使う。 <!-- rule: texts-cli.keys-only -->
- `yomi assign-ids <台本…>`：[5.10](#510-安定-id-の自動付与assign-ids)。 <!-- rule: texts-cli.assign-ids -->
- `yomi codes [--json] [--packages]`：コードの一覧（[language の 13.13](../language/13-diagnostics/13-codes-command.md)）。 <!-- rule: texts-cli.codes -->
- **補足**：文面は、`yomi-cli` の FTL（en・ja）にだけある。

## 5.9 複数形

- **持たないもの**：複数形・性による変化は、v0 では持たない。数による文の出し分けは、台本の `if`・`match` で、ID の違う行に分けて書く。

## 5.10 安定 ID の自動付与（`assign-ids`）

ID のない行に、自動の安定 ID を、行末などへ書き足す。元のテキストは、書き足す所以外を変えない。

### コア（純粋な関数）

この節のコアの関数と型は、yomi-core の feature `dev`（既定では無効）で使える。

- `Program::missing_ids() -> Vec<MissingId>`：ID を付けられるが付いていない行（[台本DSL の 1.4](../dsl/script/01-lines.md#14-安定-id)。`select` の腕は停止型コマンドの行に数える）を、台本の順に返す。`MissingId` は、モジュール・ラベル・種類（`IdLine`。`Plain`・`Quote`・`Choice`（選択肢の文）・`Command`（停止型コマンドの行）・`Call`（`call`））・書き足す位置（行・桁。桁は Unicode スカラ値の数で、1 始まり）を持つ。糖衣が「無視」に指定されている種類の行も、含める（`require_text_ids` と同じ。[5.5](#55-id-の必須化)）。 <!-- rule: assign-ids.missing-ids -->
- `Program::written_ids(モジュール, ラベル)`：そのラベルに、すでに書かれている ID。 <!-- rule: assign-ids.written-ids -->
- `tools::ids::plan(sources: &[Source], registry, options, &mut IdRng) -> Result<Vec<Insertion>, Vec<Diagnostic>>`：ソースの並び（[1.1a](01-execution/01-basic.md#11a-コンパイル)）をコンパイルし、ID のない行ごとに、付ける ID と書き足す位置（バイト）・文字列を返す。コンパイルエラーがあれば、診断を返し、何も計画しない。ただし、エラーのすべてが**ID の欠落が原因のもの**（`once` の選択肢に ID がない `once_without_id`、`require_text_ids` が有効なときの `missing_text_id`）なら、その行にも ID を付けて計画する（`once` の ID も、ほかの選択肢と同じ `=>` の直前に書く）。付けたあとの台本を、同じ設定でもう一度コンパイルして、エラーがないことを確かめてから返し、確かめられなければ、そのコンパイルの診断を返す（何も計画しない）。`Insertion` は、モジュール・ラベル・種類・行・桁・バイト・ID・書き足す文字列を持つ。 <!-- rule: assign-ids.plan -->
- 方言のファイルと方言の埋め込み（[host/20-dialects.md](20-dialects.md)）も、変換してコンパイルする。設定は、`options` の `dialect` で渡す。変換した結果の中の行は、書き足す所がないので、計画に入れない。変換を使えない・変換が誤りを返すときは、ほかのコンパイルエラーと同じく、診断を返す。 <!-- rule: assign-ids.dialects -->
- `tools::ids::apply(source, &[Insertion]) -> String`：ソースに書き足しを適用する。書き足す文字列以外は、一文字も変えない（改行コード `\n`・`\r\n`・先頭の BOM を含む）。同じモジュールの書き足しだけを渡す。 <!-- rule: assign-ids.apply -->
- `IdRng::new(seed)`：ID を作る乱数（xorshift64\*。外部の依存なし。同じ種なら同じ ID の並び。暗号用ではない）。`next_id()` は小文字英数字 6 文字、`unique_id(&mut used)` は `used` にないものを作って加える。コアは、時刻を読まない（種は呼び出し側が決める）。 <!-- rule: assign-ids.rng -->
- 書き足す文字列は、素の行・引用行・停止型コマンドの行・`call` では ` #id`、選択肢の文では `#id `（`=>` の前に空白があるとき）か ` #id `（ないとき）。付けた ID の重なりは、`(モジュール, ラベル)` ごとに避ける。 <!-- rule: assign-ids.inserted-text -->
- 冪等：書き足したあとの台本に、もう一度計画すると、空になる。付ける前後で、停止点の列（ID を除く）・位置のハッシュ・`once`・`seen` の記録は変わらない（ID の有無は、ハッシュに入らない。[台本DSL の 1.4](../dsl/script/01-lines.md#14-安定-id)）。 <!-- rule: assign-ids.idempotent -->

### `yomi assign-ids`

```
yomi assign-ids [<台本のパス…>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--seed <数>] [--check] [--dry-run]
```

- 台本のパスは、ファイルか、ディレクトリ（下の `.yomi` すべて）。書き換えるのは、指定したファイルだけ。モジュールは、最初の台本のあるディレクトリ（`--root` で変えられる）の下の `.yomi` をすべて集めて、コンパイルする（`yomi check` と同じ）。指定したファイルが、そのディレクトリの下になければ、エラー。 <!-- rule: assign-ids-cli.paths -->
- `--decls`：宣言ファイルから作った登録表で計画する（ホストの Rust なし。[2.8](02-registry.md#28-宣言ファイル)）。なければ、組み込みの登録表。 <!-- rule: assign-ids-cli.decls -->
- `--seed`：ID の乱数の種。なければ、起動した時刻（CLI だけの話で、コアは時刻を読まない）。同じ台本・同じ種・同じ登録表なら、同じ ID。 <!-- rule: assign-ids-cli.seed -->
- 既定：すべてのファイルの計画が立ってから、まとめて書く。各ファイルは、同じディレクトリの一時ファイルに書いて、名前を付け替える（権限は、元のファイルのまま）。途中で失敗したら、一時ファイルを消し、エラーを標準エラーに書いて終了コード 1。標準出力に、付けた件数とファイル数を書く。付ける ID がなければ、何もせず、終了コード 0。 <!-- rule: assign-ids-cli.write-all -->
- `--dry-run`：書かずに、付ける ID と位置（`ファイル:行:桁: #id …`）を、標準出力に書く。終了コード 0。 <!-- rule: assign-ids-cli.dry-run -->
- `--check`：書かない。ID のない行を、標準エラーに 1 件 1 行で出し、あれば終了コード 1、なければ 0。`--dry-run` と同時に指定しても、書かない。 <!-- rule: assign-ids-cli.check -->
- コンパイルエラーがあるときは、どのファイルも書かず、エラーを標準エラーに出して終了コード 1（警告は出さない）。ただし、エラーのすべてが `once` の選択肢の ID の欠落（`once_without_id`）なら、その選択肢にも ID を付けて書く（付けたあとの台本にエラーがないことを確かめてから書く）。`--check` は、`once` の ID の欠落も、ID のない行として数える（あれば終了コード 1）。指定していないファイルの `once` の ID の欠落は、書き換えないので、そのファイルを指定するまで、コンパイルエラーのまま残る。 <!-- rule: assign-ids-cli.compile-errors -->
- 文字コードは UTF-8 だけ（読めないファイルは、読み込みの誤りで終了コード 1）。BOM と改行コード（LF・CRLF）は、そのまま保つ。 <!-- rule: assign-ids-cli.encoding -->
