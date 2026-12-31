## 6.15 `yomi migrate-init`

```
yomi migrate-init [--root <ディレクトリ>] [--decls <宣言ファイル>] [--write]
```

最新の凍結スキーマ（`schema/` の最大の版 `K`）と、現在の台本のスキーマの差から、`migrate K+1` の雛形を作る。

- 雛形は、すべて**コメントの行**（`// …`）で作る。自動では適用しない。使うときは、人がコメントを外して直す。
  - 消えた変数と、追加された変数で、型が同じもの：`// rename v2::game::favor -> game::affection`（候補は、すべて出す）。 <!-- rule: cli-migrate-init.rename-candidates -->
  - 型が変わった変数（値を合わせられない `struct`・`enum` の変更を含む）：`// convert v2::game::hp: int -> float = |v| v`（旧い型は `v<K>::`、新しい型は接頭辞なし）。 <!-- rule: cli-migrate-init.type-changed -->
  - 値を合わせられない変更をした `struct`・`enum`：`// convert type v2::game::Item -> game::Item = |v| v`。消えたフィールドだけが合わせられない理由なら、代わりに `// drop v2::game::Item.old`（消えたフィールドごと）。合わせられないのは、フィールドが消えた・型が変わった・既定値のないフィールドが足された `struct` と、バリアントが消えた・引数が変わった `enum`、`struct` と `enum` が入れ替わった型・型引数が変わった型。 <!-- rule: cli-migrate-init.convert-type -->
  - 消えたフィールドと、追加されたフィールドで、型が同じもの：`// rename v2::game::Item.hp -> game::Item.health`。バリアントも同じ（`// rename v2::game::Mood::Sad -> game::Mood::Blue`。引数の型が同じもの）。 <!-- rule: cli-migrate-init.field-rename-candidates -->
  - 値を合わせられる変更（既定値のあるフィールドの追加・バリアントの追加など。[4.6](../04-save/06-load.md)）は、雛形に出さない（その型を持つ変数の `convert` も出さない）。差がそれだけのときは、行のない `migrate K+1 { }` を出す。 <!-- rule: cli-migrate-init.compatible-changes -->
- 差がなければ、何も出さず、その旨を標準出力に出して、終了コード 0。 <!-- rule: cli-migrate-init.no-difference -->
- 既定は、雛形を標準出力に出す。`--write` を付けると、移行のファイルの末尾に書き足す（なければ `save.migrations.yomi` を作る。`min_save_version` は書かない）。書き足すと、台本の現在の版が `K+1` になる。 <!-- rule: cli-migrate-init.write -->
- `migrate K+1` がすでにあるとき、凍結スキーマがないとき、台本にコンパイルエラーがあるときは、エラー（終了コード 1）。 <!-- rule: cli-migrate-init.errors -->
