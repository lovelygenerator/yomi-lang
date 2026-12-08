## 10.4 メッセージ

| メッセージ | 向き | 内容 |
| --- | --- | --- |
| `YomiCommand { runner: Entity, command: String, args: Vec<Value>, id: Option<String> }` | 台本 → ゲーム | 停止型コマンドの呼び出し。`id` は停止点の安定 ID |
| `YomiResume { runner: Entity, input: Input }` | ゲーム → 台本 | 止まっている実行を再開する。`input` は `Input::Return(値)`（host/01-execution.md）。止まっていない実行への `YomiResume` は無視する（`warn!` を出す）。値の型が合わなければ、実行時エラー（`YomiFailed`） |
| `YomiEvent { runner: Option<Entity>, name: String, data: String }` | ゲーム → 台本 | `event::wait` へ届けるイベント。`runner` が `None` なら、`name` を待っているすべての実行へ。`Some` なら、その実行だけへ |
| `YomiEnded { runner }` | 台本 → ゲーム | 実行が終わった |
| `YomiReturned { runner, value: Value }` | 台本 → ゲーム | `start_label` で始めたラベルが末尾に着いた（10.3a）。`value` は戻り値（ないときは `Value::Unit`） |
| `YomiFailed { runner, error: String }` | 台本 → ゲーム | 実行時エラーで止まった（メッセージは、診断と同じ文面） |
| `YomiDiagnostics { program: String, diagnostics: Vec<Diagnostic> }` | プラグイン → ゲーム | コンパイルの診断（10.2）。`program` は、既定のプログラムでは空 |
| `YomiAddProgram { name: String, paths: Vec<String> }` | ゲーム → プラグイン | 名前つきのプログラムを足す（10.2a） |
| `YomiProgramAdded { program: String, result: Result<(), String> }` | プラグイン → ゲーム | `YomiAddProgram` の結果（10.2a） |
| `YomiReloaded { runner, result: Result<(), String> }` | プラグイン → ゲーム | 差し替えの結果（10.7） |
| `YomiLoaded { runner, result: Result<(), String> }` | プラグイン → ゲーム | `YomiRunner::load` の結果（10.8） |
| `YomiSetTexts { runner: Entity, texts: Option<Handle<YomiTexts>> }` | ゲーム → 台本 | 本文の差し替え表を切り替える。`None` は原文（10.10） |
| `YomiTextsApplied { runner, result: Result<(), String> }` | プラグイン → ゲーム | `YomiSetTexts` の結果（10.10） |
| `YomiAudioCue { runner, cue }`・`YomiImageCue { runner, cue }`・`YomiScreenCue { runner, cue }` | 台本 → ゲーム | 標準パッケージの合図（10.6） |

- `Value`・`Input`・`Diagnostic` は、`yomi_core` の型をそのまま使う。
- `YomiResume` は、停止中の `YomiCommand` に対して**1 回だけ**出す。メッセージは、Bevy の規則で、2 フレームで捨てられるので、ゲームは、毎フレーム読むシステムで受ける。
