# パッケージ `heap`（yomi-std）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

`list` を 2 分ヒープ（優先度つきキュー）として扱う関数。いちばん小さい要素を、要素の数の対数に比例する手間で出し入れできる。時刻の順の予定・費用の小さい順の探索などに使う。関数は、すべて、パッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）の `fn`。`use std::heap` のあと、`heap::push(&mut q, x)` のように呼ぶ。

## 例

```yomi
use std::heap

fn order(tasks: list<(int, str)>) -> list<str> {
    let mut q: list<(int, str)> = []
    for t in tasks {
        @heap::push(&mut q, t)
    }
    let mut out: list<str> = []
    while let Some((_, name)) = heap::pop(&mut q) {
        out.push(name)
    }
    return out
}
```

`order([(3, "宿へ戻る"), (1, "鍵を拾う"), (2, "扉を開ける")])` は、`["鍵を拾う", "扉を開ける", "宿へ戻る"]`。

## 規則

- ヒープは、ふつうの `list<T>`（`T` は `Ord`。[language の 3.6](../language/03-items/06-traits.md)）。新しい型は持たない。`heap::` の関数だけで出し入れしている間、先頭（`xs[0]`）がいちばん小さい要素になる。 <!-- rule: pkg-heap.list -->
- **最小ヒープ**：`pop` は、いちばん小さい要素を返す（比べ方は `<`。タプルなら前の要素から比べる）。大きい順に出したいときは、優先度を負にするか、`Ord` を逆に実装した型にする。 <!-- rule: pkg-heap.min-heap -->
- **補足**：同じ大きさの要素がどの順に出るかは決めない（ただし、同じ操作の列なら、いつも同じ順）。順を決めたいときは、`(優先度, 通し番号, 値)` のタプルにする。
- **補足**：ヒープの要素の並びは、`heap::` の関数のほかの操作（`push`・`sort`・添字の代入など）で変えると、崩れる。崩れたら `heapify` で作り直す。`len`・`is_empty`・`iter`・`${}` などの読むだけの操作は、そのまま使える。
- **補足**：ヒープは `list` なので、セーブ・永続データに入れられる（`T` が入れられる型のとき）。
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-heap.stateless -->

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `push<T: Ord>(h: &mut list<T>, x: T)` | なし | `x` を入れる（末尾に足し、親より小さい間、親と入れ替える） |
| `pop<T: Ord>(h: &mut list<T>)` | `Option<T>` | いちばん小さい要素を取り出す。空なら `None` |
| `peek<T: Ord>(h: list<T>)` | `Option<T>` | いちばん小さい要素（取り出さない）。空なら `None` |
| `heapify<T: Ord>(h: &mut list<T>)` | なし | `h` の要素の並びを、ヒープに作り直す |

- 位置 `i` の要素の子は、`2i + 1` と `2i + 2`（0 から数える）。`pop` は、先頭と末尾を入れ替えて末尾を取り除き、先頭の要素を、小さいほうの子より大きい間、その子と入れ替える（子が同じ大きさなら、左の子）。`heapify` は、位置 `len / 2 - 1` から 0 まで、同じ入れ替えを行う。 <!-- rule: pkg-heap.children -->

## エラーコード

なし。
