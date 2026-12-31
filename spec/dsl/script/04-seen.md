# 4. 既読の問い合わせ：`seen`

`seen` は、安定 ID（[1.4](01-lines.md#14-安定-id)）を付けた停止点を、一度でも通過したかを返す組み込み関数である。既読の印や、2 度目の会話の分岐に使う。問い合わせで、状態を変えない。

```yomi
identity 案内人 = "案内人"

label start {
    案内人「村へようこそ」 #welcome
    if seen("start#welcome") {
        案内人「また会ったね」
    }
    end
}
```

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `seen(位置: str)` | `bool` | その停止点を、一度でも通過したか |

- `位置` は、`"ラベル名#id"` または `"モジュール名::ラベル名#id"` の形の文字列。モジュール名がないときは、自分のモジュール。モジュール名は、パス全体を書く（[language の 9.1](../../language/09-modules/01-modules.md)）。 <!-- rule: script-seen.position -->
- 存在しない位置を渡したときは、`false`。文字列リテラルで渡したときは、コンパイル時に警告する（`unknown_position`）。 <!-- rule: script-seen.missing -->
- `seen` は、**通過済みの停止点**（永続データ。[host の 4.5](../../host/04-save/05-persistent.md)）を読む。安定 ID つきの行に入ったとき（その行の引数を求める前）に記録する。選択肢の `#id` は、その選択肢が選ばれたときに記録する。ロールバックでは、元に戻らない。コアは、通過済みの集合を保持し、永続データとして、`persistent var` と一緒に、保存・復元する（`Vm::save_persistent`・`Vm::load_persistent`）。永続データを保存する場所と時機は、ホストが決める。 <!-- rule: script-seen.reads-seen-stops -->
- **補足**：安定 ID のない停止点は、`seen` では調べられない（名前で参照できない）。それらの既読は、コアが指紋で持ち、ホストが `Vm::is_read` で読む（[host の 4.5](../../host/04-save/05-persistent.md)）。
- `seen` は、どのファイルからも呼べる（コア言語のファイルから、台本DSLのファイルの停止点を調べられる）。ほかの組み込み関数（[language の 12.8](../../language/12-builtins/08-functions.md)）と同じく、予約語にしない。同じ名前の宣言は、組み込み関数より優先する（影にする）。 <!-- rule: script-seen.any-file -->
- `fn` の本体と式の中で呼べる（`visited` と同じ問い合わせ。[language の 3.1](../../language/03-items/01-functions.md)）。定数の初期化式（[language の 3.2](../../language/03-items/02-constants.md)。`what` は `builtin`）と、移行の変換の式（[language の 14.4](../../language/14-migrate.md#144-migrations-モジュール)。`migrate_impure_expr`）には書けない。 <!-- rule: script-seen.in-fn -->
- ラベルに入ったかを調べる `visited` は、コア言語の組み込み関数である（[language の 11.3](../../language/11-stops-fibers/03-seen.md)）。 <!-- rule: script-seen.visited -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`unknown_position`](05-codes.md) | 警告 | `seen` に渡した文字列リテラルが、台本にある停止点の位置でない |

### Rust との違い

- Rust に同じものはない。
