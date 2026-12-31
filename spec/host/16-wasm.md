# 16. Web 向けの API（`yomi-wasm`）

ブラウザ・Node.js（WebAssembly）から、台本の検査・整形・コンパイル・実行・セーブ・ロードを行うための JS API。wasm32-unknown-unknown 向けに wasm-bindgen で作る。npm のパッケージ（ES モジュール）として使う。中には、`yomi-core`（feature `messages`・`editor`・`fmt`・`json`・`dev`）・`yomi-std`・`yomi-present`・`yomi-sketch`・`yomi-ui` のすべてのパッケージと、`yomi-store` の `store`（[packages/store.md](../packages/store.md)）が入る。

```ts
import init, { Yomi } from "yomi-wasm";

await init();
const decls = JSON.stringify({
  format: "yomi-decls", version: 3,
  commands: [{ name: "ui::say", kind: "stop", params: [{ name: "text", type: "str" }], returns: null }],
});
const yomi = new Yomi({ lang: "ja", decls });
const sources = [{ name: "main", text: "label start {\n  @ui::say(\"こんにちは\")\n}\n" }];
const program = yomi.compile(sources);
const run = program.start();
let step = run.next();                      // { kind: "stop", command: "ui::say", args: ["こんにちは"], id: null, position: {…} }
const bytes = run.save();                   // Uint8Array
run.resume(null);
step = run.next();                          // { kind: "end" }
```

## 16.1 Web で使えるクレート

