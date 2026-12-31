## 1.2 `Yield`

```rust
#[non_exhaustive]
enum Yield {
    #[non_exhaustive]
    Stop { command: CommandId, args: Vec<Value>, id: Option<String>, type_arg: Option<Box<TypeArg>>, fiber: FiberId },
    End,
    Returned(Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct FiberId(u32);          // 本流は FiberId::MAIN（0）。spawn の順に 1 から。使い回さない
impl FiberId { const MAIN: FiberId; const fn new(n: u32) -> FiberId; fn get(self) -> u32; }
```

- `Stop`：停止型コマンドの呼び出しで止まった。
  - `command`：呼ばれた停止型コマンド（登録表の ID と名前）。 <!-- rule: yield.stop.command -->
  - `args`：評価済みの引数（糖衣から展開されたものを含む。[台本DSL の 2.2](../../dsl/script/02-sugar.md#22-糖衣の種類と引数の形)）。 <!-- rule: yield.stop.args -->
  - `id`：行末の安定 ID（ない行は `None`）。 <!-- rule: yield.stop.id -->
  - `type_arg`：型引数を持つ停止型（[2.4c](../02-registry.md#24c-型引数を持つ停止型)）の、その呼び出しで決まった型（`TypeArg`）。ほかのコマンドは `None`。ロード・ロールバックで作り直した停止点も、同じ型を持つ。 <!-- rule: yield.stop.type-arg -->
  - `fiber`：止まった流れ（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）。`spawn` を使わない台本では、いつも `FiberId::MAIN`。 <!-- rule: yield.stop.fiber -->
- `End`：`end` に達した、または、呼び出し元のない `return` に達した（[language の 10.4](../../language/10-labels.md#104-return-と-end)）。ただし、`start_label`（[1.4b](04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）で始めたラベルの末尾・呼び出し元のない `return` は、`Returned`。 <!-- rule: yield.end -->
- `Returned`：`start_label` で始めたラベルが、末尾か呼び出し元のない `return` に達した。値は戻り値（戻り値の型のないラベルは `Value::Unit`）。VM は待機中（[1.4b](04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）に戻る。 <!-- rule: yield.returned -->
- `Yield` と `Input` は、`#[non_exhaustive]` とする。`Yield::Stop` の列挙子も `#[non_exhaustive]` とし、ホストは `Yield::Stop { command, args, .. }` と書く。後から、項目や欄を足しても、ホストの `match` が壊れないようにする。 <!-- rule: yield.non-exhaustive -->
- **持たないもの**：`Say` / `Choice` / `Wait` のような、ジャンルの概念を表す形は持たない。
