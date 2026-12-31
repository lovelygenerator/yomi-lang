## 1.3 `Input`

```rust
#[non_exhaustive]
enum Input {
    Return(Value),      // 停止型コマンドの戻り値
}
```

- `Return` の値は、停止中のコマンドの戻り値の型に合っていなければならない。戻り値のないコマンドには `Value::Unit` を返す。 <!-- rule: input.return-type -->
- 型が合わないときは、`resume` がエラーを返し、VM は停止したままにする（ホストは、正しい入力で、もう一度 `resume` できる）。 <!-- rule: input.mismatch-keeps-stop -->
- 台本が戻り値を受けている停止点（`let name = @input::text(…)`・`name = @input::text(…)`。[language の 2.3](../../language/02-lines.md#23-コマンドの戻り値を受ける)）では、`Return` の値が、その変数に入り、次の文から続く。変数に入るのは、`resume` のあとの `run` の中である（`resume` の直後は、`vm.variables()` に、まだ反映されない）。戻り値を受けていない停止点では、値は台本に使われない（履歴には残る。[4.3](../04-save/03-body.md)）。 <!-- rule: input.received-value -->
- **持たないもの**：コアは、時間を扱わない。時間待ちも、ホストが時間を測り、終わったら `Return` で再開する。
