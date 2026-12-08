## 4.10 ホットリロード

```rust
impl Vm {
    fn reload(&self, program: &Program) -> Result<(Vm, LoadReport), ReloadError>;
    fn reload_shared(&self, program: Arc<Program>) -> Result<(Vm, LoadReport), ReloadError>;
}

enum ReloadError {
    NotStopped,                     // 停止していない
    Load(LoadError),                // 4.8 の理由で、引き継げない
    PositionLost(ResolvedBy),       // 位置を、ラベルの先頭へ落とす以外に解決できない
}
```

- 台本を直したとき、止まっている位置・変数・コールスタックを保ったまま、新しい `Program` へ差し替える。停止中と待機中（host/01-execution.md の 1.4b）に呼べる（ほかは `NotStopped`。待機中なら、変数を移して待機中のままにする）。
- 新しい `Vm` は、いまの `Vm` から、停止点の位置・コールスタック・ローカル変数・`save var`・ホストが宣言した変数・パッケージの状態スライス・履歴・乱数・入ったラベルと選び済みの `once`・`persistent var`・パッケージの永続スライス・通過済みの停止点を引き継ぐ。登録表・`VmConfig`（中断のトークンを含む）は、いまの `Vm` と同じ。
- 位置・フレームの解決、スキーマの検査と移行は、ロード（4.4・4.6）と同じ規則で、新しい `Program` に対して行う。保存したスキーマの版は、いまの `Vm` の `Program` のもの。`LoadPolicy` も `VmConfig` のものに従う。
- ロードと違い、**位置かフレームがラベルの先頭へ落ちるとき**（`LabelStart`。`Lenient` でスキーマが合わないときも含む）は、成功にせず、`PositionLost` を返す。`Vm` が変わるのは、停止点を保てたときだけである。
- 成功した `Vm` は、必ず停止点で止まっている（`vm.current()` は `Some`）。停止点の引数は、新しい台本から作り直す（4.6）ので、本文を直したあとの内容になる。ホストは、`vm.current()` を、通常の停止点と同じに処理し直す。差し替え表を使っているホストは、新しい `Vm` に設定し直す（host/05-texts.md の 5.8）。
- `LoadReport` は、ロードのときと同じ（`resolved_by` は `Id`・`Hash`・`Similar`・`Gap` のどれか）。`Similar`・`Gap` は、本文を直した行を推した結果で、ほかの行へずれることがある。位置の指紋は、いまの `Vm` の `Program` から作る。
- 失敗しても、いまの `Vm` は変わらない（`&self`）。ホストは、そのまま続けられる。
- `reload_shared` は、`Program` を `Arc` で渡す版で、規則は同じ（host/01-execution.md の 1.1b）。
- 全パッケージの合図（host/03-packages.md の 3.6）は、ロードと同じで、新しい `Vm` では空になる。ホストは、`reload` の前に、合図を取り出しておく。
