## 10.4 メッセージ

| メッセージ | 向き | 内容 |
| --- | --- | --- |
| `YomiCommand { runner: Entity, command: String, args: Vec<Value>, id: Option<String>, fiber: FiberId }` | 台本 → ゲーム | 停止型コマンドの呼び出し。`id` は停止点の安定 ID、`fiber` は止まった流れ（本流は `FiberId::MAIN`） |
| `YomiResume { runner: Entity, input: Input, fiber: FiberId }` | ゲーム → 台本 | 止まっている流れ `fiber` を再開する。`input` は `Input::Return(値)`（[host/01-execution/](../01-execution/README.md)）。止まっていない実行への `YomiResume` は無視する（`warn!` を出す）。値の型が合わなければ、実行時エラー（`YomiFailed`） |
| `YomiEvent { runner: Option<Entity>, name: String, data: String }` | ゲーム → 台本 | `event::wait` へ届けるイベント。`runner` が `None` なら、`name` を待っているすべての実行へ。`Some` なら、その実行だけへ |
| `YomiEnded { runner }` | 台本 → ゲーム | 実行が終わった |
| `YomiReturned { runner, value: Value }` | 台本 → ゲーム | `start_label` で始めたラベルが末尾に着いた（[10.3a](03-runner.md#103a-ラベルを始めるfn-を呼ぶ)）。`value` は戻り値（ないときは `Value::Unit`） |
| `YomiFailed { runner, error: String }` | 台本 → ゲーム | 実行時エラーで止まった（メッセージは、診断と同じ文面） |
| `YomiFiberFailed { runner, fiber: FiberId, error: VmError }` | 台本 → ゲーム | 本流でない流れが実行時エラーで終わった（ほかの流れと実行は続く。[1.4](../01-execution/04-run-resume.md#14-run-と-resume-の規則) の `failed_fibers`） |
| `YomiCommandWarning { runner, warning: CommandWarning }` | 台本 → ゲーム | コマンドが警告を残した（実行は続く。[1.4](../01-execution/04-run-resume.md#14-run-と-resume-の規則) の `command_warnings`） |
| `YomiDiagnostics { program: String, diagnostics: Vec<Diagnostic> }` | プラグイン → ゲーム | コンパイルの診断（[10.2](02-assets.md#102-台本のアセットとコンパイル)）。`program` は、既定のプログラムでは空 |
| `YomiAddProgram { name: String, paths: Vec<String> }` | ゲーム → プラグイン | 名前つきのプログラムを足す（[10.2a](02-assets.md#102a-実行時に足すプログラム)） |
| `YomiProgramAdded { program: String, result: Result<(), String> }` | プラグイン → ゲーム | `YomiAddProgram` の結果（[10.2a](02-assets.md#102a-実行時に足すプログラム)） |
| `YomiReloaded { runner, result: Result<(), String> }` | プラグイン → ゲーム | 差し替えの結果（[10.7](07-hot-reload.md)） |
| `YomiLoaded { runner, result: Result<(), String> }` | プラグイン → ゲーム | `YomiRunner::load` の結果（[10.8](08-save.md)） |
| `YomiSetTexts { runner: Entity, texts: Option<Handle<YomiTexts>> }` | ゲーム → 台本 | 本文の差し替え表を切り替える。`None` は原文（[10.10](10-texts.md)） |
| `YomiTextsApplied { runner, result: Result<(), String> }` | プラグイン → ゲーム | `YomiSetTexts` の結果（[10.10](10-texts.md)） |
| `YomiAudioCue { runner, cue }`・`YomiImageCue { runner, cue }`・`YomiScreenCue { runner, cue }` | 台本 → ゲーム | 演出のパッケージ（yomi-present）の合図（[10.6](06-std-packages.md)） |
| `YomiEmitted { runner, name: String, data: String }` | 台本 → ゲーム | `event::emit` で渡されたイベント（[10.6](06-std-packages.md)）。ほかの runner の `event::wait` へは届けない（届けるときは、ゲームが `YomiEvent` を出す） |

- **補足**：`Value`・`Input`・`Diagnostic` は、`yomi_core` の型をそのまま使う。
- `YomiResume` は、停止中の `YomiCommand` に対して**1 回だけ**出す。作り方は、`YomiResume::reply(&command, 値)`（その `YomiCommand` の実行と流れへ返す）・`YomiResume::with(runner, 値)`・`YomiResume::unit(runner)`（本流へ返す）。メッセージは、Bevy の規則で、2 フレームで捨てられるので、ゲームは、毎フレーム読むシステムで受ける。 <!-- rule: bevy-messages.resume-once -->
