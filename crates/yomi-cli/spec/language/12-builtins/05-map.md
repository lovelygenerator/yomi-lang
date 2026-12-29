## 12.5 `map` のリテラルとメソッド

`map<K, V>` は、キーと値の対応である。`map { k: v }` で作り、反復の順は入れた順である（Rust の `HashMap` と違う）。メソッドは Rust の `HashMap` に合わせる（`get`・`insert`・`remove`・`contains_key` など）。

```yomi
fn restock(stock: map<str, int>, name: str) -> map<str, int> {
    let mut s = stock
    let n = s.get(name).unwrap_or(0)
    s.insert(name, n + 5)
    if s.contains_key("壊れた剣") {
        s.remove("壊れた剣")
    }
    s
}
```

### リテラルとメソッド

- map のリテラルは、先頭に `map` を付けて書く（例：`map { "a": 1, "b": 2 }`）。ブロックの `{ }` と区別するため。型名の `map<K, V>` とは、次の字句が `<` か `{` かで区別する。 <!-- rule: map.literal -->
- 空の map は `map {}` と書く。型は、変数の型注釈・代入先・フィールドの型・引数の型・`==` `!=` の反対側の型から決まるときだけ書ける。決まらないときは、エラー（`cannot_infer_type`）。 <!-- rule: map.empty -->
- リテラルの要素のキーどうし・値どうしの型は、そろっていなければならない（`type_mismatch`）。同じキーを 2 度書いたときは、あとの値が、最初の位置の値を更新する。 <!-- rule: map.literal-types -->
- `m[k]` は、キー `k` の値を読む。無ければ、実行時エラー（`KeyNotFound`。引数 `key` は、キーの `${}` での文字列）。 <!-- rule: map.index -->
- `m.len()`（`int`）・`m.is_empty()`（`bool`）・`m.contains_key(k)`（`bool`）・`m.get(k)`（`Option<V>`。無ければ `None`）・`m.keys()`（`list<K>`）・`m.values()`（`list<V>`）・`m.entries()`（`list<(K, V)>`。キーと値の組）・`m.iter()`（`Iter<(K, V)>`。挿入順の反復子。[12.7](07-iter.md)）は、式の中で使える。`keys`・`values`・`entries` は、挿入順で、コピーを返す。`insert(k, v)`・`remove(k)`・`clear()`・`retain(f)` は受け手を書き換えるメソッド（下の[受け手を書き換えるメソッド](#受け手を書き換えるメソッド)）。`m.has(k)` は `contains_key` の旧い名前で、使えるが警告（`deprecated_builtin`。引数 `name` は `has`、`new` は `contains_key`）。`xs.is_empty()`（`list`）も使える。 <!-- rule: map.query-methods -->

### 受け手を書き換えるメソッド

次のメソッドは、受け手の `map` を書き換える（`&mut self`）。文としての書き方と受け手の条件は、`list` を更新するメソッドと同じ（[5.3](../05-statements/03-assign.md) の「リストを更新するメソッド」）。`m[k] = v` の更新は [5.3](../05-statements/03-assign.md) の「map の更新」。

```yomi
fn demo() -> int {
    let mut stock = map { "薬草": 3, "鍵": 1 }
    let before = stock.insert("薬草", 5)
    stock.remove("鍵")
    stock.retain(|k, v| v > 0)
    stock.len() + before.unwrap_or(0)
}
```

| メソッド | 戻り値 | 働き |
| --- | --- | --- |
| `m.insert(k, v)` | `Option<V>` | キーが無ければ末尾に足して `None`、あれば位置を変えずに値を替えて `Some(前の値)`（`m[k] = v` と同じ更新で、前の値を返す） |
| `m.remove(k)` | `Option<V>` | キーを取り除き、取り除いた値を `Some(v)` で返す。無いキーは何もせず `None` |
| `m.clear()` | なし | 空にする |
| `m.retain(f)` | なし | `f: fn(K, V) -> bool` が真の組だけを残す（挿入順に 1 回ずつ渡し、残った組の順は変えない） |

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`deprecated_builtin`](../13-diagnostics/07-codes-modules.md) | 警告 | 警告 |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |

### Rust との違い

- `map` は挿入の順を保つ。`m[k] = v` で足せる。`entry` の API はない。
