## 4.10 ホットリロード

```rust
impl Vm {
    fn reload(&self, program: &Program) -> Result<(Vm, LoadReport), ReloadError>;
    fn reload_shared(&self, program: Arc<Program>) -> Result<(Vm, LoadReport), ReloadError>;
    fn reload_lost_locals(&self, program: &Program) -> Vec<String>;
}

enum ReloadError {
    NotStopped,                     // 停止していない
    Load(LoadError),                // 4.8 の理由で、引き継げない
    PositionLost(ResolvedBy),       // どれかの流れの位置を、保てない
}
```

- 台本を直したとき、止まっている位置・変数・コールスタックを保ったまま、新しい `Program` へ差し替える。停止中と待機中（[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）に呼べる（ほかは `NotStopped`。待機中なら、変数を移して待機中のままにする）。 <!-- rule: reload.keeps-state -->
- 新しい `Vm` は、いまの `Vm` から、停止点の位置・コールスタック・ローカル変数・`save var`・ホストが宣言した変数・パッケージの状態スライス・履歴・乱数・入ったラベルと選び済みの `once`・`persistent var`・パッケージの永続スライス・通過済みの停止点を引き継ぐ。登録表・`VmConfig`（中断のトークンを含む）は、いまの `Vm` と同じ。 <!-- rule: reload.carries -->
- 位置・フレームの解決、スキーマの検査と移行は、ロード（[4.4](04-position.md)・[4.6](06-load.md)）と同じ規則で、新しい `Program` に対して行う。保存したスキーマの版は、いまの `Vm` の `Program` のもの。`LoadPolicy` も `VmConfig` のものに従う。 <!-- rule: reload.same-rules-as-load -->
- **どれかの流れが位置を失うとき**（[4.6](06-load.md) の「位置を失ったとき」。本流でない流れが始め直し・取り消しになるときと、`Lenient` でスキーマが合わないときも含む）は、`LoadPolicy` によらず、成功にせず、`PositionLost` を返す（値は `LabelStart`）。`Vm` が変わるのは、すべての流れの位置を保てたときだけである。 <!-- rule: reload.position-lost -->
- `reload_lost_locals` は、`reload` が `PositionLost` を返すときに、戻せなかった要る変数の名前を返す（[4.8](08-errors.md) の `LoadError::locals` と同じ形）。位置を保てるときと、原因がほかのときは、空。状態をもう一度ロードするので、失敗したあとに呼ぶ。 <!-- rule: reload.lost-locals -->
- 成功した `Vm` は、必ず停止点で止まっている（`vm.current()` は `Some`）。停止点の引数は、新しい台本から作り直す（[4.6](06-load.md)）ので、本文を直したあとの内容になる。ホストは、`vm.current()` を、通常の停止点と同じに処理し直す。差し替え表を使っているホストは、新しい `Vm` に設定し直す（[5.8](../05-texts.md#58-yomi-cli-の対応)）。 <!-- rule: reload.stops -->
- `LoadReport` は、ロードのときと同じ（`resolved_by` は `Id`・`Hash`・`Similar`・`Gap` のどれか）。`Similar`・`Gap` は、本文を直した行を推した結果で、ほかの行へずれることがある。リロードは、`LoadPolicy` によらず、推した位置を受け入れる（直した結果をすぐ目で確かめられるため。セーブのロードは、`Strict` では受け入れない。[4.6](06-load.md)）。位置の指紋は、いまの `Vm` の `Program` から作る。 <!-- rule: reload.report -->
- 失敗しても、いまの `Vm` は変わらない（`&self`）。ホストは、そのまま続けられる。 <!-- rule: reload.failure-keeps-vm -->
- 反復子を持ったまま止まっているときは、ロードと同じく、チェックポイントから新しい台本で再生して、反復子を作り直す（[4.6](06-load.md) の「再生」）。再生が合わず、チェックポイントへ戻るときは、`PositionLost` を返す（`Vm` は変わらない）。 <!-- rule: reload.iterators -->
- `reload_shared` は、`Program` を `Arc` で渡す版で、規則は同じ（[1.1b](../01-execution/01-basic.md#11b-arc-で持つ-vm)）。 <!-- rule: reload.shared -->
- 全パッケージの合図（[3.6](../03-packages.md#36-ホストが状態を読む)）は、ロードと同じで、新しい `Vm` では空になる。ホストは、`reload` の前に、合図を取り出しておく。 <!-- rule: reload.cues -->
