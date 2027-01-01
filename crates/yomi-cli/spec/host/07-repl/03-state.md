## 7.3 状態と有効範囲

### 7.3.1 環境

REPL の入力は、次の層に対して評価する。

| 層 | 内容 | REPL からの扱い |
| --- | --- | --- |
| ホスト | 登録表のコマンド、ホストが宣言した変数・型、パッケージの状態 | コマンドを呼べる。変数は読み書きできる（`read_only` への代入は、台本と同じにエラー `assign_to_read_only`） |
| 台本のモジュール | すべてのモジュールの `save var`・`persistent var`・`const`・`fn`・`struct`・`enum`・`identity`・ラベル | 読み書きできる（`fn` の中の書き込みの禁止は、台本と同じ） |
| 停止点のローカル変数 | `:repl` では、いまのラベルの引数と `let`。`yomi repl` では、なし | 読み書きできる。`call` で積まれた呼び出し元のラベルのローカル変数は、見えない |
| REPL | REPL で宣言した `let`・`fn`・型・`use`・`identity`（[7.3.3](#733-repl-の宣言の有効範囲)） | 読み書きできる |

- **現在のモジュール**は、`:repl` では、停止点のラベルのモジュール、`yomi repl <台本>` では、起動ファイルのモジュール、台本がなければ、なし。REPL の入力は、現在のモジュールの中に書いたものとして、名前を解決する。現在のモジュールの変数・`fn`・型・identity・ラベルは、名前だけで書ける。現在のモジュールが `use` したモジュール・パッケージは、`モジュール::名前` で書ける（[language の 9.3](../../language/09-modules/03-use.md)、[language の 3.3](../../language/03-items/03-module-variables.md)）。 <!-- rule: repl-names.current-module -->
- ほかのモジュールの名前を使うときは、REPL で `use モジュール` を書く（現在のモジュールが `use` していなくてもよい）。 <!-- rule: repl-names.use -->
- 使える identity は、現在のモジュールで宣言した identity と、現在のモジュールが `use` したモジュールの identity（[language の 2.5](../../language/02-lines.md#25-identity-の宣言)）。REPL で `identity` を宣言すれば、足される。 <!-- rule: repl-names.identities -->

### 7.3.2 名前の衝突

REPL の宣言の名前は、台本の宣言と同じ規則で検査する。重なるときは、`duplicate_name`（[language の 13.5](../../language/13-diagnostics/05-codes.md)）。

- `let`：[language の 3.3](../../language/03-items/03-module-variables.md) の規則に従う。見えている `let`・ローカル変数・モジュール変数と同じ名前はエラー。ラベルの名前と同じでもエラーにしない。モジュールの名前・パッケージの名前と同じ名前もエラー（[language の 9.3](../../language/09-modules/03-use.md)）。
  - ただし、REPL で宣言した `let` と同じ名前の `let` は、前の変数を置き換える（型が変わってもよい）。 <!-- rule: repl-names.let-redeclare -->
- `fn`：[language の 3.1](../../language/03-items/01-functions.md) の規則に従う。ただし、REPL で宣言した `fn` と同じ名前の `fn` は、引数と戻り値の型が同じときに限り、本体を置き換える。型が違うときは、`fn_signature_changed`（引数 `name`）。 <!-- rule: repl-names.fn -->
- `struct`・`enum`・`identity`・`trait`：同じ名前の宣言は、`duplicate_name`。置き換えはできない（その型の値が、REPL の変数に残っていることがあるため）。 <!-- rule: repl-names.types -->
- `impl`：REPL で書いた `impl` と同じトレイトと型の組の `impl` は、前の `impl` を置き換える（メソッドの形はトレイトで決まるので、型は変わらない）。REPL の `impl` には、書ける場所の規則（[language の 3.6](../../language/03-items/06-traits.md) の `orphan_impl`）を当てはめない（台本のトレイトを台本の型に実装できる）。 <!-- rule: repl-names.impl -->
- 固有の `impl`（[language の 3.7](../../language/03-items/07-impl.md)）：REPL で書いた固有の `impl` と同じ型の固有の `impl` は、前の `impl` をまるごと置き換える。書ける型の規則（同じ節の「書ける型」。`invalid_impl_target`）のうち「同じモジュールの型」は当てはめない（台本の `struct`・`enum` に書ける）。`:defs` では `impl Prize` の形で示す。 <!-- rule: repl-names.inherent-impl -->
- `use`：すでに `use` した名前を、もう一度書いても、何も起こらない（エラーにしない）。 <!-- rule: repl-names.use-again -->
- REPL の `fn` の本体からは、台本の `fn` の規則（[language の 3.1](../../language/03-items/01-functions.md)）のとおり、モジュール変数とホストの変数は読めるが、REPL の `let` は見えない（REPL の `let` は、REPL の最上位のローカル変数として扱う）。 <!-- rule: repl-names.fn-body -->
- REPL で宣言した型は、モジュール `<repl>` の型として扱う。診断では `<repl>.Prize` の形で示す。 <!-- rule: repl-names.repl-types -->

### 7.3.3 REPL の宣言の有効範囲

- REPL の `let`・`fn`・型・`use`・`identity` は、**その REPL の中だけ**で有効である。台本のファイルには書かれず、台本のコンパイル結果・安定 ID・位置のハッシュ・セーブの形式・永続データに影響しない。`yomi assign-ids`・`yomi texts` などの道具にも見えない。 <!-- rule: repl-lifetime.session -->
- REPL を終えると（`:exit`・`:quit`・EOF）、すべて消える。`:reset`（[7.6](06-commands.md)）でも消える。`:repl` に入るたびに、空から始まる。`:apply`（[7.3.6](#736-apply台本本体への反映)）も、これらを台本へ反映しない（変数の値だけを反映する）。 <!-- rule: repl-lifetime.dropped -->
- REPL の入力は、セーブに入らない。REPL の中では、セーブ・ロード・ロールバックを使えない（[7.6](06-commands.md)）。 <!-- rule: repl-lifetime.not-saved -->
- `{ }` の中の `let` は、ブロックの中のローカル変数で、台本と同じに、ブロックを出ると消える。入力の最上位の `let` だけが、REPL の変数として残る。 <!-- rule: repl-lifetime.block-locals -->

### 7.3.4 台本への影響

REPL の実行は、環境の**複製**の上で行う。複製は、`:repl` に入ったとき（`yomi repl` では起動したとき）に作り、REPL を終えるまで使う。

- 台本の実行位置・コールスタック・ローカル変数・モジュール変数・ホストの変数・パッケージの状態・乱数の状態・停止点の履歴（`:back` で戻れる停止点を含む）・通過済みの停止点（`seen`）・入ったラベル（`visited`）・選び済みの `once` は、`:repl` に入る前と同じまま、変わらない。**`:apply`（[7.3.6](#736-apply台本本体への反映)）を使ったときだけ**、その規則で決まる変数の値が、台本へ書き戻される。 <!-- rule: repl-copy.contents -->
- REPL の中での変更（`favor += 1` や、`call` したラベルが変えた変数、`persistent var` の変更を含む）は、複製の中にだけ起こり、REPL の中の後の入力からは見える。台本へ戻す（反映する）手段は、`:apply` だけである。 <!-- rule: repl-copy.changes-stay -->
- 永続データのファイルは、REPL の中の変更では、書き換えない（`yomi run` が `:repl` のあとに書く永続データは、`:repl` の前と同じ内容。`persistent var` は `:apply` の対象でもない。[7.3.6](#736-apply台本本体への反映)）。 <!-- rule: repl-copy.persistent-file -->
- 複製の乱数は、複製の中で進む。`random` を REPL で呼んでも、台本の以降の乱数の列は変わらない（`:apply` も、乱数の状態は反映しない）。 <!-- rule: repl-copy.rng -->
- REPL を終えると、複製を捨てる。`:apply` をしていなければ、`:exit` のあとの台本は、REPL を使わなかったときと、同じ状態から続く（[1.7](../01-execution/07-determinism.md#17-決定性)）。`:apply` をしたあとは、反映した変数の値だけが違う状態から続く。 <!-- rule: repl-copy.dropped -->

### 7.3.5 副作用のあるコマンドと上限

- 副作用型のコマンドは、複製の中のパッケージの状態を変える。問い合わせ型は、複製の状態を読む。停止型のコマンドは、[7.4](04-script-lines.md) の流れで止まる。 <!-- rule: repl-copy.effect-commands -->
- **ホストの責務**：コアは、画面・音・時間・ファイルを持たない（[1.1](../01-execution/01-basic.md#11-基本の形)）。副作用型のコマンドが、外の世界（音を鳴らす、画像を出す）へ反映されるかは、ホストが決める。CLI は、合図（`[audio]`・`[image]`）を、停止点と同じに表示するだけで、反映するものはない。
- 入力ごとに、仕事の量の上限（`max_cost_per_run`）を数え直す。終わらないループは、実行時エラー（`cost_limit_exceeded`）で止まり、その入力は取り消される（[7.7](07-errors.md)）。値の大きさ・変数の大きさの合計・呼び出しの深さの上限も、台本と同じである（[1.9](../01-execution/09-limits.md#19-実行の上限)）。REPL の変数も、変数の大きさの合計に数える。 <!-- rule: repl-copy.cost -->

### 7.3.6 `:apply`（台本本体への反映）

`:apply` は、REPL の複製で変えた変数の値を、停止中の台本本体（`yomi run` の VM）へ書き戻す。REPL を使っただけでは、台本は変わらない（[7.3.4](#734-台本への影響)）。`:apply` を打ったときだけ、次の規則で、変数の値が、台本の「いまの停止点」の状態になる。

#### 使える場所

- `yomi run` の停止中の `:repl` の、入力を待つプロンプト（[7.5](05-multiline.md)）だけで使える。 <!-- rule: repl-apply.where -->
- `yomi repl`（`<台本>` の有無によらず）では使えない。台本本体が、まだ動いていないか、台本がないため。また、REPL の入力の実行の途中の停止点（[7.4](04-script-lines.md)）でも使えない。使うと、標準エラーに使えないことを知らせて、REPL に残る。 <!-- rule: repl-apply.not-in-yomi-repl -->

#### 何を反映するか

| 区分 | 変数・状態 | `:apply` |
| --- | --- | --- |
| 反映する | モジュールの `save var` | 値を書き戻す |
| 反映する | ホストが宣言した `Kind::Save` の変数 | 値を書き戻す |
| 反映する | 停止点のラベルのローカル変数（引数と `let`。`for` の隠し変数を除く） | 値を書き戻す |
| 反映しない | `persistent var`・ホストが宣言した `Kind::Persistent` の変数 | 書き戻さない（下の「`persistent var`」） |
| 反映しない | パッケージの状態（音・画像の合図を含む）・乱数の状態・`seen`・`visited`・選び済みの `once`・停止点の履歴・コールスタックと呼び出し元のローカル変数 | 書き戻さない。複製の中だけで変わったままで、REPL の中では見える |
| 反映しない | REPL の宣言（`let`・`fn`・型・`use`・`identity`）・`read_only` の変数 | 台本にない・書けないので、対象にならない |

- 反映するのは、複製の値と、台本本体のいまの値が**違う**変数だけである。変更の記録は使わず、いまの値を比べる。`favor += 1` のあとに `favor -= 1` で元の値に戻せば、`favor` は反映する対象にならない。 <!-- rule: repl-apply.changed-only -->
- 反映する変数がなければ、何も変えずに、その旨を 1 行、標準出力に出す。 <!-- rule: repl-apply.nothing -->

#### `persistent var`

`persistent var`（と `Kind::Persistent` の変数）は、`:apply` の対象に**しない**。理由は、`persistent var` が、全セーブで共有され、ロールバックでも戻らず（[4.5](../04-save/05-persistent.md)・[4.7](../04-save/07-rollback.md)）、台本が停止中でも `yomi run` が永続データのファイルへ書き出す経路を持つため、REPL での試し書きを、あとで取り消せなくなるからである。

- 複製で値が変わっている `persistent var` があるときは、`:apply` は、ほかの変数だけを反映し、反映しなかった変数の名前を、標準エラーに知らせる（エラーにはしない。終了コードにも影響しない）。 <!-- rule: repl-apply.persistent-rejected -->
- **補足**：`persistent var` を変えたいときは、台本の側（台本の文）で変える。`:apply` に、対象を広げる指定はない。

#### 検査と原子性

`:apply` は、全部を反映するか、何も反映しないかの、どちらかである（原子的）。台本本体は、次の検査にすべて通ったときだけ変わる。

1. 型：反映する値が、変数の宣言の型に合う。REPL で宣言した型（`<repl>` の型）の値は、台本の変数に入らないので、含まれていれば失敗する。
2. 上限：値の大きさ（`max_value_bytes`）と、変数に保持された値の合計（`max_total_bytes`）が、反映後も上限以内（[1.9](../01-execution/09-limits.md#19-実行の上限)）。
3. セーブできる形：入れ子の深さが 64 以内で、`float` が有限（[4.3](../04-save/03-body.md)）。
4. 停止点の引数を、反映後の値で作り直せる（`${式}`・`if` などを評価して、実行時エラーにならない。0 での割り算など）。

どれかに失敗したときは、台本本体を `:apply` の前のままにして、失敗した変数の名前（または実行時エラー。[7.7](07-errors.md) の形）を、標準エラーに出す。REPL の複製は、変わらず、続けて使える。

台本の流れと矛盾する値（`visited` と合わない `favor` など）は、検査しない。`:apply` は、変数の値を、そのまま入れる。

#### 反映したあと

- 停止点の引数を、反映後の値で**作り直す**（[4.5](../04-save/05-persistent.md) の `load_persistent` と同じ）。乱数は、台本本体が、停止点の引数を求め始めたときの状態から使うので、REPL で `random` を呼んだことは、影響しない。`if` の条件で選択肢の数が変わるなど、停止点の内容が変わることがある。引数を求める間に引数の外の値を変える停止点（[4.6](../04-save/06-load.md)）では、引数は今のままになる。 <!-- rule: repl-apply.rebuild-stop -->
- 反映した変数を、`名前 = 値`（値は [7.2.4](02-input-kinds.md#724-値の表示形) の表示形。モジュールが複数のときは、モジュール変数を `モジュール::名前` で）の形で 1 行ずつ、標準出力に出す。 <!-- rule: repl-apply.output -->
- `:exit` で停止点へ戻るとき、変数を 1 回でも反映していれば、作り直した停止点を、`:texts` のあとと同じに、表示し直して待つ（[6.3.4](../06-cli/03-run.md#634-対話コマンド)）。 <!-- rule: repl-apply.on-exit -->
- `:reset`（[7.6](06-commands.md)）は、最後に `:apply` が反映したあとの台本本体の環境の、新しい複製へ戻す（反映しなかった差分は捨てる）。`:apply` が何も反映しなかったとき（反映する変数がない・失敗）は、基準は変わらない。 <!-- rule: repl-apply.reset -->
- REPL は続く。続けて、REPL の入力と `:apply` を繰り返せる。 <!-- rule: repl-apply.continues -->

#### ロールバック・履歴・セーブとの関係

反映した値は、台本の「いまの停止点」の、セーブできる状態（`save var`・ローカル変数）に、そのまま入る。過去の停止点は、書き換えない。

| 対象 | `:apply` のあと |
| --- | --- |
| `:save`（[host/04-save/](../04-save/README.md)） | いまの停止点のセーブに、反映後の値が入る。`:load` で読むと、反映後の値で再開する |
| `:back`（[4.7](../04-save/07-rollback.md)） | `yomi run` が停止点ごとに取るスナップショットのうち、**いまの停止点のものを、反映後の状態で取り直して置き換える**。それより前のスナップショットは、変えない |
| `:back` で前の停止点へ戻ったとき | 前の停止点の状態（反映前の値）に戻る。反映した値は、いまの停止点より前には効かないので、失われる。同じ入力で進み直しても、反映した値は、自動では入らない |
| 停止点の履歴（`vm.history()`） | いまの停止点の記録の `args`・`values` だけを、作り直した値にそろえる（[4.3](../04-save/03-body.md)）。それより前の記録は、変えない |
| `seen`・`visited`・`once` の選び済み・乱数 | 変わらない |
| 永続データのファイル | 変わらない（`persistent var` は、反映の対象外） |
