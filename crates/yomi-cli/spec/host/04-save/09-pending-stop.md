## 4.9 待っている停止点の読み出し

```rust
fn pending_stop(save: &[u8]) -> Result<Option<PendingStop>, LoadError>;
fn pending_stops(save: &[u8]) -> Result<Vec<PendingStop>, LoadError>;

struct PendingStop {
    label: String,          // 停止点を置いたラベル（"モジュール::ラベル"）
    key: Option<String>,    // "モジュール::ラベル#id"（安定 ID のない停止点・選択は None）
    command: String,        // 止まっているコマンドの名前（保存したときの登録表の名前）
    args: Vec<Value>,       // 停止の知らせの引数（原文の評価結果）
    schema_version: u32,    // セーブのスキーマの版（4.3）
    fiber: FiberId,         // 止まった流れ（language/11-stops-fibers/ の 11.4。本流は FiberId::MAIN）
    waited: Duration,       // その停止点で、ホストが記録した待った時間（host/01-execution/ の 1.4。記録がなければ 0）
}
```

- セーブから、保存した停止点で止まっているコマンドと引数を、台本・登録表・VM なしで読む。外部イベントを待つセーブ（[1.10](../01-execution/10-time-io.md)）を多く持つホストが、どのセーブを再開するかを決めるのに使う。 <!-- rule: pending-stop.read -->
- `pending_stop` が読むのは、履歴（[4.3](03-body.md)）の最後の記録である（保存した停止点の記録は、履歴の最後にある。流れが複数あるときは、最後に止まった流れの記録）。履歴を記録していない（`history_limit` が 0 の）セーブは、`Ok(None)`。 <!-- rule: pending-stop.last-record -->
- `pending_stops` は、停止点で待っているすべての流れの停止点を、止まった順（`Vm::waiting()` と同じ順）に返す。各流れについて、履歴の末尾からその流れの未再開の記録（`ret` が `None`）を読む。履歴がない、または `history_limit` で押し出された流れは含まれない（待機中のセーブは空）。 <!-- rule: pending-stop.all-flows -->
- マジック・形式の版数・チェックサム・本体の検査は、ロード（[4.2](02-structure.md)）と同じで、合わなければ `LoadError`。スキーマの検査・移行・位置の解決は、行わない。永続データを渡すと、`LoadError`（マジックが違う）。 <!-- rule: pending-stop.checks -->
- `args` は、保存したときの値である。ロードすると、永続データを読む停止点の引数は作り直される（[4.6](06-load.md)）ので、`persistent var` などで変わることがある。 <!-- rule: pending-stop.saved-args -->
