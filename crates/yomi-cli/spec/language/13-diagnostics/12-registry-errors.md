## 13.12 登録エラー

登録表への登録（`Registry`・`PackageReg` のメソッド）の誤りは、`RegistryError` で返す。診断のコードを持たず、メッセージは英語の `Display` のままである（ホストのプログラマに向けた誤りなので、`yomi_core::messages` の文面の対象にしない）。宣言ファイルから読むときは、`decl-error` の `registry` に包んで返す（[13.11](11-decls-codes.md)）。

| 種類（`RegistryError`） | 意味 |
| --- | --- |
| `DuplicateCommand` | 同じ名前のコマンド（または変数・型・別名）を、二度登録した |
| `UnknownCommand` | 登録されていないコマンドを束縛した（`bind`）か、別名の指す先にした |
| `SugarMismatch` | 束縛するコマンドの型が、糖衣の引数の形に合わない |
| `AlreadyBound` | 同じ種類の糖衣を、二度束縛した |
| `InvalidName` | 名前が正しくない（識別子でない・名前空間やパッケージ名などが予約語・パッケージ名の前半が `Package::NAME` と違う） |
| `DuplicatePackage` | 同じ名前のパッケージを、二度登録した |
| `MissingDependency` | `DEPENDS` に宣言した相手が、登録済みでも、同じ一括の中にもない |
| `DependencyCycle` | パッケージの依存が輪になっている（自分自身への依存を含む） |
| `QueryWithoutValue` | 問い合わせ型の戻り値が `()` |
| `InvalidVarValue` | ホスト変数の初期値が、`NaN`・`±∞` か、変数の型に合わない |
| `DuplicateType` | 同じ名前の型を、二度登録した |
| `UnknownType` | 型・コマンド・変数が使う型が、まだ登録されていない（型は、使われるより先に登録する。パッケージのソースの型は、そのパッケージを先に登録する） |
| `TypeArgCount` | 型・コマンド・変数が使う、パッケージのソースの型の、型引数の数が違う |
| `RecursiveType` | 型が、自分自身を含む |
| `InvalidMapKey` | `map` のキーにできない型を使っている |
| `TypeTooDeep` | 型の入れ子が深すぎる |
| `InvalidTypeDecl` | 型の宣言が正しくない（フィールド・バリアントの名前が識別子でない・重なっている、バリアントが 1 つもない、`()` のフィールド） |
| `NoCommand` | 別名・説明・引数の名前を付ける先のコマンドがない（直前にコマンドを登録していない） |
| `InvalidParams` | 引数の名前の個数が、コマンドの引数の個数と違う |
| `InvalidOperator` | 演算子（`binary_op`・`unary_op`）が、そのパッケージの型のものでない（どちらの辺も、パッケージの名前空間の登録済みの型でない）・演算子の数が合わない・結果が `()` |
| `DuplicateOperator` | 同じ演算子と演算子の型の組を、二度登録した |
| `DuplicateSource` | 1 つのパッケージに、ルートのソース（`PackageReg::source`）か、同じパスの下のモジュール（`PackageReg::module`）を二度与えた |
