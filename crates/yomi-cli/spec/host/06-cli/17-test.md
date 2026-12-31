## 6.17 `yomi test`

```
yomi test [<台本>] [--root <ディレクトリ>] [--start <ラベル>] [--arg <JSONの値>]... [--seeds <数>] [--max-states <数>]
          [--max-cost <数>] [--event <名前=データ>]... [--golden <ディレクトリ>] [--update] [--require-coverage] [--json [--graph]]
          [--decls <宣言ファイル>] [--answer <コマンド=JSONの値>]... [--frames <数> [--frame-arg <JSONの配列>]...]
          [--filter <文字列>] [--max-frames <数>] [--orders <all|stopped>] [--html <ファイル>]
```

台本のテスト（`#[test]` の `fn` とラベル。language の [3.11](../../language/03-items/11-tests.md)）を走らせ、分岐を探索し（[host/08-test.md](../08-test.md)）、経路ごとの表示を **golden** のファイルと比べる。登録表は、組み込みの登録表（[6.1](01-common.md)）で、標準パッケージのコマンドの答えは `test_answers`（[8.4](../08-test.md#84-標準パッケージの答え)）を使う。スケッチの `frame::size` は `()`、`frame::next` は経過時間 `1/60` と空の入力の `frame::Tick`（`yomi_sketch::test_answers`）の 1 通りで、答えの列には書かない（`yomi run --auto` は、入力を読まずに進む）。終わらないスケッチは、状態の数の上限で探索を打ち切る。ただし、`yomi run --auto` で入力できない答えは、試さない：`answer` の 1 行に書けない文字列（改行を含む）と、`input::text` で `default` が空でないときの空の文字列（空の行は `default` になる）。

| 引数・オプション | 内容 |
| --- | --- |
| `<台本>` | 起動ファイル。なければ、`yomi.toml` の `modules.entry`（[6.22](22-project.md)）。どちらもなく `yomi.toml` があれば、探索を飛ばす（下）。`yomi.toml` もなければ、引数の誤り |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ（[6.1](01-common.md)） |
| `--start <ラベル>` | 開始するラベル（[6.3](03-run.md) と同じ） |
| `--arg <JSONの値>` | 開始ラベルの引数（[6.3](03-run.md) と同じ。探索は、引数を渡して始めた状態から始める） |
| `--seeds <数>` | 乱数の種 `0`〜`数 - 1` で探索する（1 以上）。既定は 1（種 `0` だけ） |
| `--max-states <数>` | 調べる状態の数の上限（[8.1](../08-test.md#81-探索の-api)）。既定は 100000 |
| `--max-cost <数>` | 1 回の `run` の仕事の量の上限（[1.9](../01-execution/09-limits.md#19-実行の上限)）。既定は `VmConfig` の既定 |
| `--event <名前=データ>` | `event::wait` で試すイベントのデータ。繰り返し指定できる。最初の `=` で名前とデータに分ける（データに `=` を含んでよい）。同じ名前を何度も指定すると、その数だけ候補になる（[8.4](../08-test.md#84-標準パッケージの答え)） |
| `--golden <ディレクトリ>` | golden のディレクトリ。既定は、探すディレクトリの下の `tests/golden` |
| `--update` | 比べずに、golden を書き直す（下） |
| `--require-coverage` | 着かなかった停止点・選ばれなかった選択肢・入らなかったラベル・進行不能の状態があるとき、または打ち切ったときも、失敗にする |
| `--json` | 結果を、JSON で標準出力に出す（下） |
| `--graph` | `--json` の結果に、状態のつながり（`graphs`。下）を加える。`--json` と一緒にだけ使える |
| `--html <ファイル>` | 結果を、図つきの HTML の報告としてこのファイルにも書く（下の「HTML の報告」）。標準出力の結果は変えない |
| `--decls <宣言ファイル>` | 宣言ファイル（[2.8](../02-registry.md#28-宣言ファイル)）の宣言のうち、組み込みの登録表にないものを足した登録表で、コンパイルして探索する（[2.8a](../02-registry.md#28a-宣言ファイルを足すadd_decls)。下の「ホストのコマンド」）。`--golden`・`--update` と一緒には指定できない（引数の誤り）。なければ、`yomi.toml` の `host.decls`（`--golden`・`--update` があるときは使わない。[6.22](22-project.md)） |
| `--answer <コマンド=JSONの値>` | ホストの停止型コマンドで試す答え（下の「ホストのコマンド」）。繰り返し指定できる。最初の `=` で、コマンドの名前と値に分ける。`--golden`・`--update` と一緒には指定できない（引数の誤り）。なければ、`yomi.toml` の `host.decls`（`--golden`・`--update` があるときは使わない。[6.22](22-project.md)） |
| `--frames <数>` | 開始ラベルを、毎フレーム始めるラベルとして、この数のフレームまで探索する（1 以上。[host/08-test.md](../08-test.md) の「毎フレーム始めるラベル」。下の「フレーム」） |
| `--frame-arg <JSONの配列>` | フレームごとに試す引数の候補。JSON の配列 1 つが、1 回の開始の引数の並び。繰り返し指定でき、指定の順に試す。`--frames` がないときは、引数の誤り |
| `--filter <文字列>` | パス（`モジュール名::名前`）にこの文字列を含むテストだけを走らせる（下の「テスト」）。探索には効かない |
| `--max-frames <数>` | 1 つのテストのラベルが `sketch::play` で進められるフレームの上限。超えると、テストは失敗（`play.too_many_frames`）。終わった `flow::wait` の数にも同じ上限を使う（`play.too_many_waits`）。既定は 100000 |
| `--orders <all\|stopped>` | 同時に待つ流れに答える順（[8.1](../08-test.md#81-探索の-api) の「流れに答える順」）。`all`（すべての順。既定）か `stopped`（止まった順だけ） |

### 保存先

`store`（[packages/store.md](../../packages/store.md)）のコマンドの停止点には、保存先が答える（答えは 1 つで、分岐にならない）。

- 保存先は、`yomi.toml` の `store.path` の SQLite のファイルを、メモリに写したもの。ファイルがなければ、空のメモリの SQLite。`store.migrations` は、写しに対して行う。**ファイルには書かない**。`store.path` がなければ、空のメモリ。 <!-- rule: cli-test.store.path -->
- 探索の分岐ごとに、保存先の写しを持つ（`Store::snapshot`・`restore`）。ある分岐の書き込みは、ほかの分岐に見えない。保存先の中身は、状態の同じさ（[8.2](../08-test.md#82-報告)）に入る。 <!-- rule: cli-test.store.copy-per-branch -->
- `[store.tables]` の制限は、`yomi run` と同じ（[6.3](03-run.md) の「保存先」）。読み出しの失敗（`store::get`・`store::find`・`store::count` など）は、答えられない停止点として報告し（`unanswered`。終了コード 1）、次の行に、保存先のエラーの文を字下げして出す。`--json` では、`unanswered[]` の `reason` に入れる。 <!-- rule: cli-test.store.tables -->
- golden の照合（再生）も、同じ写しから始める。 <!-- rule: cli-test.store.golden -->

### ホストのコマンド

組み込みの登録表にない停止型コマンド（`--decls` で足したもの）を、**ホストのコマンド**と呼ぶ。

- 答えの候補は、次の順で決める。戻り値が `()` なら、1 通り（[8.4](../08-test.md#84-標準パッケージの答え) と同じ）。`--answer` でそのコマンドに値を指定したら、その値を、指定の順に（同じ値は 1 回）。指定がなければ、戻り値の型が `bool` なら `true`・`false`、データを持たない列挙子だけの `enum` なら、宣言の順にすべての列挙子。どれでもなければ、答えられない停止点（[8.2](../08-test.md#82-報告)）。 <!-- rule: cli-test.decls.answer-candidates -->
- `--answer` の値は、宣言ファイルの変数の `default` と同じ書き方の JSON で、コマンドの戻り値の型として読む。コマンドが、ホストのコマンドでない（組み込みのコマンド・知らない名前・停止型でない）とき、値を読めないときは、標準エラーに書いて、終了コード 1。 <!-- rule: cli-test.decls.answer-value -->
- 足した副作用型・問い合わせ型のコマンドは、戻り値の型の初期値を返す（[2.8a](../02-registry.md#28a-宣言ファイルを足すadd_decls)）。 <!-- rule: cli-test.decls.other-commands -->
- `--decls`・`--answer` を付けたときは、golden を使わない（比べず、書かない）。その旨を、標準出力に 1 行出す（`--json` では出さない）。`yomi run` は、ホストのコマンドに答えられないため。 <!-- rule: cli-test.decls.no-golden -->
- このときは、入力の答えも、`yomi run --auto` の 1 行に書けるかを問わずに試す。 <!-- rule: cli-test.decls.input-answers -->
- 答えの列（`answer` の行の形）で、ホストのコマンドの答えは、値の JSON（宣言ファイルの `default` と同じ書き方を、空白なしで）。 <!-- rule: cli-test.decls.answer-lines -->

### フレーム

- `--frames` は、`--arg`・`--golden`・`--update` と一緒には指定できない（引数の誤り）。golden は使わない（比べず、書かない）。その旨を、標準出力に 1 行出す（`--json` では出さない）。`yomi run` は、フレームのラベルを繰り返し始めないため。 <!-- rule: cli-test.frames.exclusive -->
- `--frame-arg` の配列の要素は、`--arg` と同じく、開始ラベルの引数の型で読む（[6.3](03-run.md)）。JSON として読めない・配列でないときは、引数の誤り。引数の数・型が合わないときは、探索の前に、標準エラーに書いて、終了コード 1。 <!-- rule: cli-test.frames.frame-arg -->
- 答えの列（`answer` の行の形）で、フレームの開始は `frame` と空白 1 つのあとに、渡した引数の JSON の配列（空白なし）。 <!-- rule: cli-test.frames.answer-lines -->

### テスト

- コンパイルしたプログラムのテスト（[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) の `Program::tests`）を、その順に 1 本ずつ走らせる。依存のパッケージのテストは走らせない。`--filter` があれば、パスにその文字列を含むものだけ。 <!-- rule: cli-test.unit.program-tests -->
- テストごとに、開始のラベルを持たない新しい VM（乱数の種はテストの種、`--max-cost` があればその上限）を作って走らせる（[packages/play.md](../../packages/play.md) の `run_test`）。実行時エラーなく終われば成功、実行時エラーなら失敗。 <!-- rule: cli-test.unit.fresh-vm -->
- `play::recorded` の記録は、探すディレクトリの下の `tests/recordings/<名前>.json` から読む。名前は `/` で区切れる。`..` を含む名前・絶対パスの名前は、記録がないものとして扱う。 <!-- rule: cli-test.unit.recorded -->
- 探索の「着かなかった停止点・選ばれなかった選択肢・入らなかったラベル」に、テストのラベルは数えない。 <!-- rule: cli-test.unit.coverage -->
- 標準出力に、テストごとに 1 行 `test <パス> ... ok` か `test <パス> ... FAILED`（ラベルのテストは、後ろに進めたフレームの数 `(1200 frames)`）、失敗したテストごとにエラー（`yomi run` と同じ文面と位置）、最後に `test result: <成功の数> passed; <失敗の数> failed`（テストが 1 つもないときは出さない）。`--json` のときは、JSON の `tests` に入れる（下）。 <!-- rule: cli-test.unit.output -->
- 起動ファイルがなく探索を飛ばすとき（下）も、テストは走らせる。 <!-- rule: cli-test.unit.without-entry -->
- 探索を始められないとき（起動ファイルのモジュールに開始のラベルがない、など）も、テストは走らせ、その結果を出してから（`--json` のときは出さない）、誤りを標準エラーに書いて、終了コード 1。 <!-- rule: cli-test.unit.cannot-explore -->

### 進み方

1. 台本を集めてコンパイルする（`check` と同じ）。警告は標準エラーに出す。エラーがあれば、終了コード 1。
2. テストを走らせる（上）。
3. 探索する。
4. golden のディレクトリがあれば、比べる（`--update` では、書き直す）。なければ、比べずに、その旨を出す。
5. 結果を出す。

### golden のファイル

経路（[8.3](../08-test.md#83-経路)）ごとに 1 つ、`<経路の名前>.golden` のファイル。UTF-8・改行は LF。

```
yomi-golden 1
seed 0
answer #wake
answer 3
answer approved 承認済み
---
（表示）
```

- 1 行目は、形式の印と版。`seed` の行は、種。 <!-- rule: cli-test.golden.header -->
- 流れの答えの順が `yomi run` の順（[6.3](03-run.md)）と違い、そのために表示が変わる経路では、`seed` の次に `order` の行を書く：`order 0 1 1 0` のように、答えた流れの番号を順に並べる（答えを読まない停止点も数える）。`order` のある golden は、その順に答えて比べる。番号が尽きたあとと、その流れが待っていないときは、`yomi run` の順で進める。 <!-- rule: cli-test.golden.fiber-order -->
- `answer` の行は、入力を読む停止点（選択・`input.*`・`event::wait`・`ui::show`・`ui::frame`）ごとに 1 行、順に並ぶ。`answer` と空白 1 つのあとに、`yomi run --auto` に渡す 1 行（[6.3.2](03-run.md#632-入力)・[6.3.3](03-run.md#633---auto自動プレイ)）を書く。選択は、選んだ選択肢に安定 ID があれば `#id`、なければ番号（1 から）。`input::integer` は整数、`input::confirm` は `y`・`n`、`input::text` は文字列そのまま（空の文字列は、`answer` のあとの空白の後ろが空）、`event::wait` は `名前 データ`（データが空なら `名前`）。`TimedOut` は、`answer` のあとが空。`ui::show` は、`id`（`Pressed`）か、`id` と値（[6.3.2](03-run.md#632-入力)）で、`Dismissed` は `answer` のあとが空。`#[explore(skip)]` のラベル（language の [3.12](../../language/03-items/12-label-attributes.md)）に入った所は、戻り値の型が `()` でなければ、`モジュール::ラベル -> 値`（`main::tidy -> true`・`main::pick -> Coin`）。 <!-- rule: cli-test.golden.answer-lines -->
- `---` の後ろは、記録した種と答えで `yomi run --auto --seed <種>` を動かしたときの標準出力と同じ（`#[explore(skip)]` のラベルでは、中へ入らずに、記録した値を返したものとして進める）。表示言語（`--lang`）は、`en` に固定する。 <!-- rule: cli-test.golden.body -->
- 比べる：
  - ディレクトリの中の `.golden` ごとに、記録した種と答えで動かし、表示を比べる。違えば、ファイル名と、最初に違う行（前後 3 行）を出して、**不一致**とする。 <!-- rule: cli-test.golden.compare -->
  - 答えが通らない（`--auto` なら終了コード 1 になる）ときは、**古い golden** とする。 <!-- rule: cli-test.golden.answer-rejected -->
  - 探索の経路のうち、同じ名前の golden がないものは、**新しい経路**として知らせる（失敗にしない）。 <!-- rule: cli-test.golden.new-path -->
  - golden のうち、探索の経路にない名前のものは、比べたうえで、**探索に現れない golden** として知らせる（失敗にしない）。 <!-- rule: cli-test.golden.stale -->
- `--update`：比べずに、探索の経路ごとに golden を書く（ディレクトリがなければ作る）。内容が同じファイルは、書き換えない。経路にない `.golden` は消す。書いた・消したファイルの数を、標準出力に出す。`.golden` でないファイルには触れない。 <!-- rule: cli-test.golden.update -->

### 出力

- 標準出力に、調べた状態の数・経路の数を 1 行ずつ。打ち切ったときは、その旨。 <!-- rule: cli-test.report.counts -->
- エラーの経路ごとに、種・答えの列（`answer` の行と同じ形を `, ` でつないだもの。下の「流れの答え」）・エラー（`yomi run` と同じ文面）。答えられない停止点の経路ごとに、種・答えの列・停止点の名前とコマンド。 <!-- rule: cli-test.report.errors -->
- コマンドの警告が出た経路（[8.2](../08-test.md#82-報告) の `warnings`）ごとに、種・答えの列・警告（`yomi run` と同じ文面）。 <!-- rule: cli-test.report.warnings -->
- `--seeds` が 2 以上で、台本が乱数を引かなかったので残りの種を探索しなかったときは、その数（JSON の `seeds_skipped`。[8.1](../08-test.md#81-探索の-api)）。 <!-- rule: cli-test.report.unused-seeds -->
- 進行不能の状態（[8.2](../08-test.md#82-報告) の `dead_ends`。どの続きでも終わりに着かない状態）ごとに、その停止点の名前（待機中ならフレームのラベル）・種・答えの列。タイトル画面の待ちのような意図した終わらない待ちもあるので、それだけでは失敗にしない（`--require-coverage` で失敗にする）。 <!-- rule: cli-test.report.dead-ends -->
- 着かなかった停止点・選ばれなかった選択肢・入らなかったラベルの一覧（名前は [8.2](../08-test.md#82-報告)）。 <!-- rule: cli-test.report.unreached -->
- 中へ入らなかったラベルの一覧（`#[explore(skip)]`。[8.2](../08-test.md#82-報告) の `skipped_labels`）。失敗にはしない。 <!-- rule: cli-test.report.skipped-labels -->
- golden の不一致・古い golden・新しい経路・探索に現れない golden の一覧。 <!-- rule: cli-test.report.golden -->
- **流れの答え**：本流でない流れに答えた経路では、答えの列に、答えを読まない停止点も名前で入れ、本流でない流れのものの前に `[fiber N] ` を付ける（`main::start#ask` の前に時間切れになった経路なら、`[fiber 1] main::timer#w, 1`）。 <!-- rule: cli-test.report.fiber-answers -->
- `--json` のときは、上の代わりに、次の形の JSON を 1 つ出す（診断・知らせは、標準エラーのまま）。答えの列は、`answer` の行の、`answer ` の後ろの文字列の配列。オブジェクトのキーの順に、意味はない（並びは、仕様で決めない）。 <!-- rule: cli-test.report.json -->

```json
{
  "states": 120,
  "seeds_skipped": 0,
  "truncated": false,
  "paths": [{ "name": "wake", "seed": 0, "answers": ["#wake"] }],
  "errors": [{ "seed": 0, "answers": ["#sleep"], "code": "key_not_found", "args": { "key": "x" },
               "module": "main", "label": "bad_end", "line": 12 }],
  "warnings": [{ "seed": 0, "answers": ["#skip"], "code": "image.slot_empty",
                 "args": { "command": "image::move", "slot": "partner" },
                 "module": "main", "label": "start", "line": 11 }],
  "unanswered": [{ "seed": 0, "answers": [], "stop": "main::start#ask", "command": "game::ask", "reason": null }],
  "dead_ends": [{ "seed": 0, "answers": ["#trap"], "at": "main::trap#spin" }],
  "unreached_stops": ["main::secret#s1"],
  "unchosen_options": [],
  "unreached_labels": ["main::secret"],
  "skipped_labels": ["main::tidy"],
  "golden": { "mismatched": [], "stale": [], "new": ["wake"], "unexplored": [], "written": [], "removed": [] },
  "tests": [{ "name": "main::hit_counts", "ok": true },
            { "name": "main::walks", "ok": true, "frames": 1200 },
            { "name": "main::toggle_corner", "ok": false, "code": "assertion_failed",
              "args": { "condition": "b[0]", "message": "左上がつく" }, "module": "main", "line": 30 }]
}
```

- `errors[]`・`warnings[]`・`unanswered[]`・`dead_ends[]`・`paths[]` は、経路を停止点ごとに並べた `path` も持つ（上の例では省いた）。形は [6.27](27-verify.md) の `path` と同じ。最後の要素の `at` は、`errors`・`warnings` ではエラー・警告の出たラベル（`モジュール::ラベル`。ラベルの外ならモジュール名）、`unanswered` では `stop`、`dead_ends` では `at` と同じ、`paths` では空の文字列（終わり）。 <!-- rule: cli-test.json.sorted -->
- `tests[]` の `frames` は、進めたフレームの数で、ラベルのテストにだけある。 <!-- rule: cli-test.json.frames -->
- `--graph` のときは、`graphs` を加える。形は [6.27](27-verify.md) の `graphs` と同じ。 <!-- rule: cli-test.json.graph -->

### HTML の報告

- `--html` のファイルには、1 つの HTML の文書（外のファイルを読まない）を書く。中身は、結果の要約、テストごとの結果、golden の不一致（違う所の前後）・古い golden・新しい経路・探索に現れない golden、ラベルの図に着いた所を重ねた図（[6.31](31-diagram.md) の `coverage`）、選ばれなかった選択肢、エラー・答えられない停止点・進行不能の経路の図（[6.31](31-diagram.md) の `path`）、終わりまで進んだ経路の一覧、状態のつながりの図（[6.31](31-diagram.md) の `states`。状態が 200 個以下の種だけ）。図は SVG で埋め込む。 <!-- rule: cli-test.html.single-document -->
- **持たないもの**：中身の細かな作り（見出し・並び・色）は定めない。
- テストや探索が失敗しても書く。コンパイルエラーや、探索を始められないときは書かない。ファイルに書けないときは、`html-write-failed` を出して、終了コード 1。 <!-- rule: cli-test.html.written-on-failure -->

### 終了コード

| 終了コード | 場合 |
| --- | --- |
| 0 | 下の 1 に当たらない |
| 1 | コンパイルエラー。ファイルを読めない・書けない。失敗したテストがある。エラーの経路・コマンドの警告が出た経路・答えられない停止点がある。golden の不一致・古い golden がある。`--require-coverage` で、着かなかった停止点・選ばれなかった選択肢・入らなかったラベル・進行不能の状態がある、または打ち切った |
| 2 | 引数の誤り（[6.9](09-exit-codes.md)） |

- `--update` でも、エラーの経路・警告が出た経路・答えられない停止点があれば、golden を書いたうえで、終了コード 1。 <!-- rule: cli-test.update.not-for-failures -->
- **起動ファイルがないとき**（`<台本>` も `modules.entry` もなく、`yomi.toml` がある）：`check` の起動ファイルなしの検査（[6.4](04-check.md)）と同じくコンパイルし、エラーがあれば終了コード 1。なければテストを走らせ（上の「テスト」）、探索せず、探索を飛ばした旨を標準出力に 1 行出して、終了コードは失敗したテストがあれば 1、なければ 0（`--json` のときは、上の形で `states` が 0・配列が空・`golden` の配列が空のものに、`"skipped": true` を足して出す。`--graph` なら `graphs` は空の配列。`--html` の報告は、要約とテストの結果だけ）。golden は比べず、書かない。 <!-- rule: cli-test.no-entry -->