- wasm32-unknown-unknown で動くことを保証するのは、`yomi-core`・`yomi-std`・`yomi-present`・`yomi-sketch`・`yomi-ui`・`yomi-store`（`SqliteStore` を含む）・`yomi-runs`・`yomi-wasm`。 <!-- rule: wasm.supported-crates -->
- **ホストの責務**：wasm32-unknown-unknown では、`std::time::SystemTime::now` が使えない。時計は、ホストが渡す（`VmConfig::clock`。[1.9](01-execution/09-limits.md#19-実行の上限)。`yomi-runs` は `Runs::clock`。[12-runs.md](12-runs.md)）。`yomi-wasm` は、JS の `Date.now()` を渡す。
- **持たないもの**：`yomi-otel`・`yomi-cli`・`yomi-bevy` は、Web では保証しない。

## 16.2 値の形

- Yomi の値は、`Value::to_json` と同じ書き方（[2.8a](02-registry.md#28a-宣言ファイルを足すadd_decls)）の JSON を、`JSON.parse` した JS の値で渡す（`int`・`float` は数、`str` は文字列、`bool` は真偽、`list` は配列、`unit` は `null` など）。 <!-- rule: wasm-value.json -->
- JS から渡す値（停止型コマンドの戻り値・ラベルの引数）は、その型で `value_from_json` と同じ規則で読む。読めなければ、`YomiError`（[16.6](#166-yomierror)）を投げる。 <!-- rule: wasm-value.from-js -->
- **補足**：`int` は JS の数で渡すので、±2^53 − 1 を超える値は正確に表せない（JS の数に丸められる）。

## 16.3 `Yomi`

```ts
new Yomi(options?: { lang?: string; decls?: string; dialects?: Record<string, string> })
```

- `dialects` は、方言の名前から変換のモジュールの名前への表（[20-dialects.md](20-dialects.md) の `CompileOptions::dialect`。不安定）。`check`・`compile`・`format`・エディタ向けの問い合わせのすべてに効く。登録表は、パッケージ `dialect`（[20.2](20-dialects.md#202-パッケージ-dialect)）を持つ。 <!-- rule: wasm-options.dialects -->
- `lang` は、文面の言語のタグ（[15.1](15-messages.md#151-lang) の `Lang::from_tag`。既定は `"en"`）。 <!-- rule: wasm-options.lang -->
- `decls` は、ホストのコマンド・変数・型の宣言ファイル（JSON。[2.8](02-registry.md#28-宣言ファイル)）。組み込みのパッケージ（16 冒頭）を登録したあとに `add_decls`（[2.8a](02-registry.md#28a-宣言ファイルを足すadd_decls)）で足す。足した停止型のコマンドは、JS が `Run.resume` で答える。副作用型・問い合わせ型のコマンドは、[2.8a](02-registry.md#28a-宣言ファイルを足すadd_decls) の代わりの関数（戻り値の型の初期値を返す）で動く。宣言の誤りは `YomiError` を投げる。 <!-- rule: wasm-options.decls -->

| メソッド | 内容 |
| --- | --- |
| `check(sources: Source[]): Diagnostic[]` | コンパイルして、すべての診断（エラーと警告）を返す |
| `compile(sources: Source[]): Program` | コンパイルする。エラーがあれば、`YomiError`（`diagnostics` にすべての診断）を投げる。警告は `Program.warnings` |
| `format(sources: Source[], name: string): string` | `name` の台本を整形した結果（[language/15-format.md](../language/15-format.md)）。方言のファイルは変換の `format`（[20.5](20-dialects.md#205-整形)）で、整形しないときは元の文字列。整形できなければ `YomiError` |
| `report(sources: Source[], options?: { start?: string; maxStates?: number }): Report` | 品質の確認をまとめて行い、総合の判定と項目ごとの状態を返す（[16.4a](#164a-yomireport)） |
| `dialectLower(sources: Source[], name: string): DialectLowered \| null` | 方言のファイル `name` の変換の結果（[20.7a](20-dialects.md#207a-変換の結果)）。方言のファイルでなければ `null`。変換できなければ `YomiError`（`kind` は `"compile"`）。`DialectLowered` は `{ core: string; lines: number[]; spans: { coreLine, coreCol, coreLen, line, col, len }[]; problems: { line, col, severity: "error" \| "warning", message, fixes: { title: string; edits: { line, col, len, text }[] }[] }[]; mappingErrors: string[] }`。桁は文字（書記素クラスタ）で数える。`mappingErrors` は `mapping_errors` の誤りを表す文（`lang` の言語。`Messages::dialect_mapping_error`） |
| `dialectTokens(sources: Source[], name: string): DialectToken[]` | 方言のファイル `name` の色付けの区間（[20.6](20-dialects.md#206-色付け)）。`DialectToken` は `{ line: number; col: number; len: number; kind: "keyword" \| "name" \| "str" \| "number" \| "operator" \| "comment" }` |
| `setLang(lang: string)` | 文面の言語を替える（診断の文面と、補完・ホバーのコマンド・型・組み込みのメソッドの説明。[19-reference.md](19-reference.md)） |

- `Source` は `{ name: string; text: string; kind?: "core" | "script" | "dialect"; dialect?: string }`。`kind` が `"dialect"` のときは、`dialect` に方言の名前を書く（なければ `YomiError`。`kind` は `"compile"`）。`name` はモジュールの名前（`main`・`story::ch1` など）。`kind` は、ファイルの種類（`.yomi` が `"core"`、`.script.yomi` が `"script"`。既定は `"core"`。[language の 9.2](../language/09-modules/02-file-kinds.md)）。 <!-- rule: wasm-types.source -->
- `Diagnostic` は `{ severity: "error" | "warning"; code: string; message: string; module: string; line: number; col: number }`。`code` は診断コードの名前、`message` は [15.2](15-messages.md#152-messages) の `diagnostic` の文面。`line`・`col` は 1 から数え、`col` は文字（Unicode のスカラー値）で数える。 <!-- rule: wasm-types.diagnostic -->

## 16.4 `Program`

| メンバー | 内容 |
| --- | --- |
| `warnings: Diagnostic[]` | コンパイルの警告 |
| `start(options?: { seed?: number; start?: string; label?: string; args?: unknown[]; recordFibers?: boolean }): Run` | 実行を作る。`recordFibers` は、`Run.fiberEvents` に記録するか（`VmConfig::record_fibers`。既定は `false`）。`label` を渡せば、開始ラベルを持たない VM で `start_label(label, args)` を呼ぶ（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）。渡さなければ、開始のラベル（`start`。既定は `"start"`。複数のモジュールでは `"main::start"` のように書く）から。`seed` は乱数の種（既定は `VmConfig` の既定） |
| `load(bytes: Uint8Array, options?: { seed?: number; start?: string; recordFibers?: boolean }): Run` | セーブから実行を作る（[04-save/](04-save/README.md) のロード）。失敗すれば `YomiError`（文面は [15.2](15-messages.md#152-messages) の `load_error`） |
| `storeMigrate(steps: string[])` | 保存先の表を作る・変える（`SqliteStore::migrate`。[packages/store.md](../packages/store.md)） |
| `storeExport(): Uint8Array` | 保存先の中身（SQLite のファイルのバイト列。`Store::snapshot`） |
| `storeImport(bytes: Uint8Array)` | 保存先の中身を、`storeExport` のバイト列で置き換える。読めなければ `YomiError`（`kind` は `"store"`） |
| `tests(): string[]` | テストの `fn` とラベルのパスの一覧（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) の `Program::tests`） |
| `runTests(filter?: string, recordings?: Record<string, string>): TestResult[]` | テストを走らせる（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ) の手順。`filter` があれば、パスにその文字列を含むものだけ）。`recordings` は、`play::recorded` の名前から記録のファイルの文字列への対応（[packages/play.md](../packages/play.md)）。`TestResult` は `{ name: string; ok: boolean; frames?: number; error?: { message: string; code: string; module: string \| null; line: number \| null } }`。`frames` は、ラベルのテストが進めたフレームの数。`message` は `Yomi` の `lang` の文面（[15.2](15-messages.md#152-messages) の `vm_error`） |
| `labelGraph(): LabelGraph` | ラベルの宣言（[13.7](13-source-map.md#137-ラベルfn-の宣言の一覧programunits) で `kind` が `Label` のもの）と遷移（同 [13.9](13-source-map.md#139-ラベルの遷移の一覧programlabel_transitions)）の一覧を返す。`LabelGraph` は `{ nodes: { module: string; name: string; line: number; col: number }[]; edges: { module: string; label: string; toModule: string; toLabel: string; kind: "jump" \| "call" \| "spawn"; line: number; col: number }[] }`。`line`・`col` は 1 から数え、`col` は文字（Unicode のスカラー値）で数える |

- `Program` は、作った `Yomi` の登録表を写して持つ。`Yomi` を捨てても使える。 <!-- rule: wasm-program.registry-copy -->
- **保存先**：`Program` は、メモリの SQLite の保存先（`SqliteStore::open_in_memory`）を 1 つ持ち、その `Program` から作ったすべての `Run` の `store` の停止点に答える。`Run.next` は、`store` の停止点で止まらずに進む（JS は答えない）。保存先は、セーブに入らない（[packages/store.md](../packages/store.md)）。残すには、`storeExport` のバイト列を JS が保存し（IndexedDB など）、次に `storeImport` で戻す。読み出しの失敗は、`next` が `YomiError`（`kind` は `"store"`、`code` は `store::ErrorKind` の名前）を投げる（実行は止まったまま）。 <!-- rule: wasm-program.store -->

## 16.4a `Yomi.report`

[`yomi report`](06-cli/34-report.md) と同じ判定を、渡した台本だけで行う。台本を書いている間に、繰り返し呼ぶことを想定する。

```ts
interface Report { verdict: Status; states: number; labels: Label[]; checks: Check[] }
interface Label { name: string; reached: boolean; stops: number; reachedStops: number }
interface Check {
  name: "check" | "format" | "tests" | "paths" | "coverage" | "contracts";
  status: Status;
  counts: Record<string, number>;
  reason?: "checkFailed" | "noStart" | "noTests" | "noContracts" | "notExplored";
  problems: Problem[];
}
interface Problem { kind: string; status: Status; name?: string; message?: string; module: string | null; line: number | null }
type Status = "pass" | "attention" | "fail" | "none";
```

| 引数 | 内容 |
| --- | --- |
| `start` | 探索を始めるラベル。既定は `Program.start` と同じ |
| `maxStates` | 探索で調べる状態の数の上限。既定は `ExploreConfig` と同じ（[8.1](08-test.md#81-探索の-api)） |

- `checks` は、いつも 6 つを上の順に出す。旧版のセーブと、契約のファイル・golden は確かめない（`yomi report` を使う）。 <!-- rule: wasm-report.six-items -->
- 状態と総合の判定の規則は、[6.34](06-cli/34-report.md) の表と同じ。`check` が失敗したら、残りは動かさず `none`（`reason` は `checkFailed`）。 <!-- rule: wasm-report.verdict -->
- 開始のラベルがない台本（関数だけのライブラリなど）は、`paths`・`coverage`・`contracts` を `none`（`noStart`）にする。 <!-- rule: wasm-report.no-start -->
- `reason` は、`none` のときだけある。 <!-- rule: wasm-report.reason -->
- `labels` は、台本のラベル（`モジュール::ラベル`）ごとに、探索が入ったか（`reached`）と、停止点の数・そのうち着いた数。`labelGraph` の図に重ねるのに使う。探索していなければ空。 <!-- rule: wasm-report.labels -->
- `counts` は、`check` が `errors`・`warnings`、`format` が `files`・`changed`、`tests` が `total`・`failed`、`paths` が `states`・`paths`、`coverage` が `labels`・`reachedLabels`・`skippedLabels`（中を探索しなかったラベル。`#[explore(skip)]`）・`stops`・`reachedStops`、`contracts` が `broken`。`none` のときは空。 <!-- rule: wasm-report.counts -->
- `problems` は見る所の全部。`message` は `lang` の文面、`module`・`line` は台本の場所（分からなければ `null`）。`kind` と項目の対応は次のとおり。 <!-- rule: wasm-report.problems -->

| `kind` | 項目 | 内容 |
| --- | --- | --- |
| `diagnostic` | `check` | 診断。`name` はコード、`message` は文面 |
| `unformatted` | `format` | 整形が要る台本。`name` はモジュール |
| `formatFailed` | `format` | 整形できない台本。`name` はモジュール、`message` は理由 |
| `test` | `tests` | 失敗したテスト。`name` はテストのパス、`message` は理由 |
| `error` | `paths`・`contracts` | 実行時エラー。`name` はコード、`message` は文面 |
| `unanswered` | `paths` | 答えられない停止点。`name` は停止点の名前 |
| `deadEnd` | `paths` | 終わりへ進めない状態。`name` は停止点の名前 |
| `truncated` | `paths`・`contracts` | 探索を打ち切った |
| `label`・`stop`・`option` | `coverage` | 入らなかったラベル・着かなかった停止点・選ばれなかった選択肢。`name` はその名前 |

- 停止点の答えの候補は、標準のパッケージは `test_answers`（[8.4](08-test.md#84-標準パッケージの答え)）、ホストのコマンドは `answers_by_type`（[8.4](08-test.md#84-標準パッケージの答え)）。`store` には、空のメモリの保存先が答える。 <!-- rule: wasm-report.answers -->
- **補足**：台本の無限ループなどで長くかかることがある。画面を止めないように、Worker で呼ぶ。

## 16.5 `Run`

| メソッド | 内容 |
| --- | --- |
| `next(options?: { omitArgs?: string[] }): Step` | 次の停止点まで進める（`run`）。停止中（ロードの直後など）なら、進めずにいまの停止点を返す。`omitArgs` に名前のあるコマンドの停止は、`args` を空の配列にする（値の変換を省く。図形を `shapes` で読むときなど） |
| `resume(value: unknown)` | 停止型コマンドの戻り値を渡す（`resume(Input::Return)`）。値は、コマンドの戻り値の型で読む（[16.2](#162-値の形)） |
| `waiting(options?: { omitArgs?: string[] }): Step[]` | 答えを待っている停止をすべて返す（`Vm::waiting`。[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）。それぞれ `next` の `kind: "stop"` と同じ形で、止まった順。`omitArgs` も `next` と同じ。停止中でなければ空 |
| `elapse(seconds: number): boolean` | `flow::wait` で待つすべての流れの時間を `seconds` 秒進め、時間が来たものに、残りの短い順に答える（[packages/flow.md](../packages/flow.md)。待った時間はセーブに入る）。答えたものがあれば `true`（`next` で進める）。ほかの停止点には答えない |
| `shapes(fiber: number): { data: Float64Array; strings: string[] } \| null` | 流れ `fiber` が待っている `frame::next` の図形を、数の配列で返す（[16.5a](#165a-図形の配列)）。`frame::next` で待っていなければ `null` |
| `ui(width: number, height: number, tick: object \| null, measure?: (text, size, font, maxWidth, lineHeight) => { w, h } \| null): { shapes, event, action, cues } \| null` | パッケージ `ui`（[packages/ui.md](../packages/ui.md)）の木を、幅 `width`・高さ `height` の画面に置き、1 フレーム分の入力を渡す（`UiView::advance`。毎フレーム呼ぶ）。`tick` は `frame::Tick` の形で、`frame::next` に渡すものと同じ（ホイールは、1 で 100 px 動く）。`null` なら描くだけ。`measure` は、ページが描くフォントで文字の大きさを返す関数（ないか、`null` を返せば見積もり。`font`・`maxWidth` は、なければ `undefined`）。`shapes` は `shapes(fiber)` と同じ形で、文字を入力している間は `Ime` を含む。`event` は `ui::show`・`ui::frame` の答え `{ fiber, value }`（`resumeFiber(fiber, value)` に渡す。`ui::frame` では、`tick` を渡すたびにある）か `null`、`action` は重ねた木で押した部品の `ui::action` の名前か `null`、`cues` は合図（`UiCue`）の名前の配列（`"hover"`・`"focus"`・`"press"`・`"change"`・`"open"`・`"back"`）。見せている木も重ねた木も知らせもなければ `null`。見た目は `ui::theme` のもの |
| `fibers(): FiberInfo[]` | 生きている流れ。本流が先、あとは番号の順（`Vm::fibers`・`fiber_info`・`fiber_state`。[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）。`FiberInfo` は下 |
| `fiberEvents(): FiberEvent[]` | 直前の `next` の間に始まった流れと終わった流れを、起きた順に返す（`Vm::fiber_events`）。`recordFibers` で作った実行だけ。`next` が例外を投げたあとも読める。`FiberEvent` は下 |
| `failedFibers(): { fiber, code, message, module, label, line }[]` | 直前の `next` の間に、実行時エラーで終わった流れ（[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）。`next` が例外を投げたあとも読める |
| `commandWarnings(): { fiber, code, message, module, label, line }[]` | 直前の `next` の間にコマンドが残した警告（[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）。`next` が例外を投げたあとも読める |
| `resumeFiber(fiber: number, value: unknown)` | 流れ `fiber` の停止型コマンドに戻り値を渡す（`resume_fiber`）。値は、そのコマンドの戻り値の型で読む |
| `save(): Uint8Array` | いまの停止点のセーブ（[04-save/](04-save/README.md)） |
| `reload(program: Program): { resolvedBy: string }` | 編集したソースからコンパイルした `program` に差し替え、止まっている位置・変数・呼び出しの段を保つ（`Vm::reload_shared`。[4.10](04-save/10-hot-reload.md)）。`resolvedBy` は位置の解決（`"id"`・`"hash"`・`"similar"`・`"gap"`・`"labelStart"`。[4.6](04-save/06-load.md) の `ResolvedBy`）。差し替えられなければ、実行を元のまま残して `YomiError`（`kind` は `"reload"`、`code` は `not_stopped`・`position_lost` か、ロードのエラーのコード）を投げる |
| `startLabel(label: string, args?: unknown[])` | 待機中に、ラベルを始める（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)） |
| `callFn(name: string, args?: unknown[]): unknown` | `fn` を呼んで値を返す（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)） |
| `isIdle(): boolean` | 待機中か |
| `free()` | すぐに解放する（wasm-bindgen の決まり。呼ばなくても、JS の GC で解放される） |

`Step` は次のどれか。

```ts
{ kind: "stop"; command: string; args: unknown[]; id: string | null; position: { module: string; label: string; line: number; col: number }; fiber: number }
{ kind: "end" }
{ kind: "returned"; value: unknown }
```

```ts
type FiberInfo = {
  fiber: number; parent: number | null; module: string; label: string; arm: boolean;
  state: "running" | "ready" | "stopped" | "joining" | "receiving" | "sending" | "selecting";
  target: number | null;   // 待つ相手。`joining` では流れ、`receiving`・`sending` ではチャネルの番号
  command: string | null;  // `stopped` のときの、止まっているコマンドと行
  line: number | null;
};
type FiberEvent =
  | { kind: "started"; fiber: number; parent: number; module: string; label: string; arm: boolean }
  | { kind: "ended"; fiber: number; how: "returned"; value: unknown }
  | { kind: "ended"; fiber: number; how: "cancelled" }
  | { kind: "ended"; fiber: number; how: "failed"; code: string };
```

- `command` はコマンドの名前、`id` は行末の安定 ID、`position` は停止点の位置（[13-source-map.md](13-source-map.md) の `Vm::stop_position_of`）、`fiber` は止まった流れの番号（本流は 0。[language の 11.4](../language/11-stops-fibers/04-fibers.md)）。 <!-- rule: wasm-run.stop -->
- 実行時エラーは `YomiError`（文面は [15.2](15-messages.md#152-messages) の `vm_error`）を投げる。そのあとの `Run` は、セーブ・ロード以外に使えない（[01-execution/](01-execution/README.md) と同じ）。 <!-- rule: wasm-run.runtime-error -->

## 16.5a 図形の配列

`Run.shapes` の `data` は、描く順に並べた命令の列。命令は「命令の番号、値の数、値…」と並ぶ。知らない番号は、値の数だけ飛ばす。番号と値の並びは変えず、足すときは後ろに足す。図形の意味は [packages/gfx.md](../packages/gfx.md)。

| 番号 | 図形 | 値 |
| --- | --- | --- |
| 1 | `Clear` | 色 |
| 2 | `Circle` | x, y, 半径, 塗りと線 |
| 3 | `Ellipse` | x, y, 横の半径, 縦の半径, 塗りと線 |
| 4 | `Rect` | x, y, 幅, 高さ, 塗りと線 |
| 5 | `Line` | x1, y1, x2, y2, 線 |
| 6 | `Polyline` | 線, 点の x, y の繰り返し |
| 7 | `Polygon` | 塗りと線, 点の x, y の繰り返し |
| 8 | `Bezier` | 始点・制御点 2 つ・終点の x, y, 線 |
| 9 | `Arc` | 中心の x, y, 半径, 始まりの角, 終わりの角, 線 |
| 10 | `Path` | 塗りと線, 塗り方（0 は `NonZero`、1 は `EvenOdd`）, 区間の繰り返し |
| 11 | `Text` | 文字列, フォント, x, y, 大きさ, 色, 基準の位置（0〜8。`TopLeft`・`Top`・`TopRight`・`Left`・`Center`・`Right`・`BottomLeft`・`Bottom`・`BottomRight` の順）, 折り返す幅, そろえ（0 は `Start`、1 は `Center`、2 は `End`）, 行の高さ |
| 12 | `Image` | 名前, x, y, 幅, 高さ, `src` の x, y, 幅, 高さ, `slice` の左, 上, 右, 下, `tint` の色, `alpha` |
| 13・14 | `Group` の始まり・終わり | 始まり：x, y, 回転, 横の倍率, 縦の倍率。終わり：なし |
| 15・16 | `Clip` の始まり・終わり | 始まり：x, y, 幅, 高さ。終わり：なし |
| 17 | `Ime` | x, y |

- 「色」は r, g, b, a の 4 つ（0.0〜1.0）。「線」は色, 太さ, 端（0 は `Butt`、1 は `Round`、2 は `Square`）, 角（0 は `Round`、1 は `Miter`、2 は `Bevel`）の 7 つ。「塗りと線」は、塗りの色と線の 11。 <!-- rule: wasm-shapes.color-and-stroke -->
- `Path` の区間は、種類（0 は `MoveTo`、1 は `LineTo`、2 は `QuadTo`、3 は `CubicTo`、4 は `ArcTo`、5 は `Close`）に続けて、その点と数。 <!-- rule: wasm-shapes.path -->
- 文字列・フォント・画像の名前は、`strings` の番号。 <!-- rule: wasm-shapes.strings -->
- ない値（塗らない、線を引かない、`None`）は、その場所のすべてが `NaN`。 <!-- rule: wasm-shapes.missing-values -->
- 指定していない塗り・線・文字の色は、既定の見た目（白で塗る、太さ 1 の白い線、白い文字）にしてある。 <!-- rule: wasm-shapes.unset-paint -->

## 16.6 `YomiError`

- 投げる値は `Error` の派生で、`name` が `"YomiError"`。`message` は文面、`kind` は `"compile" | "decls" | "format" | "value" | "runtime" | "load" | "rename" | "store"`。 <!-- rule: wasm-error.shape -->
- `kind` が `"compile"` のときは `diagnostics: Diagnostic[]`、`"runtime"`・`"load"` のときは `code: string`（実行時エラー・ロードのエラーの種類の名前）を持つ。`"load"`・`"reload"` で `code` が `position_lost` のとき、`locals: string[]` に、戻せなかった変数の名前を持つことがある（[4.8](04-save/08-errors.md)）。`"store"` のときは、`storeMigrate` の失敗を除いて `code: string`（`store::ErrorKind` の名前）を持つ。 <!-- rule: wasm-error.kinds -->

- **補足**：Yomi の不具合（パニック）は `YomiError` にならない。パニックの文面と場所を `console.error` に書き（最初の `new Yomi` で設定する）、JS には WebAssembly の `RuntimeError` が投げられる。その後、そのインスタンスは使えない。

## 16.6a エディタ向けの問い合わせ

`Yomi` のメソッドで、[17-editor.md](17-editor.md) の問い合わせを使う。`sources` は [16.3](#163-yomi) の `Source[]`、`name` は問い合わせる台本の名前、`line`・`col` は位置（1 から数え、`col` は文字で数える。[16.3](#163-yomi) の `Diagnostic` と同じ）。`Yomi` は解析の結果を持ち、`sources` が前の呼び出しと同じなら使い回す（[17.2](17-editor.md#172-workspace) の `set_sources`）。

| メソッド | 内容 |
| --- | --- |
| `complete(sources, name, line, col): CompletionItem[]` | 補完の候補（[17.3](17-editor.md#173-補完)） |
| `hover(sources, name, line, col): string \| null` | ホバーの説明（Markdown。[17.4](17-editor.md#174-ホバー)） |
| `signatureHelp(sources, name, line, col): SignatureHelp \| null` | 引数の案内（[17.5](17-editor.md#175-引数の案内)） |
| `inlayHints(sources, name, fromLine, toLine): InlayHint[]` | 行 `fromLine..=toLine` のインレイヒント（[17.6](17-editor.md#176-インレイヒント)） |
| `definition(sources, name, line, col): Location \| null` | 宣言（[17.7](17-editor.md#177-定義参照名前の変更)） |
| `references(sources, name, line, col, includeDeclaration?: boolean): Location[]` | 使われている場所（既定は宣言を含めない） |
| `prepareRename(sources, name, line, col): Range \| null` | 名前を変えられる範囲 |
| `rename(sources, name, line, col, newName: string): Edit[]` | 名前を変える編集。変えられなければ `YomiError`（`kind` は `"rename"`、文面は [15.2](15-messages.md#152-messages) の `rename_error`） |
| `highlights(sources, name, line, col): Range[]` | 同じ台本の中の、宣言と使われている場所 |
| `outline(sources, name): OutlineItem[]` | 宣言の木（[17.8](17-editor.md#178-宣言の木ワークスペースの検索)） |
| `workspaceSymbols(sources, query: string): WorkspaceSymbol[]` | 最上位の宣言の検索（[17.8](17-editor.md#178-宣言の木ワークスペースの検索)） |
| `codeActions(sources, name): CodeAction[]` | `name` の診断（`check` と同じもの）に対する修正と、安定 ID を足す編集（[17.9](17-editor.md#179-コードアクション)） |
| `dialectActions(sources, name, line, col): CodeAction[]` | 方言のファイル `name` の位置で、変換の `actions` が返す書き換え（[17.9](17-editor.md#179-コードアクション)、[20.4a](20-dialects.md#204a-エディタの問い合わせ)）。方言のファイルでなければ空 |

- 方言のファイル（[20-dialects.md](20-dialects.md)）にも答える（[20.4a](20-dialects.md#204a-エディタの問い合わせ)）。 <!-- rule: wasm-editor.dialects -->
- `Pos` は `{ line: number; col: number }`、`Range` は `{ start: Pos; end: Pos }`、`Location` は `{ source: string; range: Range }`、`Edit` は `{ source: string; range: Range; text: string }`。 <!-- rule: wasm-editor.pos-range -->
- `CompletionItem` は `{ label: string; kind: string; detail: string | null; documentation: string | null; replace: Range | null }`。`kind` は [17.3](17-editor.md#173-補完) の `CompletionKind` の名前を小文字始まりのキャメルケースにしたもの（`"keyword"`・`"module"`・`"fn"`・`"identity"` など）。 <!-- rule: wasm-editor.completion-item -->
- `SignatureHelp` は `{ label: string; documentation: string | null; params: string[]; active: number }`。 <!-- rule: wasm-editor.signature-help -->
- `InlayHint` は `{ line: number; col: number; label: string; kind: "parameter" | "type" | "rounded" }`。 <!-- rule: wasm-editor.inlay-hint -->
- `OutlineItem` は `{ name: string; kind: string; detail: string; range: Range; children: OutlineItem[] }`、`WorkspaceSymbol` は `{ name: string; kind: string; location: Location }`。`kind` は `SymbolKind` の名前を小文字始まりにしたもの（`"label"`・`"fn"`・`"struct"` など）。 <!-- rule: wasm-editor.outline-item -->
- `CodeAction` は `{ title: string; kind: "replace" | "fix" | "addId" | "addMissingArms" | "addAllIds" | "dialect"; diagnostic: Diagnostic | null; edits: Edit[]; preferred: boolean }`。`fix` は、`yomi fix`（[06-cli/25-fix.md](06-cli/25-fix.md)）と同じ直し。`title` は [15.2](15-messages.md#152-messages) の `code_action` の文面（`fix` はコードごとの直しの中身、`dialect` は変換の決めた名前）。 <!-- rule: wasm-editor.code-action -->

## 16.7 対象外

- **持たないもの**：副作用型・問い合わせ型のコマンドを JS の関数で実装すること（[16.3](#163-yomi) の代わりの関数で動く）。
- **持たないもの**：本文の差し替え（[05-texts.md](05-texts.md)）・永続データ（[04-save/](04-save/README.md)）・デバッグ（[09-debug.md](09-debug.md)）・探索の経路の一覧（[08-test.md](08-test.md)。判定と見る所は [16.4a](#164a-yomireport)）。
