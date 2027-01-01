# 18. コンパイル済みのプログラム

この章は、コンパイルした `Program` をバイト列に書き出し、読み込む約束を定める。ホストは、台本を前もってコンパイルして配り、実行の側ではコンパイラなしで動かせる（[18.5](#185-feature-compiler)）。

## 18.1 書き出しと読み込み

```rust
impl Program {
    pub fn to_bytes(&self, registry: &Registry) -> Result<Vec<u8>, ProgramTooLarge>;
    pub fn from_bytes(bytes: &[u8], registry: &Registry) -> Result<Program, LoadError>;
}
```

- `to_bytes` は、プログラムを [18.2](#182-並び) の並びで書き出す。失敗するのは、ペイロードが 4 GiB 以上になるとき（`ProgramTooLarge`。`Display` と `std::error::Error` を実装する）だけである。同じプログラムからは、環境によらず同じバイト列ができる。`registry` は、コンパイルに使ったのと同じ内容の登録表で、その指紋（[18.2](#182-並び)）を書く。指紋は、コンパイルでは計算せず、書き出すときに計算する（書き出さないホストが、コンパイルのたびに払わないため）。違う内容の登録表を渡すと、コンパイルに使った登録表では読めないバイト列になる（`registry_mismatch`）。 <!-- rule: compiled.to-bytes -->
- `from_bytes` は、`to_bytes` が書いたバイト列を読み、プログラムを返す。読めないときは `LoadError`（[18.3](#183-読み込みの検査とエラー)）。 <!-- rule: compiled.from-bytes -->
- `registry` は、コンパイルに使ったのと同じ内容の登録表である（[18.3](#183-読み込みの検査とエラー) の `registry_mismatch`）。宣言だけの登録表（[2.8](02-registry.md#28-宣言ファイル)）でもよい（そのプログラムで `Vm` を作れないのは、コンパイルしたときと同じ）。 <!-- rule: compiled.registry -->
- 読み込んだプログラムは、[18.4](#184-読み込んだプログラムでできないこと) を除き、書き出したプログラムと同じに振る舞う。実行・セーブとロード・スナップショット（[host/04-save/](04-save/README.md)）・本文の差し替え（[host/05-texts.md](05-texts.md)）・ソースとの対応（[host/13-source-map.md](13-source-map.md)）の結果は、元のプログラムと同じである。元のプログラムで取ったセーブ・スナップショットは、読み込んだプログラムで使え、その逆も使える。 <!-- rule: compiled.same-behavior -->
- 書き出したのと違う版の Yomi では読めない（`version_mismatch`）。Yomi を上げたら、台本を書き出し直す。 <!-- rule: compiled.version-mismatch -->
- **持たないもの**：検査は、整合を確かめるもので、改ざんを防ぐものではない（署名を持たない）。改ざんを防ぐときは、ホストが署名などで守る。

## 18.2 並び

セーブと同じヘッダ・ペイロード・フッタ（[4.2](04-save/02-structure.md)）で、スキーマ表を持たない。

| 欄 | 内容 |
| --- | --- |
| ヘッダ | 32 バイト。マジック `YOMC`、形式の版数（[4.2](04-save/02-structure.md) の表）、フラグ 0、追補の番号 0、スキーマの版 0、スキーマのハッシュ 0、スキーマ表の長さ 0、ペイロードの長さ、ヘッダのチェックサム |
| ペイロード | 下の欄を続けたもの |
| フッタ | ペイロードの CRC-32（`u32`、リトルエンディアン） |

ペイロードの欄：

| 欄 | 内容 |
| --- | --- |
| Yomi の版 | 書き出した yomi-core の版の文字列（`0.4.0` など）。長さ（`u32`、リトルエンディアン）と UTF-8 のバイト列 |
| 登録表の指紋 | `u64`（リトルエンディアン）。コンパイルに使った登録表から決まる値（[18.3](#183-読み込みの検査とエラー)） |
| 本体 | `postcard` で直列化したプログラム |

- **持たないもの**：本体の形は定めない。Yomi の版ごとに変わりうる。
- **補足**：形式の版数は、同じ Yomi の版の中での並びの印である。古い版数の並びを読む約束はしない。版 2 で、ヘッダをセーブと同じ形にした。版 3 で、型の宣言に型引数の関連型（`B::Item`）の表を足した。版 4 で、パッケージごとのスキーマの版と移行を足した。版 5 で、契約の条件の命令を足した。版 6 で、`assert` の命令とテストの一覧（language の [3.11](../language/03-items/11-tests.md)）を足した。版 7 で、`fn` の `defer` の範囲（流れの失敗・取り消しのとき）を足した。版 8 で、ラベルの値と、それを呼ぶ命令を足した。版 9 で、テストの一覧にラベルのテストを足した。版 10 で、移行に `fn` とラベルの名前の変更を足した。版 11 で、流れの手札を取る命令（`Fiber::current()`・`Fiber::parent()`）を足した。版 12 で、`call` の安定 ID を足した。版 13 で、ラベルの属性（language の [3.12](../language/03-items/12-label-attributes.md)）を足した。版 14 で、ラベルのループの頭で空いている一時のレジスタの表を足した。版 15 で、`Option`・`Result` のメソッドのために作る `fn` を、使う型ごとに分けた。版 16 で、停止点と呼び出しの行に、値の入っている変数と、後で読む変数を足した。版 17 で、定数の要素を、定数を複製せずに読む命令を足した。版 18 で、凍結スキーマの型の版付きの写し（`v2::game::Item`。`convert` の式が作る値の型）を足した。
- スキーマの版・スキーマのハッシュ・スキーマ表の長さが 0 でないバイト列は、壊れているとみなす（`corrupt`）。プログラムのスキーマは、読み込んだ `Program` の `schema_version()`・`save_schema_hash()`・`persistent_schema_hash()` で得る。 <!-- rule: compiled-format.schema -->

## 18.3 読み込みの検査とエラー

`from_bytes` は、次の順に確かめ、最初に合わなかったもののエラーを返す。エラーは、セーブと同じ `LoadError`（[4.8](04-save/08-errors.md)）である。

| 順 | 確かめること | 合わないときのコード |
| --- | --- | --- |
| 1 | マジックが `YOMC` | `bad_magic`（セーブ・永続データを渡したときも） |
| 2 | 形式の版数が、いまの版数 | `unsupported_version` |
| 3 | ヘッダのチェックサム・フラグ・追補の番号・全体の長さ・フッタ（[4.2](04-save/02-structure.md) の「ロードの検査」の 3〜7） | `header_checksum_mismatch`・`unsupported_flags`・`unsupported_revision`・`length_mismatch`・`checksum_mismatch` |
| 4 | Yomi の版が、読む側の yomi-core の版と一致する（文字列の完全一致） | `version_mismatch`（引数 `version`：書き出した版） |
| 5 | 登録表の指紋が、`registry` の指紋と一致する | `registry_mismatch` |
| 6 | 本体が読め、整合している | `corrupt` |

- 登録表の指紋は、登録表の宣言（コマンド・ホストの変数・型・パッケージとそのソース）から決まる。同じ版の Yomi で同じ宣言を登録した登録表は、登録の順によらず、同じ指紋を持つ。コマンドの実装（Rust の関数）は含まない。登録表の宣言を変えたら（関係のないコマンドを足したときも）、台本を書き出し直す。 <!-- rule: compiled-check.registry-fingerprint -->
- 6 の整合は、命令が指す添字（ラベル・`fn`・変数・型・定数・コマンド）・跳び先・レジスタが範囲にあることなどである。壊れたバイト列でも、`from_bytes` は panic せずにエラーを返す。 <!-- rule: compiled-check.indexes -->
- 6 は、`struct`・`enum` を作る命令が型の宣言（フィールド・バリアントとその引数の数）に合うこと、定数がファイバー・チャネルの手札や反復子を持たないこと、型が宣言のない型や宣言の外の型引数を指さないことも確かめる。レジスタに入る値の型が命令に合うかは、総称の命令（`==`・算術・比較・型引数を持つ `fn`・`dyn`）で実行のときに決まるので、読み込みでは確かめない。 <!-- rule: compiled-check.type-shapes -->
- **どんなバイト列からも panic しない**：`from_bytes` が受け入れたプログラムは、チェックサムを合わせて細工したバイト列から読んだものでも、実行（`run`・`resume`・`call_fn`・セーブ・スナップショットなど）でホストを panic させない。命令が扱えない形の値に出会ったら、実行時エラー `corrupt_program`（`VmErrorKind::CorruptProgram`。[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）を返す。そのあとの VM は、ほかの実行時エラーと同じく `poisoned` になり、`call_fn` のあとでも `poisoned` になる（[01-execution の 1.5](01-execution/05-errors.md)）。 <!-- rule: compiled-check.no-panic -->
- **持たないもの**：壊れたことに気づかずに進んだ実行（定数の値や跳び先が別の正しい値に変わったなど）の振る舞いは定めない。ソースからコンパイルしたプログラムは、`corrupt_program` を返さない。
- **ホストの責務**：改ざん（意図して別の振る舞いをさせること）を防ぐときは、ホストが署名などで守る（[18.1](#181-書き出しと読み込み)）。
- `version_mismatch`・`registry_mismatch` は、`LoadErrorKind` の `VersionMismatch(String)`（書き出した版）・`RegistryMismatch` である。 <!-- rule: compiled-check.error-kinds -->

## 18.4 読み込んだプログラムでできないこと

- 読み込んだプログラムは、ソースの本文を持たない。REPL（[7.8](07-repl/08-core-api.md)。`Repl::from_program`・`Repl::attach`）と式の評価（[9.10](09-debug.md#910-式の評価)。`Vm::evaluate`・`Vm::evaluate_cached`）は、実行時エラー `no_sources`（`VmErrorKind::NoSources`）を返す。`Vm::evaluate`・`Vm::evaluate_cached` では、`EvalError::Misuse` に入れて返す。 <!-- rule: compiled-loaded.no-source -->
- ほかの API（デバッグの行イベント・ブレークポイント・分岐の探索などを含む）は、元のプログラムと同じに使える。 <!-- rule: compiled-loaded.other-apis -->

## 18.5 feature `compiler`

- コンパイラは、yomi-core の feature `compiler` にある。既定で有効である。 <!-- rule: compiler-feature.where -->
- `compiler` がないとき、次のものを外す：`compile`・`ProgramCache`・`CachedCompile`・`CompileOptions`・`Source`・`SourceKind`・`BlockModule`・`FixedLiteral`・`Inference`・`LocalType`・`VariantHint`・`infer`・`infer_local_types`・`module_from_path`。 <!-- rule: compiler-feature.removed -->
- `fmt`・`editor`・`repl`・`dev` は、`compiler` を有効にする。 <!-- rule: compiler-feature.implied -->
- `Program::to_bytes`・`Program::from_bytes`・`Vm` と実行・セーブの API は、`compiler` によらず使える。 <!-- rule: compiler-feature.kept -->
- `compiler` がないとき、登録表は、パッケージのソース（[host/03-packages.md](03-packages.md)）が宣言する型を、ホストの宣言（コマンド・変数）の型として確かめない。宣言ファイル（[2.8](02-registry.md#28-宣言ファイル)）は、パッケージのソースが宣言する型を参照できない。 <!-- rule: compiler-feature.package-sources -->
- **補足**：コンパイラを持たない実行のホストは、`default-features = false, features = ["std"]` で yomi-core を使い（標準ライブラリのない環境では `std` も外す。[1.11](01-execution/11-no-std.md)）、`from_bytes` で読んだプログラムを実行する。yomi-std などのパッケージのクレートは、コンパイラを必要としない。
