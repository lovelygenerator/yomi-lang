# 2. コマンド登録表と束縛

この章は、ホストが、コマンドを登録する約束と、糖衣を停止型コマンドへ束縛する約束を定める。

## 2.1 登録表

- 台本から呼べるコマンドは、ホストが、**登録表**（`Registry`）に型つきで登録したものだけである（[language の 2.2](../language/02-lines.md#22-コマンド行)）。 <!-- rule: registry.host-registers -->
- コンパイラは、登録表を入力に受け取り、台本の型検査に使う（[language/13-diagnostics/](../language/13-diagnostics/README.md)）。VM は、同じ登録表を使って実行する。 <!-- rule: registry.compiler-input -->
- **ホストの責務**：登録表は、`Vm` を作る前に組み立てる。実行中に、コマンドを足したり消したりしない。

## 2.1a 名前の表記

- ホストとやりとりする名前（コマンド・変数・型・パッケージ・別名の登録、`call_fn`・`start_label` などの API の引数、宣言ファイル、セーブ・永続データ・差し替え表のキー、診断と報告に出る名前）は、名前空間を `::` でつなぐ（`audio::play`・`ui::text_speed`・`game::Chara`・`main::draw`・`story::ch1::start#a3f9k2`）。台本の書き方（[language の 9.4](../language/09-modules/04-paths.md)）と同じである。 <!-- rule: registry-name.separator -->
- `.` でつないだ名前（`audio.play`）は、登録では `RegistryError::InvalidName`、API の引数では、その名前が見つからないときと同じエラーになる。 <!-- rule: registry-name.dot-rejected -->
- パッケージのエラーのコード（`CommandError::with_code` の `flow.negative_seconds` など）は、名前空間をたどる名前ではないので、`.` のままである。 <!-- rule: registry-name.error-codes -->

## 2.2 コマンドの名前

- コマンドの名前は、`パッケージ名::コマンド名` の形である（例：`audio::play`）。どちらも識別子である。パッケージ名は、[language/01-lexical.md](../language/01-lexical.md) の予約語（`label`・`list` など）にできない（使うと `RegistryError::InvalidName`）。コマンド名の部分は、予約語でもよい（例：`input.int`）。 <!-- rule: command-name.form -->
- 識別子の規則は、台本と同じである（[language の 1.4](../language/01-lexical.md#14-識別子)）。`XID_Start`（か `_`）で始まり `XID_Continue` が続く、UAX #31 の識別子で、**NFC に直してある**こと。絵文字・記号・空白類を含む名前や、NFC に直っていない名前（例：`か` + 濁点で書いた `が`）は、`RegistryError::InvalidName`（台本の識別子は NFC に直して読むので、NFC でない名前は、台本から引けないため）。コマンド・変数・型・パッケージ・別名・フィールド・バリアントの名前、宣言ファイル（[2.8](#28-宣言ファイル)）の名前に、同じ規則を使う。予約語は、`名前空間::名前` の後ろの名前（コマンド・変数・型・別名）に使える。名前空間・パッケージ名・フィールド・バリアントの名前、名前空間のないコマンドの名前には使えない。パッケージに属さない停止型の名前（`reg.stop`）は、`名前空間::名前` か、名前空間のない識別子 1 つ。 <!-- rule: command-name.identifier -->
- パッケージのコマンドは、`Package::register`（[host/03-packages.md](03-packages.md)）の中で登録する。名前の前半が、そのパッケージの `NAME` と違うと、`RegistryError::InvalidName`。 <!-- rule: command-name.package-register -->
- 台本からは、`use パッケージ` のあと、副作用型・停止型は `@audio::play("bgm", "x")` のように、問い合わせ型は `text::to_int(s)` のように、式の中で書く（[language/02-lines.md](../language/02-lines.md)、[language の 9.3](../language/09-modules/03-use.md)）。 <!-- rule: command-name.use -->
- パッケージに属さない停止型（`reg.stop`。[2.4](#24-登録の書き方)）は、`use` なしで呼べる（`@ui::say_as(...)` のような、糖衣の束縛先）。 <!-- rule: command-name.packageless-stop -->
- 同じ名前を、二度登録するとエラー（`RegistryError::DuplicateCommand`）。 <!-- rule: command-name.duplicate -->
- コマンドを別のパッケージへ移したときは、旧名の**別名**を登録できる。別名は、同じコマンドを指す。
  - 登録：`reg.effect(…).alias("sound::bgm")`（パッケージの中。直前に登録したコマンドの別名）、または `registry.alias("sound::bgm", "audio::bgm")`。旧名は `名前空間::名前`（識別子）で、別のパッケージの名前空間でもよい。1 つのコマンドに、いくつでも付けられる。 <!-- rule: command-alias.register -->
  - 旧名が、別のコマンド・変数・型・別名の名前と重なると `RegistryError::DuplicateCommand`、旧名の形が正しくないと `InvalidName`、指す先が（正式な名前の）コマンドでないと `UnknownCommand`。別名が指せるのは正式な名前だけ（別名の別名はない）。 <!-- rule: command-alias.clash -->
  - 台本は、旧名で呼べる。コンパイルは通り、警告 `deprecated_command_name`（引数 `name`＝書かれた旧名、`new`＝今の名前）が出る。実行は、今の名前のコマンドと同じ。停止点の位置のハッシュにも、今の名前を使うので、旧名から今の名前へ書き換えても、セーブの位置はずれない。 <!-- rule: command-alias.warning -->
  - パッケージのコマンドの旧名は、旧名の名前空間を `use` して使う（`use sound`。名前空間は、旧名が登録されていれば、パッケージが残っていなくても `use` できる）。パッケージに属さない停止型の旧名は、`use` なしで呼べる。 <!-- rule: command-alias.use -->
- 別の書き方（メソッドなど）に置き換えるコマンドは、**非推奨**の印を付けられる：`reg.query(…).deprecated("s.len()")`（直前に登録したコマンド）、または `registry.deprecate(コマンド, 代わり)`（コマンドがなければ `UnknownCommand`）。`代わり` は、代わりに書くもの（台本の書き方の文字列）。台本は、そのまま呼べる。コンパイルは通り、警告 `deprecated_command_name`（引数 `name`＝書かれた名前、`new`＝`代わり`）が出る。`CommandDecl::deprecated` は `代わり`（なければ `None`）、宣言ファイルの `deprecated`（[2.8](#28-宣言ファイル)）。 <!-- rule: command-alias.deprecated-with-hint -->

## 2.3 コマンドの種類

| 種類 | 呼ぶと | 登録するもの |
| --- | --- | --- |
| 副作用型 | VM が関数を呼ぶ。自分のパッケージの状態を変える。止まらない | 型つきの関数 |
| 問い合わせ型 | VM が関数を呼ぶ。状態を読むだけで、変えない。値を返す | 型つきの関数 |
| 乱数つき問い合わせ型 | 問い合わせ型と同じだが、コアの乱数（主の系列と名前つきの系列）を進められる。値を返す | 型つきの関数 |
| 停止型 | VM が止まり、`Yield::Stop` を返す。処理はホスト | 型だけ（関数は持たない） |

- 種類は、登録の呼び出しで決まる（[2.4](#24-登録の書き方)）。台本から、種類を指定する書き方はない。 <!-- rule: command-kind.by-registration -->
- **ホストの責務**：副作用型・問い合わせ型・乱数つき問い合わせ型のコマンドは、ロードの再生（[4.6](04-save/06-load.md)）で、同じ引数で、もう一度呼ばれることがある。状態スライスの外（ファイル・ネットワーク・音など）へ働きかけない。外への入出力は、停止型で行う。状態を変えず、外へ働きかけるだけの副作用型のコマンド（ログを書く・効果音を 1 回鳴らすなど）は、登録のときに `.skip_on_replay()` を付けると、再生では呼ばれない（[2.4](#24-登録の書き方)）。ホストの資料（`host_data`）と時計（[1.9](01-execution/09-limits.md#19-実行の上限)）は、再生のときはロードの時点の値になる。それを状態に入れるコマンドは、再生で状態が合わず、ロードがチェックポイントへ戻ることがある。
- 問い合わせ型は、同じ状態なら同じ値を返さなければならない。乱数つき問い合わせ型は、同じ状態・同じ乱数の状態なら同じ値を返さなければならない。 <!-- rule: command-kind.query-pure -->
- **定数の問い合わせ型**（[2.4](#24-登録の書き方) の `query_const`）は、問い合わせ型の一種で、関数が `Ctx` を受け取らず、値が引数だけで決まる。台本からは問い合わせ型と同じに使い、加えて、`const` の右辺などの定数式と `const fn` の本体でも呼べる（[language の 3.3](../language/03-items/03-module-variables.md)・[language の 3.1](../language/03-items/01-functions.md)）。定数式の中では、コンパイラがコンパイルのときに関数を呼ぶ。 <!-- rule: command-kind.query-const -->
- 台本からは、乱数つき問い合わせ型は問い合わせ型と同じに使う（`@` なしで式の中で呼ぶ。`fn` の中でも呼べる。組み込み関数の `random` と同じ扱い。[language の 3.1](../language/03-items/01-functions.md)・[language の 12.8](../language/12-builtins/08-functions.md)）。`const` の式には書けない（`not_constant`）。 <!-- rule: command-kind.query-random -->

## 2.4 登録の書き方

```rust
// パッケージの中（`Package::register`。reg は `&mut PackageReg<Self>`）
// 副作用型：引数の型は、関数のシグネチャから導く
reg.effect("audio::bgm", |ctx: &mut Ctx<Audio>, name: String| {
    ctx.state_mut().bgm = Some(name);
});

// 問い合わせ型：戻り値の型も導く
reg.query("sprite::shown", |ctx: &Ctx<Sprite>, who: String| -> bool {
    ctx.state().shown(&who)
});

// 定数の問い合わせ型：`Ctx` を受け取らない。値は引数だけで決まり、定数式の中でも呼べる
reg.query_const("color::hex", |code: String| -> Result<Color, CommandError> { parse_hex(&code) })
    .param_names(&["code"]);

// 乱数つき問い合わせ型：状態は読むだけ。乱数は `Rngs` から借りる（host/03-packages.md の 3.3）
reg.query_random("loot::roll", |ctx: &Ctx<Loot>, rng: &mut Rngs, table: String| -> Result<i64, CommandError> {
    let n = ctx.state().size(&table);
    Ok(rng.stream("loot")?.range_inclusive(0, n - 1))
});

// 書き換える引数：`Mut<T>` で受けると、台本の `&mut` の引数になる（副作用型・問い合わせ型）
reg.query("board::set", |_: &Ctx<Board>, g: Mut<Grid>, p: Point, value: i64| {
    let mut g = g.borrow_mut();
    let i = (p.y * g.width + p.x) as usize;
    g.cells[i] = value;
});

// 演算子：左辺・右辺・結果の型は、関数のシグネチャから導く（どちらかの辺が、このパッケージの型）
reg.binary_op(BinaryOp::Add, |_: &Ctx<Geom>, a: Vec2, b: Vec2| -> Vec2 { Vec2 { x: a.x + b.x, y: a.y + b.y } });
reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, a: Vec2, k: f64| -> Result<Vec2, CommandError> { /* … */ });
reg.unary_op(UnaryOp::Neg, |_: &Ctx<Geom>, a: Vec2| -> Vec2 { Vec2 { x: -a.x, y: -a.y } });

// 中置で呼べる問い合わせ型（`layout::Node` を集めるブロックの中で `a beside b` と書ける）
reg.query("layout::beside", |_: &Ctx<Layout>, a: Node, b: Node| -> Node { /* … */ }).infix();

// 検証つきの停止型：停止の知らせを返す前に、評価済みの引数を確かめる
reg.stop_checked::<(f64,), (), _>("flow::wait", |(seconds,)| {
    if seconds < 0.0 { Err(CommandError::with_code("flow.negative_seconds", [("seconds", seconds.to_string().into())])) } else { Ok(()) }
});

// 戻り値の検査もつく停止型：ホストが `Input::Return` で返した値が制約を破れば、`resume` が実行時エラーを返す
reg.stop_validated::<(String, String, i64), String, _, _>(
    "input::text",
    |(_, _, max_len)| if *max_len <= 0 { Err(CommandError::with_code("input.max_len_not_positive", [("max_len", (*max_len).into())])) } else { Ok(()) },   // 引数の検査
    |(_, _, max_len), value| if count(value) > *max_len { Err(CommandError::with_code("input.text_too_long", [("max_len", (*max_len).into()), ("len", count(value).into())])) } else { Ok(()) },   // 戻り値の検査
);

// 直前に登録したコマンドへ、説明・引数の名前・旧名を付ける（宣言ファイルに書き出す。2.8）
reg.effect("audio::bgm", |ctx: &mut Ctx<Audio>, name: String| { /* … */ })
    .doc("BGM を再生する")
    .param_names(&["name"])
    .alias("sound::bgm");

// パッケージに属さない停止型：型だけを宣言する（`Registry` に直接）
let mut reg = Registry::new();
reg.stop::<(String,), ()>("ui::say")?;
reg.stop::<(Option<Identity>, String), ()>("ui::say_as")?;
reg.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")?;

// パッケージの中の停止型（型だけ。処理はホスト）
reg.stop::<(String,), ()>("audio.bgm_file");
```

- コマンドの引数と戻り値の型は、Rust の関数（または型引数）から、自動で導く。シグネチャを別に書かない。引数は 0〜10 個。引数・戻り値には Rust のタプル（`(A,)`・`(A, B)` など。要素は 1〜12 個。引数の `()` は単位の値）も使え、台本のタプルと対応する。引数・戻り値に `struct`・`enum`・`map` を使うときは、使う型が登録済みか、先に登録したパッケージのソースが宣言した型で（[2.5](#25-rust-の型と-yomi-の型の対応)）、`map` のキーが [language の 4.3](../language/04-types/03-values.md) の規則を満たしていなければならない（登録のエラー `UnknownType`・`InvalidMapKey`・`TypeTooDeep`）。 <!-- rule: command-reg.types-from-rust -->
- `.doc(text)`・`.param_names(&[…])`・`.alias(old)` は、直前に登録したコマンドに付く（なければ `RegistryError::NoCommand`）。`Registry` に直接登録したものには、`registry.doc(名前, text)`・`registry.param_names(コマンド, &[…])`・`registry.alias(旧名, コマンド)` を使う。`param_names` の個数は引数と同じ（違うと `InvalidParams`）。引数の既定値は、`.defaults(&[(名前, 値)])`（`registry.param_defaults(コマンド, &[…])`）で付ける。先に `param_names` で名前を付けておき、値は引数の型に合い、既定値のある引数は末尾に並ばなければならない（違うと `InvalidParams`）。既定値のある引数は、台本の呼び出しで省ける（[language の 3.1](../language/03-items/01-functions.md)）。`doc` は、コマンド・変数・型に付けられる。`doc` は言語を分けない説明で、宣言ファイルの `doc` になる。言語ごとの説明と記載例は、登録とは別のリファレンスの文面（[host/19-reference.md](19-reference.md)）に置き、`Registry::set_reference` で持たせると、そちらが優先する。 <!-- rule: command-reg.doc-names-alias -->
- `.text_param(index)`（`Registry` に直接登録したものは `registry.text_param(コマンド, index)`）は、直前に登録した停止型コマンドの `str` の引数 1 つを、差し替え表で訳せる引数にする（入力の促しなど。[5.2a](05-texts.md#52a-identity-の表示名とコマンドの訳せる引数)）。コマンドがなければ `UnknownCommand`、`index` が範囲の外か `str` でないと `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には書き出されない。宣言ファイルから作った登録表では、訳せる引数の印は付かない。 <!-- rule: command-reg.text-param -->
- `.infix()`（`Registry` に直接登録したものは `registry.infix(コマンド)`）は、直前に登録した、引数が 2 つの問い合わせ型（乱数つきを含む）のコマンドを、台本から中置で呼べるようにする（`a beside b`。名前を `::` なしで書ける位置、つまりそのパッケージの型を集めるブロックの中で使える。[language の 6.1](../language/06-expressions/01-overview.md)）。コマンドがなければ `UnknownCommand`、問い合わせ型でない・引数が 2 つでない・既定値がある・名前が文脈つきの語なら `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には `"infix": true` で書き出す。 <!-- rule: command-reg.infix -->
- **許す値**：`.allowed_values(名前)`（`Registry` に直接登録したものは `registry.allowed_values(コマンド, 名前)`）は、直前に登録したコマンドの `str` の引数 1 つに、許す値の集合（初めは空）を持たせる。値は `registry.allow_values(コマンド, 名前, &[値, …])` で足す（同じ値を二度足しても 1 つ）。印のある引数には、台本は文字列の定数（補間のない文字列のリテラル）だけを書け、集合にない値ならコンパイルエラー `value_not_allowed`、定数でなければ `literal_required`（[language/13-diagnostics/](../language/13-diagnostics/README.md)）。既定値は付けられない（`InvalidParams`）。コマンドがなければ `UnknownCommand`、引数の名前がない・`str` でなければ `InvalidParams`、印のない引数に `allow_values` すると `InvalidParams`。値は空でない文字列（空なら `InvalidParams`）。ホストが決めた名前の集合（[packages/metrics.md](../packages/metrics.md) のメトリクスの名前など）に使う。宣言ファイル（[2.8](#28-宣言ファイル)）には `allowed` で書き出す。値には、`registry.value_doc(コマンド, 名前, 値, 説明)` で説明（Markdown）を付けられる（二度付けると後のもの。許していない値なら `InvalidParams`）。説明は、宣言ファイルの `allowed_docs` に書き出し、LSP のホバーと補完に出る（[host/06-cli/12-lsp.md](06-cli/12-lsp.md)）。 <!-- rule: command-reg.allowed-values -->
- **許すキー**：`.allowed_keys(map の引数, 値の引数)`（`Registry` に直接登録したものは `registry.allowed_keys(コマンド, map の引数, 値の引数)`）は、直前に登録したコマンドの `map<str, T>` の引数 1 つのキーを、許す値の印のある `str` の引数（値の引数）の値ごとに決める。キーは `registry.allow_keys(コマンド, map の引数, 値, &[キー, …])` で足す（値は、その引数に許した値。同じキーを二度足しても 1 つ）。キーを足していない値は、キーを 1 つも許さない。印のある引数には、台本は `map` のリテラル（キーは文字列の定数。値は式でよい）だけを書け、値の引数の値に許していないキーならコンパイルエラー `key_not_allowed`、リテラルでない・キーが定数でなければ `literal_required`。値の引数が許していない値なら、`value_not_allowed` だけを出す。引数を省いた既定値は検査しない。コマンドがなければ `UnknownCommand`、引数の名前がない・`map<str, T>` でない・書き換える引数・値の引数に許す値の印がない・すでに印があるなら `InvalidParams`、印のない引数・許していない値・空のキーに `allow_keys` すると `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には `allowed_keys` で書き出す。キーには、`registry.key_doc(コマンド, map の引数, 値, キー, 説明)` で説明（Markdown）を付けられる（二度付けると後のもの。その値に許していないキーなら `InvalidParams`）。 <!-- rule: command-reg.allowed-keys -->
- **引数の範囲**：`.param_range(名前, 範囲)`（`Registry` に直接登録したものは `registry.param_range(コマンド, 名前, 範囲)`）は、直前に登録したコマンドの `int` の引数 1 つに、許す値の範囲（`IntRange`。両端を含む。`0..=100`・`1..`・`..=9` のような Rust の範囲から作れる）を持たせる。台本がその引数に整数のリテラル（`5`・`-5`）を書くとき、範囲の外ならコンパイルエラー `value_out_of_range`（[language の 13.5](../language/13-diagnostics/05-codes.md)）。ほかの式と、引数を省いた既定値は、VM がコマンドを呼ぶ前（停止型では止まる前）に確かめ、範囲の外なら実行時エラー `CommandFailed`（コード `core.arg_out_of_range`）。ホストの関数は、範囲の中の値だけを受け取る。コマンドがなければ `UnknownCommand`、引数の名前がない・`int` でない・書き換える引数・すでに範囲がある・既定値が範囲の外・下限が上限より大きいなら `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には `range` で書き出す。`CommandDecl` の `ranges` で読む。 <!-- rule: command-reg.param-range -->
- **戻り値の範囲**：`.returns_range(範囲)`（`registry.returns_range(コマンド, 範囲)`）は、直前に登録した、`int` を返すコマンドの戻り値に範囲を持たせる。停止型の答え（`resume`）が範囲の外なら、誤り `answer_out_of_range`（`BadInput` と同じく、VM は停止点のまま。[1.4](01-execution/04-run-resume.md)）。副作用型・問い合わせ型の関数が範囲の外の値を返したら、実行時エラー `CommandFailed`（コード `core.return_out_of_range`）。コマンドがなければ `UnknownCommand`、`int` を返さない（型引数を持つものを含む）・すでに範囲がある・下限が上限より大きいなら `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には `returns_range` で書き出す。`CommandDecl` の `returns_range` で読む。 <!-- rule: command-reg.returns-range -->
- `.no_history()`（`Registry` に直接登録したものは `registry.no_history(コマンド)`）は、直前に登録した停止型コマンドを、**履歴に残さない**停止型にする（毎フレーム止まる点など、同じ点を繰り返し通る停止点のため）。止まっている間の記録は、ほかの停止点と同じく履歴にあり、再開したときに取り除かれる（[4.3](04-save/03-body.md)）。`seen`・既読の記録は変わらない。コマンドがなければ `UnknownCommand`、停止型でなければ `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には書き出されない。宣言ファイルから作った登録表では、印は付かない。 <!-- rule: command-reg.no-history -->
- **書き換える引数**：副作用型・問い合わせ型（乱数つきを含む）の関数は、引数を `yomi_core::Mut<T>`（`T` は [2.5](#25-rust-の型と-yomi-の型の対応) の型で、`Clone` を持つもの）で受けられる。台本からは、その引数は書き換える引数（`&mut T`。[language の 3.1](../language/03-items/01-functions.md)）に見え、呼び出しで `&mut 場所` を渡す（メソッドの形では受け手）。`Mut<T>` の値は、`borrow()`（読む）・`borrow_mut()`（変える）・`replace(値)`（入れ替えて前の値を返す）で扱う。VM は、呼ぶ前に場所の値を `T` にして渡し、関数が戻ったあと、`Mut<T>` の値を場所に書き戻す（`Err` を返したときと、`panic` のときは書き戻さない。台本の `fn` と違い、途中の書き込みは残らない）。問い合わせ型は、`Mut<T>` の引数を変えてよい（自分のパッケージの状態は変えない。同じ状態・同じ引数なら、同じ戻り値と同じ書き戻す値にする）。戻り値のない問い合わせ型は、書き換える引数を 1 つ以上持つときだけ登録できる（ないときは、これまでどおり `RegistryError::QueryWithoutValue`）。停止型には使えない（`stop`・`stop_checked`・`stop_validated` の型の組は `YomiType` を求め、`Mut<T>` は `YomiType` ではないので、Rust のコンパイルが通らない）。演算子にも使えない（`RegistryError::InvalidOperator`）。`.charge_by_size()` の印があれば、書き戻す値の大きさも戻ったあとに数える。 <!-- rule: command-reg.mut-params -->
- **定数の問い合わせ型**：`query_const(名前, 関数)` の関数は `Fn(引数…) -> R`（`Ctx` を受け取らない。引数・戻り値の型の導き方と `Result` の扱いは `query` と同じ。書き換える引数（`Mut<T>`）と型引数は持てない）。状態を読めないので、同じ引数なら同じ値を返す。台本の定数式の中では、コンパイラがコンパイルのときに直接呼ぶ。そのときは仕事の量（コスト）を数えないので、引数の大きさに比例しない仕事（引数の数で回数が決まる繰り返しなど）をするコマンドは、`query` で登録する（std の `color::tints` など）。結果の値の大きさと入れ子の深さは、`VmConfig` の既定値の上限で確かめる。`Registry` に直接登録したものに、あとから印を付ける API はない。宣言ファイル（[2.8](#28-宣言ファイル)）には `"constant": true` で書き出す。 <!-- rule: command-reg.query-const -->
- `Ctx<P>` は、そのコマンドのパッケージ `P` の状態スライスへの入口である（[03-packages.md](03-packages.md)）。副作用型の関数は `&mut Ctx<P>`、問い合わせ型と乱数つき問い合わせ型は `&Ctx<P>` を受け取る。乱数つき問い合わせ型は、2 つ目の引数に `&mut Rngs` を受け取る。 <!-- rule: command-reg.ctx -->
- `.skip_on_replay()`（`Registry` に直接登録したものは `registry.skip_on_replay(コマンド)`）は、直前に登録した副作用型のコマンドを、ロードの再生（[4.6](04-save/06-load.md)）で呼ばないものにする。状態スライスを変えず、外へ働きかけるだけのコマンドに付ける（再生は、呼んだものとして先へ進む）。付けたコマンドが状態スライスを変えると、再生の結果が保存した状態と合わず、ロードはチェックポイントへ戻る（[4.6](04-save/06-load.md)）。付けられるのは、戻り値がなく、`Mut<T>` の引数を持たない副作用型だけで、ほかは `RegistryError::InvalidParams`。再生のほか（ふつうの実行・ロールバックのあとの実行・リロード）では、いつもどおり呼ぶ。宣言ファイル（[2.8](#28-宣言ファイル)）には書き出さない。 <!-- rule: command-reg.skip-on-replay -->
- `.charge_by_size()`（`Registry` に直接登録したものは `registry.charge_by_size(コマンド)`）は、直前に登録した副作用型・問い合わせ型（乱数つきを含む）のコマンドに、大きさに応じたコストの印を付ける。VM は、呼ぶ前に引数の、戻ったあとに結果の、文字列のバイト数 ÷ 16 と `list`・`map` の要素の数 ÷ 16 の合計（入れ子の中の文字列・要素も数える。切り捨て）を、`run` のコスト（[1.9](01-execution/09-limits.md#19-実行の上限)）に足す。コマンドがなければ `UnknownCommand`、停止型なら `InvalidParams`。宣言ファイル（[2.8](#28-宣言ファイル)）には書き出されない。その合計が、次の量より小さければ、次の量にする。印のないコマンドも、引数と結果の大きさを、コアの操作と同じ量（論理の大きさ ÷ 128）だけ数える。引数と結果の大きさに比例しない仕事をするコマンド（組み合わせを調べる、状態の中を探すなど）は、`ctx.charge` でその分を足す。 <!-- rule: command-reg.charge-by-size -->
- `ctx.charge(量)` は、コマンドの中の仕事の量（コスト。[1.9](01-execution/09-limits.md#19-実行の上限)）を、`run` の合計に足す（`&Ctx` からも呼べる）。`Result<(), CommandError>` を返し、足した結果が上限（`max_cost_per_run`）を超えるときは `Err` を返す。大きな仕事は、始める前に、見込みの量を足し、`Err` ならそのまま返す（`?`）。VM は、これを `CommandFailed` ではなく、実行時エラー `CostLimitExceeded` として返す。上限を超えても、足した量は残る。 <!-- rule: command-reg.ctx-charge -->
- `ctx.interrupted()` は、VM が見ている中断のトークン（[1.9a](01-execution/09-limits.md#19a-中断)）に、中断が求められているかを返す。長い処理は、途中で確かめ、求められていたら `Err(CommandError::interrupted())` を返す。VM は、これを `CommandFailed` ではなく、実行時エラー `Interrupted` として返す。 <!-- rule: command-reg.ctx-interrupted -->
- **演算子**（`binary_op`・`unary_op`）は、ホストが登録した型の演算子の実装を登録する（台本の演算子のトレイトの `impl` に当たる。[language の 3.6](../language/03-items/06-traits.md)）。`BinaryOp` は `Add`・`Sub`・`Mul`・`Div`・`Rem`・`BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`、`UnaryOp` は `Neg`・`Not`・`Pos`（`name()` は宣言ファイルの `op` の名前）。関数は問い合わせ型と同じく `&Ctx<P>` を受け取り、状態を変えず、同じ引数なら同じ値を返す（`Result<T, CommandError>` も返せる）。左辺の型・右辺の型（二項）・結果の型は、関数のシグネチャから導く。二項ではどちらかの辺、単項では対象の型が、そのパッケージの名前空間の登録済みの `struct`・`enum` でなければならない（違えば `RegistryError::InvalidOperator`。演算子の数が合わない・結果が `()` のときも同じ）。同じ演算子・左辺・右辺の組を二度登録すると `RegistryError::DuplicateOperator`。台本の `impl` と同じ組は、コンパイルのときに `duplicate_impl`。演算子は名前を持たず、`use` なしで使える（台本の `impl` と同じ）。`.doc` を付けられる。`.alias`・`.param_names`・`.defaults` は付けられない（`RegistryError::NoCommand`）。 <!-- rule: command-reg.operators -->
- 問い合わせ型の戻り値は、書き換える引数を持たないときは、`()` にできない（登録が `RegistryError::QueryWithoutValue`）。戻り値が `()` の問い合わせ型の値を式の中で受けると、警告（`call_without_value`。受けた値は `()`）。文としては `@` なしの式の文にならないので、メソッドの形の `@g.set(p, 0)`（[language の 2.2](../language/02-lines.md#22-コマンド行)）か、`@grid::set(&mut g, p, 0)` で書く。副作用型が `()` 以外を返すときは、`@` の文が、値を捨てる（台本は、`let`・`=` の右辺に `@` で書いて、値を受けられる。[language の 2.3](../language/02-lines.md#23-コマンドの戻り値を受ける)）。 <!-- rule: command-reg.query-in-const -->
- 引数の数と型が、台本の呼び出しに合わないときは、コンパイルエラー（`arg_count`・`arg_type_mismatch`）。種類に合わない使い方（副作用型・停止型を式の中で、問い合わせ型を `@` の文で）は `invalid_command_use`、戻り値を `()` とするコマンドの値を受けると警告の `call_without_value`（[language の 2.2](../language/02-lines.md#22-コマンド行)・[language の 2.3](../language/02-lines.md#23-コマンドの戻り値を受ける)）。 <!-- rule: command-reg.call-mismatch -->
- 停止型にだけ、行末の安定 ID（`#id`）を付けられる。副作用型・問い合わせ型には付けられない（`stable_id_not_allowed`。`reason` は `effect`）。 <!-- rule: command-reg.stable-id-only-on-stops -->
- 停止型は、登録のときに、検証の関数を付けられる（`stop_checked`）。VM は、停止の知らせ（`Yield::Stop`）を返す前に、評価済みの引数で呼び、`Err` なら止まらずに実行時エラーにする（`CommandFailed { code, args }`）。 <!-- rule: command-reg.stop-checked -->
- 停止型は、**戻り値の検査**も付けられる（`stop_validated`。引数の検査と一緒に登録する）。ホストが返した値の型が合ったあと、台本へ渡す前に、止まったときの引数と返された値で呼び、`Err` なら、`resume` が実行時エラー（`CommandFailed { code, args }`。位置は VM が付ける）を返す。そのあと、VM は、実行時エラーのあとの状態になる（`run` を続けられず、スナップショットから `restore` できる）。型が合わない値は、従来どおり `BadInput`（VM は停止点のまま）。 <!-- rule: command-reg.stop-validated -->
- 登録の失敗（名前の二重・名前の前半の誤りなど）は、`Registry::package`（まとめるときは `Registry::package_set`）が `Err` で返す。そのとき、登録表は変わらない。 <!-- rule: command-reg.registry-error -->
- 副作用型・問い合わせ型の関数は、戻り値を `Result<T, CommandError>` にできる（`T` は [2.5](#25-rust-の型と-yomi-の型の対応) の型）。`Err` を返すと、VM は実行時エラーとして `run` から返す（[1.5](01-execution/05-errors.md)）。`Result` でない関数は、失敗しないものとして扱う。 <!-- rule: command-reg.result -->
- `CommandError::with_code(コード, [(引数名, 値), …])` は、コード（`パッケージ名.エラー名`。英語の識別子）と、名前つきの引数（`DiagArg`。文字列か整数。小数は文字列にして渡す。`.arg(名前, 値)` で 1 つずつ足せる）を持つ。文面は持たない。表示は、ホスト（CLI は FTL）の責務で、ホストは、コードごとに文面を持つ（知らないコードは、コードと引数をそのまま出す）。位置（モジュール・ラベル・行）は、VM が付ける。実行時エラーの側は、`VmErrorKind::CommandFailed { code, args }`（`command_error()` で取り出せる。VM のコードは `command_failed`）。コア自身が返すもの（パッケージの仕組みの誤り）のコードは、`core.…`（`core_command_error_codes()`）。標準パッケージのコードは、`yomi_std::error_codes()`（spec/packages/*.md の「エラーコード」）。コアの実行時エラーと同じものを返すための `CommandError::integer_overflow()`・`non_finite_float()`・`float_out_of_range()`・`division_by_zero()`・`fixed_overflow()` もある。中断のための `CommandError::interrupted()` もある（上）。 <!-- rule: command-reg.error-with-code -->
- 台本の型は、`Result` の有無に影響されない（`Result<T, _>` を返す関数も、台本からは `T` を返すコマンドに見える）。 <!-- rule: command-reg.result-transparent -->
- **ホストの責務**：関数が `panic` しないのは、ホストの責任である。コアは、`panic` を捕まえない。

## 2.4b 型引数を持つコマンド

```rust
use yomi_core::{Constraint, Ty, TypeArg, Value};

let t = || Ty::Param("T".into());
// fn<T: Serializable>(value: T) -> str
reg.query_generic("json::to_string", Some(Constraint::Serializable), (vec![t()], Ty::Str),
    |_: &Ctx<Json>, ty: &TypeArg, args: &[Value]| -> Result<Value, CommandError> { /* … */ });
// fn<T: Serializable>(s: str) -> Result<T, json::Error>
reg.query_generic("json::from_str", Some(Constraint::Serializable),
    (vec![Ty::Str], Ty::result(t(), json::Error::ty())), from_str);
```

- **補足**：型 `Ty` は、中の型・型の並び・型の名前を、共有の持ち手 `Shared<T>`（`Shared<Ty>`・`Shared<[Ty]>`・`Shared<str>`）で持つ。型を写しても、中身は共有される（[21.4](21-stability.md)）。`Shared` は `Deref` で中身を読み、`Shared::new`・`From`・`.into()` で作る（`Ty::option(Ty::Int)`（`Ty::Option(Shared::new(Ty::Int))` と同じ。ほかに `Ty::list`・`Ty::map`・`Ty::result`）、`Ty::Tuple(vec![Ty::Int, Ty::Str].into())`、`Ty::Param("T".into())`。型引数のない `Struct` の並びは `Shared::default()`）。型の宣言 `TypeDecl`・`TypeParam`・`VariantDecl` は、フィールドを公開せず、関連関数で作り（`TypeDecl::new(名前, 型引数, 中身)`・`TypeParam::new(名前, 制約)`・`VariantDecl::positional("Idle", vec![])`・`VariantDecl::named("Hit", vec![("power".into(), Ty::Int)])`）、メソッドで読む（`name()`・`params()`・`kind()`・`constraints()`・`args()`・`field_names()`）。
- `query_generic(名前, 制約, (引数の型, 戻り値の型), 関数)` は、型引数を 1 つ持つ問い合わせ型のコマンドを登録する。型引数の名前は `T` で、引数・戻り値の型に `Ty::Param("T")` と書く（ほかの名前の `Ty::Param` は `RegistryError::UnknownType`）。制約は、組み込みのトレイト（`Constraint::Eq`・`Ord`・`Key`・`Serializable`。[language の 3.1](../language/03-items/01-functions.md)）か、`None`（それ以外は `RegistryError::InvalidName`）。 <!-- rule: generic-command.query-generic -->
- 関数は `Fn(&Ctx<P>, &TypeArg, &[Value]) -> Result<Value, CommandError>`。引数は登録した順の値で、戻り値は戻り値の型の値にする（型を Rust の型から導かないため、値の形は関数が守る）。 <!-- rule: generic-command.fn-shape -->
- 台本は、`パッケージ::名前(…)` の形で呼ぶ（メソッドの形 `x.to_string()` では呼べない）。型引数は、呼び出しごとに、台本のコンパイルで決める（引数の型と、呼び出しの位置で求められる型。型引数を持つ `fn` と同じ。[language の 3.1](../language/03-items/01-functions.md)）。`?` を付けた呼び出しは、位置の型を、`fn` の戻り値に合わせて `Result<位置の型, E>`（`Option<位置の型>`）として使う（`let c: Config = json::from_str(s)?`）。決まらなければ `cannot_infer_type`。決まった型が制約を満たさなければ `constraint_not_met`。 <!-- rule: generic-command.call-form -->
- 型引数を持つ `fn` の本体で、`T` にその `fn` の型引数を渡すとき、戻り値の型に `T` を含むコマンドは呼べない（実行するまで型が決まらないため。`cannot_infer_type`）。戻り値に `T` を含まないコマンド（`json::to_string`）は呼べる。 <!-- rule: generic-command.pass-type-param -->
- `TypeArg` は、決まった型（`ty()`）、その型からたどれる `struct`・`enum` の宣言（`types()`・`decl(名前)`。型引数は `Ty::Param` のまま。`TypeDecl::kind_with` で入れる）、フィールドの既定値（`field_default(型, フィールド)`。[language の 3.4](../language/03-items/04-structs-enums.md)）を持つ。 <!-- rule: generic-command.type-arg -->
- `.doc`・`.param_names`・`.defaults`・`.charge_by_size`・`.alias`・`.internal` は、`query` と同じく付けられる。 <!-- rule: generic-command.modifiers -->
- `ctx.max_value_bytes()` は、値の大きさの上限（[1.9](01-execution/09-limits.md#19-実行の上限)。`VmConfig::max_value_bytes`）を返す。大きな値を作るコマンドは、先に確かめて、自分の形で失敗を返せる（上限を超える値を返すと、実行時エラー `ValueTooLarge`）。どのコマンドからも呼べる。 <!-- rule: generic-command.max-value-bytes -->
- 宣言ファイル（[2.8](#28-宣言ファイル)）には、`"type_params": [{ "name": "T", "bound": "Serializable" }]` で書き出し、引数・戻り値の型に `T` を書く。 <!-- rule: generic-command.decls -->

## 2.4c 型引数を持つ停止型

```rust
// fn<T: Serializable>(table: store::Table<T>, id: int) -> Option<T>（処理はホスト）
reg.stop_generic("store::get", Some(Constraint::Serializable), (vec![table_of(t()), Ty::Int], Ty::option(t())));
// fn<T: Ord, U>(table: store::Table<U>, field: str) -> T
reg.stop_generic("store::sum", Some(Constraint::Ord), (vec![table_of(u()), Ty::Str], t()));
```

- `stop_generic(名前, 制約, (引数の型, 戻り値の型))` は、型引数を 1 つ持つ停止型のコマンドを、型だけで登録する（パッケージの中だけ）。型引数の名前・制約の書き方と誤りは、`query_generic`（[2.4b](#24b-型引数を持つコマンド)）と同じ。 <!-- rule: generic-stop.register -->
- 型引数は、呼び出しごとに、台本のコンパイルで決める。戻り値を受ける `let`・`=` の型注釈（`let h: Option<Hero> = @store::get(…)`）を先に、次に引数の型を使う。決まらなければ `cannot_infer_type`、制約を満たさなければ `constraint_not_met`。 <!-- rule: generic-stop.decided-at-compile -->
- 2 つめの型引数 `U`（`Ty::Param("U")`）も書ける（`stop_generic`・`query_generic` とも）。`U` は、制約を持たず、引数の型からだけ決まり、停止の知らせ・`TypeArg` には入らない（コンパイル時の型の検査だけに使う）。引数の型に `U` があって決まらなければ `cannot_infer_type`。決まった型は、型引数の検査（[2.5](#25-rust-の型と-yomi-の型の対応) の「型引数の検査」）を受ける。 <!-- rule: generic-stop.second-param -->
- 停止の知らせ（[1.2](01-execution/02-yield.md) の `Yield::Stop`）の `type_arg` に、決まった型（`TypeArg`。[2.4b](#24b-型引数を持つコマンド)）が入る。引数には足さない。 <!-- rule: generic-stop.yield-type-arg -->
- `resume(Input::Return(値))` は、値を、戻り値の型の `T` に決まった型を入れた型と照らす（`struct`・`enum` はフィールド・引数の型まで）。合わなければ `BadInput`。 <!-- rule: generic-stop.resume-type -->
- `.doc`・`.param_names`・`.defaults`・`.alias` は、`stop` と同じく付けられる。 <!-- rule: generic-stop.modifiers -->
- 宣言ファイル（[2.8](#28-宣言ファイル)）には、`query_generic` と同じく `"type_params"` で書き出す。 <!-- rule: generic-stop.decls -->

### コアのコマンドエラーコード

コア自身が `CommandFailed` で返すコード（パッケージの仕組みの誤り。ホストの実装の不具合を示す）。`core_command_error_codes()` と一致する。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `core.bad_args` | `name` | コマンド `name` の引数の型が、関数と合わない |
| `core.decl_only_function` | — | 宣言ファイルから作った登録表で、コマンドを実行しようとした |
| `core.dep_is_self` | `package` | パッケージが、自分自身を `dep` で読もうとした |
| `core.dep_not_declared` | `package`, `dep` | `dep` を、`DEPENDS` に宣言していない |
| `core.dep_not_registered` | `dep` | 依存先のパッケージが、登録されていない |
| `core.package_slice_missing` | — | パッケージの状態スライスが見つからない |
| `core.persistent_type_mismatch` | `package` | パッケージの永続スライスの型が合わない |
| `core.state_type_mismatch` | `package` | パッケージの状態の型が合わない |
| `core.arg_out_of_range` | `command`, `param`, `value`, `range` | 範囲（[2.4](#24-登録の書き方)）のある引数に、範囲の外の値を渡した。`range` は `0..=100` の形 |
| `core.return_out_of_range` | `command`, `value`, `range` | 範囲（[2.4](#24-登録の書き方)）のある戻り値の副作用型・問い合わせ型が、範囲の外の値を返した |

## 2.5 Rust の型と Yomi の型の対応

| Yomi | Rust |
| --- | --- |
| `int` | `i64` |
| `float` | `f64` |
| `fixed` | `Fixed`（`yomi_core::Fixed`。`i64` の内部の値を持つ。`from_bits`・`to_bits`・`from_int`・`from_f64`（最も近い値。範囲外は `None`）・`to_f64`・`to_int`（0 の方へ切り捨て）と、`Display`（台本の `${}` と同じ書き方）を持つ。feature `fixed` で、`fixed` クレートの `I48F16` との相互の `From`（どちらも小数部 16 ビットの 64 ビットで、誤差なし）を持つ） |
| `bool` | `bool` |
| `str` | `String`（所有する UTF-8 文字列） |
| `list<T>` | `Vec<T>` |
| `map<K, V>` | `YomiMap<K, V>`（`Vec<(K, V)>` を持つ、挿入順のマップ。キーの重なりは、戻り値にするときに、あとの値で替える） |
| `Option<T>` | `Option<T>` |
| `Result<T, E>` | `Result<T, E>` |
| `T`（同じ型） | `Box<T>`（再帰型のフィールドに使う。`Option<Box<Self>>` など） |
| `Identity` | `Identity` |
| enum / struct | `#[derive(YomiType)]` を付けた Rust の enum / struct |
| 戻り値なし | `()` |

- Rust の enum / struct に `#[derive(YomiType)]` を付けると、Yomi の enum / struct として、台本から使える。登録表に `registry.ty::<T>()`（パッケージの中では `reg.ty::<T>()`）で登録する。 <!-- rule: host-type.derive -->

  ```rust
  #[derive(YomiType)]
  #[yomi(namespace = "game")]            // 台本での名前は game.Chara
  struct Chara { pub name: String, pub hp: i64, pub tags: Vec<String> }

  #[derive(YomiType)]
  #[yomi(namespace = "game", name = "気分")]   // 台本での名前は game.気分
  enum Mood { Calm, Angry(i64), Mixed(String, Option<i64>) }

  registry.ty::<Chara>()?;
  registry.ty::<Mood>()?;
  ```

  - **名前**：型の名前は `名前空間::型名`。名前空間は `#[yomi(namespace = "…")]` で必ず付ける（`#[yomi(name = "名前空間::型名")]` と、名前に含めてもよい。両方は書けない）。型名は、既定では Rust の型の名前で、`#[yomi(name = "…")]` で変えられる。フィールド・バリアントの名前は、既定では Rust と同じで、フィールド・バリアントに付けた `#[yomi(rename = "…")]` で変えられる（`#[yomi(rename = "tilemap")] map: String`）。型に付けられる属性は `namespace`・`name`・`alias`、フィールドに付けられる属性は `rename`・`alias`・`default`・`private`、バリアントに付けられる属性は `rename`・`alias` だけ（知らない項目は、`compile_error!`）。フィールドの名前は、予約語でもよい（[language の 1.5](../language/01-lexical.md#15-予約語と名前の種類)。Rust のフィールド名 `end`・`label` などは、そのまま使える）。バリアントの名前は、予約語にできない（`r#match` などは、`rename` で変える）。 <!-- rule: host-type.name -->
  - **使い方**：台本は、名前空間を `use` して（`use game`）、`game::Chara { name: "案内人", hp: 3, tags: [] }`・`game::Mood::Angry(2)`・`match`・型注釈 `game::Chara` で使う。規則は、台本で宣言した型（[language の 3.4](../language/03-items/04-structs-enums.md)）と同じ。型の診断には、`game::Chara` の形の名前を出す。台本の型は、モジュール付きの名前（`main::Chara`）なので、登録した型と名前がぶつかることはない（名前空間と同じ名前のモジュールは作れない。`duplicate_module`）。 <!-- rule: host-type.use -->
  - **使える形**：名前つきフィールドの struct（フィールドなしの `struct A {}` も可）と、unit バリアント・タプル形式のバリアントの enum。ジェネリクス・ライフタイム・`where`・名前なしのタプル struct・`struct A;`・波括弧形式のバリアント・判別値・バリアントのない enum は、`compile_error!`（日本語）。手書きで実装するときは、`YomiType`・`YomiDecl`（`decl()` が `TypeDecl`）・`IntoValue`・`FromValue` を実装する。 <!-- rule: host-type.shapes -->
  - **非公開のフィールド**：struct のフィールドは、Rust で `pub` だけを付けて書いたもの（`pub name: String`）が台本から見て公開になり、それ以外（`pub` なし、`pub(crate)` などの範囲付き）は台本から見て非公開のフィールドになる（[language の 3.4](../language/03-items/04-structs-enums.md)）。Rust で `pub` のフィールドを台本から隠すときは `#[yomi(private)]` を付ける。台本で非公開のフィールドを使えるのは、その型を登録したパッケージのソース（[3.1a](03-packages.md#31a-パッケージのソース)）の中だけ。パッケージに属さない型（`registry.ty::<T>()`）の非公開のフィールドは、どの台本からも使えない。Rust の側の値の作り方・読み方は変わらない。 <!-- rule: host-type.private-fields -->
  - **旧い名前と既定値**：セーブ（[host/04-save/](04-save/README.md)）に入った値を、型の宣言を変えたあとも読めるようにする属性。serde の `alias`・`default` と同じ働きである。
    - `#[yomi(alias = "旧い名前")]` は、型・フィールド・バリアントの旧い名前を足す（何度でも書ける）。型の旧い名前は `名前空間::型名` で書く。ロードは、旧い名前の値を、今の名前の値として読む（[4.6](04-save/06-load.md) の「型の形の合わせ方」）。台本からは、旧い名前を書けない。 <!-- rule: host-type.alias -->
    - `#[yomi(default)]` は、フィールドの既定値を Rust の `Default::default()` にする。`#[yomi(default = "パス")]` は、引数のない関数 `パス`（`fn() -> フィールドの型`）の戻り値にする。既定値は、登録のときに 1 回だけ求めて値にする（その関数は、呼ぶたびに同じ値を返さなければならない）。 <!-- rule: host-type.default-attr -->
    - 既定値のあるフィールドは、ロードでの補い（フィールドが足されたセーブを読むとき）と、台本の struct のリテラルの最後の `..`（[language の 3.4](../language/03-items/04-structs-enums.md)）に使う。 <!-- rule: host-type.default-on-load -->
    - 旧い名前が、今の名前・ほかの旧い名前と重なると、`compile_error!`（日本語）。登録表に直接登録するときは、`InvalidTypeDecl`（型の旧い名前が、ほかの登録した型の名前と重なるときも）。 <!-- rule: host-type.alias-clash -->
    - 手で `TypeDecl` を作るときは、`.with_alias(旧い名前)`・`.with_field_alias(フィールド, 旧い名前)`・`.with_variant_alias(バリアント, 旧い名前)`・`.with_field_default(フィールド, 値)` で付け、`aliases()`・`field_aliases(フィールド)`・`variant_aliases(バリアント)`・`field_default(フィールド) -> Option<&Value>` で読む。既定値の型がフィールドの型と違えば、登録のときに `InvalidTypeDecl`。 <!-- rule: host-type.manual-decl -->

  - **値の形**：`struct` の値は `Value::Struct(Shared<StructValue>)`、`enum` の値は `Value::Enum(Shared<EnumValue>)`。どちらも中身の欄は非公開で、メソッドで扱う（[21.4](21-stability.md)）。
    - `StructShape` は、`struct` の型の形（型名と、宣言の順のフィールド名）。`StructShape::new(型名, フィールド名の並び) -> Shared<StructShape>` で作り、`name()`・`fields()`（`&[Shared<str>]`。セーブに書くときも名前を写さず共有する）・`index_of(名前)` で読む。同じ型の値は、1 つの形を共有する（台本の型は、コンパイラが型ごとに 1 回だけ作る。`#[derive(YomiType)]` の生成コードも、型ごとに 1 回だけ作る）。 <!-- rule: host-value.struct-shape -->
    - `StructValue` は、形と値の並び。`StructValue::new(形, 値の並び)` で作る（値の数はフィールドの数と同じ。違えば panic）。形を持たないときは `StructValue::from_pairs(型名, (フィールド名, 値) の並び)` で作れる（形をその場で作る）。読むのは `ty()`（型名）・`shape()`・`get(フィールド名) -> Option<&Value>`・`values()`（宣言の順）・`fields()`（`(名前, 値)` の並び）。変えるのは `set(位置, 値) -> 以前の値`。取り出すのは `into_values()`。 <!-- rule: host-value.struct-value -->
    - `EnumValue` は、型名・バリアント名・引数。`EnumValue::new(型名, バリアント名, 引数の並び)` で作り、`ty()`・`variant()`・`args()`・`into_args()` で読む。 <!-- rule: host-value.enum-value -->
    - どちらも、値の大きさ（[1.9](01-execution/09-limits.md#19-実行の上限) の数え方）を中に持ち、変えたときに直す（数え方は変わらない）。 <!-- rule: host-value.size -->
    - 等しさは、型名・フィールド名（またはバリアント名）・値がすべて等しいこと。セーブ・永続データ・JSON の書き方は、形を共有するかどうかによらない。 <!-- rule: host-value.equality -->
  - **`Option`・`Result` の値の形**：`Option<T>` の値は `Value::Option(OptionValue)`、`Result<T, E>` の値は `Value::Result(ResultValue)`。`Value` の複製は、中身を共有するだけで写さない（`str`・`list`・`map`・`struct`・`enum` と同じ）。作るときは `Value::some(v)`・`Value::none()`・`Value::option(Option<Value>)`・`Value::ok(v)`・`Value::err(v)`・`Value::result(Result<Value, Value>)`、読むときは `OptionValue::get() -> Option<&Value>`・`ResultValue::get() -> Result<&Value, &Value>`（`value.as_option()`・`value.as_result()` からも）、取り出すときは `OptionValue::into_option`・`ResultValue::into_result`（共有されていれば写す）を使う。台本から見た値渡しのセマンティクス（[language の 4.1](../language/04-types/01-overview.md)）は変わらない。 <!-- rule: host-value.option-result -->
  - **値の文字列**：`Value` は、`Program` と feature なしで文字列にできる。表記は環境によらず同じで、変えるときは互換のない変更として扱う。
    - `Display` と `Value::to_text()` は、`${}` の表記（[language の 6.1](../language/06-expressions/01-overview.md)）。`str` は中でも引用符なしで書く。`Value::to_repl_text()` は、`str`・`char` を引用符で囲んで逃がし、`Identity` を `id` も含めて書く（[7.2.4](07-repl/02-input-kinds.md)）。文字列の中身と区切りが紛れないので、ログ・状態の比較には `to_repl_text()` を使う。 <!-- rule: host-value.display -->
    - `struct` は `Bomb { fuse: Some(3), exploded: false }`（宣言の順）、`enum` は `Cell::Wall`・`Cell::Item(2)`・`Msg::Move { x: 1 }`、`map` は `map { キー: 値 }`（挿入の順。空は `map {}`）、タプルは `(1, 2)`・`(1,)`、`Range` は `0..3`、単位は `()`。型の名前にモジュールは付けない（名前の同じ別のモジュールの型は、見分けられない）。 <!-- rule: host-value.display-shapes -->
    - 台本の `${}` と違い、非公開のフィールドも `#[yomi(private)]` のフィールドもすべて書き、台本の `impl Display` は使わない。 <!-- rule: host-value.display-private -->
    - **補足**：`Debug` は Rust の構造をそのまま書くもので、表記を約束しない。ハッシュだけが要るときは `yomi_std::hash::of`（[packages/hash.md](../packages/hash.md)）。
  - **`Value` のままの変換**：`Value` も `FromValue`・`IntoValue` を実装する（そのまま渡す）。`fn` の戻り値の一部だけを Rust の型にするときに使う（`<(Value, Vec<Event>)>::from_value(&v)`）。`Value` には決まった台本の型がない（`YomiType` を実装しない）ので、コマンドの引数・戻り値・ホスト変数の型には使えない（Rust のコンパイルエラー）。`FromValue`・`IntoValue` は `YomiType` を前提にしないので、型も要るジェネリックな関数は `T: FromValue + YomiType` と書く。 <!-- rule: host-value.value-conversion -->
  - **型引数を持つ登録した型**：`reg.ty_with_params::<T>(&["T"])` は、型 `T` を、名前だけの型引数を持つ型として登録する（パッケージの中だけ。`store::Table<T>`）。型引数は値に入らず（フィールドの型に型引数を書けない。`UnknownType`）、台本の型の検査だけに使う。名前は識別子で、重ならない（`InvalidTypeDecl`）。台本は `store::Table<Hero>` と型引数を書き、値は `store::Table { name: "hero" }` で作る（型引数は、型注釈・引数の型から決まる）。 <!-- rule: host-type.type-params -->
  - **型引数の検査**：`.check_type_args(関数)` は、直前に登録した型の型引数を、台本のコンパイルで確かめる関数（`TypeArgCheck = fn(&[TypeDecl], &[Ty]) -> Option<TypeArgProblem>`。台本の型の宣言と、型引数）を付ける。型注釈・コマンドの引数の型に、その型が型引数を決めて現れたところで呼び、問題（`TypeArgProblem::NotStruct`・`Generic`・`MissingField(フィールド)`。`#[non_exhaustive]`）を返せば、エラー `invalid_type_arg`（[language の 13.5](../language/13-diagnostics/05-codes.md)）。型引数がまだ型引数のまま（`fn` の型引数）のところでは呼ばない。 <!-- rule: host-type.check-type-args -->
  - **フィールドの許す値**：`registry.allowed_field_values(型, フィールド)` は、登録した `struct` の `str` のフィールド 1 つに、許す値の集合（初めは空）を持たせる。値は `registry.allow_field_values(型, フィールド, &[値, …])` で足し（同じ値を二度足しても 1 つ。空の値は `InvalidTypeDecl`）、`registry.field_value_doc(型, フィールド, 値, 説明)` で説明（Markdown）を付ける（許していない値なら `InvalidTypeDecl`）。`registry.allowed_field(型, フィールド)` で読む。型がなければ `UnknownType`、`str` のフィールドでなければ `InvalidTypeDecl`。台本は、その型の構造体リテラルにそのフィールドを書くとき、許す値の文字列の定数だけを書ける（外れればコンパイルエラー `value_not_allowed`、文字列のリテラルでなければ `literal_required`。定数の初期値では、評価した文字列で確かめる）。フィールドへの代入（`t.name = "hero"`）も同じで、複合代入は `literal_required`。`..base` で写したフィールドと既定値は確かめない。診断の引数 `command` は型の名前、`param` はフィールドの名前。LSP は、そのフィールドの文字列の中で許す値を補完し、ホバーで説明を出す（[host/06-cli/12-lsp.md](06-cli/12-lsp.md)）。宣言ファイル（[2.8](#28-宣言ファイル)）には、フィールドの `allowed`・`allowed_docs` で書き出す。`yomi` コマンドは、`yomi.toml` の `[store.tables]` の表の名前を `store::Table` の `name` に許す（[packages/store.md](../packages/store.md)）。 <!-- rule: host-type.allowed-field-values -->
  - **フィールドの範囲**：`registry.field_range(型, フィールド, 範囲)` は、登録した `struct` の `int` のフィールド 1 つに、許す値の範囲（[2.4](#24-登録の書き方) の引数の範囲と同じ書き方）を持たせる。`registry.field_range_of(型, フィールド)` で読む。型がなければ `UnknownType`、`int` のフィールドでない・すでに範囲がある・下限が上限より大きいなら `InvalidTypeDecl`。ホストから台本へ入る値は、値の中（`list` の要素・`Option` の中・フィールドの値なども）のこの型のフィールドを確かめる：停止型の答え（`resume`）は、範囲の外なら誤り `answer_out_of_range`（VM は停止点のまま）、`Registry::value_from_json`（[2.8a](#28a-宣言ファイルを足すadd_decls)）は、範囲の外なら `DeclErrorKind::OutOfRange`（場所は `型.フィールド`）。台本がその型の構造体リテラル・フィールドへの代入に整数のリテラルを書くとき（定数の初期値では評価した値）、範囲の外ならコンパイルエラー `value_out_of_range`（`command` は型の名前、`param` はフィールドの名前）。リテラルでない式・`..base` で写したフィールド・既定値・複合代入は確かめない。LSP のホバーと説明（[host/19-reference.md](19-reference.md)）は、型の後ろに範囲を出す。宣言ファイル（[2.8](#28-宣言ファイル)）には、フィールドの `range` で書き出す。 <!-- rule: host-type.field-range -->
  - **登録の規則**：登録する型は、上の `ty_with_params` のほかは、型引数を持てない（[language の 4.4](../language/04-types/04-generics.md)）。トレイトは登録しない。台本は、登録した型にトレイトを実装できる（トレイトのモジュールで。[language の 3.6](../language/03-items/06-traits.md)）。型 `Ty` の `Dyn(トレイト名)` は、台本の `dyn` の型で、ホストの登録には使えない。フィールド・バリアントの型は、この表の型か、**先に登録した**型でなければならない（なければ `UnknownType`）。ただし、自分自身は使える（`#[derive(YomiType)]` の `Vec<Self>`・`Option<Box<Self>>` など。登録した型どうしの相互の再帰は、使う型を先に登録する決まりで作れない）。既定値を作るのに自分自身が要る型（自分自身を直に持つフィールド、最初のバリアントの引数）は `RecursiveType`（[language の 4.1](../language/04-types/01-overview.md)）。`map` のキーの型は、[language の 4.3](../language/04-types/03-values.md) の規則に従う（`InvalidMapKey`）。入れ子は 32 まで（`TypeTooDeep`）、型の大きさは 256 個、既定値の大きさは値 4,096 個まで（`TypeTooLarge`。数え方は同じ 4.3）。フィールド・バリアントの名前は、識別子で、重ならない（`InvalidTypeDecl`）。フィールドの名前は予約語でもよいが、バリアントの名前は予約語にできない（`InvalidTypeDecl`）。同じ名前の型・コマンド・変数・別名の二重登録は、`DuplicateType`・`DuplicateCommand`。パッケージの中では、名前空間がパッケージの名前でなければならない（`InvalidName`）。失敗したとき、登録表は変わらない。 <!-- rule: host-type.registration-rules -->
  - **ソースの型**：パッケージのソース（[3.1a](03-packages.md#31a-パッケージのソース)）が宣言した `struct`・`enum`（`tween::Track<T>`）も、コマンドの引数・戻り値・ホスト変数の型（[2.7](#27-変数の宣言)）・登録する型のフィールドとバリアントの引数に使える。型引数も書く（`tween::Track<float>`。Rust の側は、その型に `YomiType`・`IntoValue`・`FromValue` を手で実装した型。`yomi_std::tween::Track<f64>` など）。
    - 登録表は、ソースを登録したとき（`reg.source`・`reg.module`）に構文解析し、宣言した型の名前と型引数の数を覚える。ソースの型を使うには、そのパッケージを先に登録する（なければ `UnknownType`）。型引数の数が違えば `TypeArgCount`（引数 `name`・`used_by`）。ソースが構文エラーのときは、型を覚えない（誤りは、そのソースをコンパイルするときの診断になる）。 <!-- rule: host-type.source-types -->
    - 型引数の制約（`T: Lerp`）は、登録では確かめない。制約を満たさない型引数の値は、制約のある `fn` に渡すところで、台本のコンパイルの診断になる。 <!-- rule: host-type.constraints-unchecked -->
    - ソースの型は、`map` のキーにできない（`InvalidMapKey`）。入れ子の深さ（`TypeTooDeep`）は、ソースの型を 1 段と数える。 <!-- rule: host-type.source-type-not-key -->
    - ソースの型を使うコマンド・変数・型を登録すると、そのパッケージを `use` しない台本だけのプログラムにも、そのソースが入る（[3.1a](03-packages.md#31a-パッケージのソース)）。 <!-- rule: host-type.source-type-order -->
  - 登録した型は、コマンドの引数・戻り値・ホスト変数の型（[2.7](#27-変数の宣言)）・問い合わせの戻り値に使える。`let x = @cmd(…)` で、`struct`・`enum` を返すコマンドの戻り値を受けられる。 <!-- rule: host-type.usable-where -->
  - 登録した型は、セーブに入る（宣言の形がスキーマ表の型表に入る。[4.3](04-save/03-body.md)）。宣言が変わったときは、ロードが値を今の形に合わせる（[4.6](04-save/06-load.md) の「型の形の合わせ方」。既定値のあるフィールドの追加・バリアントの追加・順序の変更・`alias` で残した名前の変更）。合わせられない変更は、台本の型と同じく `LoadPolicy` に従う（`changed_types`）。 <!-- rule: host-type.saved -->
- `usize` や `i32` など、上の表にない整数型は、受け付けない。 <!-- rule: host-type.unsupported-ints -->

## 2.6 糖衣の束縛

```rust
reg.bind(Sugar::Plain,  "ui::say");      // 素の行  (text: str)
reg.bind(Sugar::Quote,  "ui::say_as");   // 引用行  (identity: Option<Identity>, text: str)
reg.bind(Sugar::Choice, "ui::choose");   // 選択
reg.ignore(Sugar::Choice);                 // 無視（検査だけ行う）
```

- 糖衣の種類は、`Plain`（素の行）・`Quote`（引用行）・`Choice`（選択）の 3 つ（[台本DSL の 2.2](../dsl/script/02-sugar.md#22-糖衣の種類と引数の形)）。 <!-- rule: sugar.kinds -->
- 束縛できるのは、**停止型**のコマンドだけである。副作用型・問い合わせ型を束縛すると、エラー。 <!-- rule: sugar.stop-only -->
- 束縛されたコマンドの引数と戻り値の型は、糖衣の引数の形（[台本DSL の 2.2](../dsl/script/02-sugar.md#22-糖衣の種類と引数の形)）に、合っていなければならない。合わなければ、`bind` がエラーを返す。 <!-- rule: sugar.arg-shape -->
- `ignore` は、その種類の糖衣を、コンパイルは通すが、コードを生成せず、停止点にもしない（[台本DSL の 2.3](../dsl/script/02-sugar.md#23-束縛)）。 <!-- rule: sugar.ignore -->
- 束縛も無視もされていない糖衣を、台本に書くと、コンパイルエラー。 <!-- rule: sugar.unbound -->
- 同じ種類を、二度束縛するとエラー。`ignore` も同じ（束縛か無視かのどちらかを、種類ごとに一度だけ指定できる）。 <!-- rule: sugar.bind-once -->
- 素の行・引用行・選択は、引数の形が違うので、それぞれ別の停止型コマンドに束縛する（素の行は `(text: str)`、引用行は `(identity: Option<Identity>, text: str)`、選択は `(options: list<str>, ids: list<Option<str>>) -> int`）。 <!-- rule: sugar.per-kind -->

## 2.7 変数の宣言

ホストは、台本から読み書きできる**変数**を、登録表に宣言できる。

```rust
// パッケージの中（`Package::register`）
reg.var::<i64>("ui::text_speed", Kind::Persistent, 3);
reg.var::<String>("ui::player_name", Kind::Save, String::new());
reg.var::<bool>("game::debug", Kind::Save, false).read_only();
reg.var::<Vec<Chara>>("game::party", Kind::Save, vec![]).doc("パーティ");

// `Registry` に直接（パッケージに属さない）
reg.var::<i64>("game::chapter", Kind::Save, 1)?;
```

- 名前は、`パッケージ名::変数名`（パッケージの中では、前半が `NAME` でなければならない）。コマンドと同じ名前空間の規則に従い、同じ名前の二重登録はエラー（[2.2](#22-コマンドの名前)）。変数名の部分は、予約語でもよい。 <!-- rule: host-var.name -->
- 型は、`int`・`float`・`fixed`・`bool`・`str`・`Identity`・`list`・`map`・`Option`・`Result`・タプル（Rust の `()`・`(A,)`・`(A, B, …)`。要素は 0〜12 個）・登録した `struct`・`enum`（[2.5](#25-rust-の型と-yomi-の型の対応)。先に登録する）と、それらの組み合わせ。初期値は、その型の値（`NaN`・`±∞` を含む値は `InvalidVarValue`）。型が使う型の誤りは、[2.5](#25-rust-の型と-yomi-の型の対応) と同じ（`UnknownType`・`InvalidMapKey`・`TypeTooDeep`・`TypeTooLarge`）。 <!-- rule: host-var.types -->
- 複合型の変数は、台本の変数と同じに扱う（[language の 4.1](../language/04-types/01-overview.md)・[language の 5.3](../language/05-statements/03-assign.md)）。`game::leader.hp += 1`・`game::party.push(x)`・`game::flags["a"] = 1` のように、フィールド・添字・メソッドで更新できる。`read_only` の変数は、複合型でも、台本から更新できない。 <!-- rule: host-var.compound -->
- 種類（`Kind`）は、`Save`（セーブの中の変数。`save var` と同じ）と、`Persistent`（永続データ。`persistent var` と同じ）。[language の 3.3](../language/03-items/03-module-variables.md)。 <!-- rule: host-var.kind -->
- `read_only()` を付けた変数は、台本から代入できない（コンパイルエラー）。 <!-- rule: host-var.read-only -->
- 台本からは、`use パッケージ` のあとで、`ui::text_speed` のように、名前を付けて、読み書きできる（[language の 3.3](../language/03-items/03-module-variables.md)）。パッケージに属さない変数も、名前の前半を `use` する（前半の名前が、モジュールの名前と重なるとエラー）。 <!-- rule: host-var.use -->
- 宣言した変数は、台本で宣言した変数と同じように、セーブ（[4.3](04-save/03-body.md)）・永続データ（[4.5](04-save/05-persistent.md)）に入る。凍結スキーマ（[language の 14.3](../language/14-migrate.md#143-凍結スキーマ)）にも入り、ロードの互換と移行も同じ（追加は登録した初期値で補う、消えたものは捨てる、型が変わったものは `migrate` で移すか `LoadPolicy` に従う。[4.6](04-save/06-load.md)）。 <!-- rule: host-var.saved -->
- パッケージの状態スライス（[host/03-packages.md](03-packages.md)）とは別のものである。スライスは、問い合わせ型・副作用型のコマンドを通して読み書きする。変数は、台本から、名前で直接読み書きする。 <!-- rule: host-var.not-state-slice -->
- ホストは、`vm.get_var("名前")` で読み（`Option<Value>`。登録されていない名前は `None`）、`vm.set_var("名前", 値)` で書ける（`Result`。登録されていない名前は `UnknownVariable`、型が合わないときは `BadInput`。どちらも VM は変わらない）。複合値は、フィールド・引数の名前と型まで調べる。`NaN`・`±∞` を含む値は `NonFiniteFloat`。`read_only` の変数も、ホストからは書ける。 <!-- rule: host-var.get-set -->
- ロールバック（[1.8](01-execution/08-save.md)）では、`Kind::Save` の変数は戻り、`Kind::Persistent` の変数は戻らない。 <!-- rule: host-var.rollback -->

## 2.8 宣言ファイル

[2.8](#28-宣言ファイル) と [2.8a](#28a-宣言ファイルを足すadd_decls)（宣言ファイルの読み書き・値の JSON）は、yomi-core の feature `json`（既定では無効）で使える。`serde_json` に依存する。

- `Registry::export_decls()` は、登録表の内容を、**宣言ファイル**（JSON）として書き出す。 <!-- rule: decls.export -->
- ツール（LSP、`assign-ids`、検査）は、宣言ファイルを読む。ホストの Rust のコードを読み込まなくても、台本を検査できる。`Registry::from_decls(json)` は、宣言ファイルから、関数を持たない登録表を作る（検査のためだけに使える）。 <!-- rule: decls.tools-read -->
- CLI：`yomi decls`（組み込みの登録表の宣言ファイルを標準出力へ）、`yomi check <台本> [--decls <ファイル>]`（台本を実行せずに検査する。`--decls` があれば、宣言ファイルから作った登録表で検査する）。 <!-- rule: decls.cli -->

### 形式

```json
{
  "format": "yomi-decls",
  "version": 3,
  "packages": [
    { "name": "audio", "version": 1, "depends": [], "std": true }
  ],
  "commands": [
    {
      "name": "audio::bgm",
      "kind": "effect",
      "package": "audio",
      "params": [ { "name": "name", "type": "str" },
                  { "name": "volume", "type": "float", "default": 1.0 } ],
      "returns": null,
      "aliases": ["sound::bgm"],
      "doc": "BGM を再生する"
    }
  ],
  "variables": [
    { "name": "ui::text_speed", "type": "int", "kind": "persistent",
      "default": 3, "read_only": false }
  ],
  "types": [
    { "name": "game::Chara", "kind": "struct",
      "fields": [ { "name": "name", "type": "str" } ] },
    { "name": "game::Mood", "kind": "enum",
      "variants": [ { "name": "Happy", "fields": [] }, { "name": "Angry", "fields": [ { "type": "int" } ] } ] }
  ],
  "operators": [
    { "op": "add", "lhs": "geom::Vec2", "rhs": "geom::Vec2", "returns": "geom::Vec2", "package": "geom" },
    { "op": "neg", "lhs": "geom::Vec2", "rhs": null, "returns": "geom::Vec2", "package": "geom" }
  ],
  "sugar": { "plain": "ui::say", "quote": "ui::say_as", "choice": "ui::choose" }
}
```

- `format` は `"yomi-decls"` で固定。`version` は、形式の版数（整数）で、今は 3。項目を足すだけの変更では、上げない（3 は、知らずに読むと型を誤る `mut` を足したので上げた）。読む側は、知らない項目を無視する。読めるのは 1〜3（1 は引数の既定値を持たない。1・2 は書き換える引数を持たない）で、ほかの版は読まない（`UnsupportedVersion`）。 <!-- rule: decls.format-version -->
- `kind`（コマンド）は、`"effect"`・`"query"`・`"stop"`（[2.3](#23-コマンドの種類)）。乱数つき問い合わせ型は `"query"` として書き出す（台本からの使い方が同じため）。`kind`（変数）は、`"save"`・`"persistent"`（[2.7](#27-変数の宣言)）。`kind`（型）は、`"struct"`・`"enum"`（[2.5](#25-rust-の型と-yomi-の型の対応)）。 <!-- rule: decls.kind -->
- `package`（コマンド）は、コマンドを提供するパッケージ（パッケージのコマンドだけ。`use` が要る。副作用型・問い合わせ型には必ずある）。 <!-- rule: decls.package -->
- `type` は、台本の型の書き方の文字列（`"int"`、`"fixed"`、`"list<str>"`、`"map<str, int>"`、`"Option<Identity>"`、登録した型の名前 `"game::Chara"`）、ソースの型 `"tween::Track<float>"`）。 <!-- rule: decls.type -->
- `returns` は、型の文字列。戻り値なしは `null`。 <!-- rule: decls.returns -->
- `params` の `name` は、登録のときに付けたときだけ入る（なければ省く）。`aliases` は、旧名の並び（名前の昇順。なければ空）。`doc` は、付けたときだけ入る。`deprecated` は、非推奨の印（[2.2](#22-コマンドの名前)。代わりに書くもの）を付けたときだけ入る。`doc` は、変数・型にも付けられる。 <!-- rule: decls.param-name -->
- `params` の `mut` は、書き換える引数（`Mut<T>` で受ける引数）のときだけ `true` で入る（なければ省く）。`type` は `T` の型。`mut` の引数は `default` を持たない（持つと `invalid_value`）。 <!-- rule: decls.param-mut -->
- `params` の `allowed` は、許す値の印（[2.4](#24-登録の書き方)）のある引数のときだけ、許す値の配列（昇順。空もある）で入る（なければ省く）。読むと、同じ印と値を持つ。 <!-- rule: decls.param-allowed -->
- `params` の `allowed_docs` は、許す値に説明を付けたときだけ、`{ 値: 説明 }` で入る（説明のない値は省く）。 <!-- rule: decls.param-allowed-docs -->
- `params` の `allowed_keys` は、許すキーの印（[2.4](#24-登録の書き方)）のある `map` の引数のときだけ、`{ "by": 値の引数の名前, "keys": { 値: [キー, …] } }`（キーは昇順。キーのない値は省く）で入る（なければ省く）。キーに説明を付けたときは、加えて `"docs": { 値: { キー: 説明 } }`（説明のあるものだけ）。読むと、同じ印とキーを持つ（`by` の引数の `allowed` を先に読む）。 <!-- rule: decls.param-allowed-keys -->
- `params` の `range` と、コマンドの `returns_range`、型のフィールドの `range` は、範囲（[2.4](#24-登録の書き方)・[2.5](#25-rust-の型と-yomi-の型の対応)）のあるときだけ、`{ "min": 下限, "max": 上限 }`（ない端は省く）で入る。読むと、同じ範囲を持つ。`int` でないもの・下限が上限より大きいものは、読み込みの誤り。 <!-- rule: decls.ranges -->
- `infix`（コマンド）は、中置で呼べる問い合わせ型（[2.4](#24-登録の書き方) の `.infix()`）のときだけ `true` で書き出し、なければ `false` として読む。 <!-- rule: decls.infix -->
- `constant`（コマンド）は、定数の問い合わせ型（[2.4](#24-登録の書き方) の `query_const`）のときだけ `true` で書き出し、なければ `false` として読む。問い合わせ型でない・書き換える引数・型引数を持つコマンドに `true` があると、読み込みのエラー（`Registry` の `InvalidParams`）。宣言ファイルの登録表は、コマンドの関数を持たないので、値を次のように扱う。 <!-- rule: decls.constant -->
  - `from_decls` で作った登録表では、定数式の中の呼び出しの型だけを確かめ、値は分からないものとする。その値から決まる診断（0 での割り算、`const fn` の計算の失敗など）は出さない。値の分からない呼び出しを使わない定数と `const fn` は計算し、診断も出す。 <!-- rule: decls.constant-unknown -->
  - `set_dialect_registry`（[20.3](20-dialects.md#203-設定)）で渡した登録表に、名前・引数・戻り値の型が同じコマンドがあれば、その関数で値を計算する。 <!-- rule: decls.constant-dialect-registry -->
  - `add_decls` で足したコマンドの値は、戻り値の型の初期値になる（実行したときに初期値を返すため）。 <!-- rule: decls.constant-added -->
- `internal`（コマンド）は、パッケージのソースの中からだけ呼べるコマンド（[3.1a](03-packages.md#31a-パッケージのソース)）のときだけ `true` で書き出し、なければ `false` として読む。 <!-- rule: decls.internal -->
- `type_params`（コマンド）は、型引数を持つ問い合わせ型（[2.4b](#24b-型引数を持つコマンド)）・停止型（[2.4c](#24c-型引数を持つ停止型)）のときだけ書き出す。要素は 1 つで、`name` は `T`、`bound` は制約の名前（`Eq`・`Ord`・`Key`・`Serializable`。なければ省く）。ほかの形・副作用型のコマンドは、読み込みのエラー（`InvalidValue`）。引数・戻り値の型には、2 つめの型引数 `U`（[2.4c](#24c-型引数を持つ停止型)）も書ける（`type_params` には書かない）。 <!-- rule: decls.type-params -->
- 型のフィールドの `allowed`・`allowed_docs` は、許す値の印（[2.5](#25-rust-の型と-yomi-の型の対応)）のあるフィールドのときだけ、コマンドの引数と同じ形で入る（なければ省く）。読むと、同じ印と値を持つ。 <!-- rule: decls.field-allowed -->
- `params`（型）は、型引数を持つ登録した型（[2.5](#25-rust-の型と-yomi-の型の対応) の `ty_with_params`）のときだけ書き出す（型引数の名前の配列。`"params": ["T"]`）。型引数の検査（`check_type_args`）は、宣言ファイルには入らない（読み込んだ登録表では、型引数を確かめない）。 <!-- rule: decls.type-generic-params -->
- `packages` の項目の `source` は、パッケージのルートのモジュールのソース（[3.1a](03-packages.md#31a-パッケージのソース)）の文字列。持つときだけ書き出す。ソースの中の属性（`#[deprecated]`・`#[non_exhaustive]`。[language/03-items/09-attributes.md](../language/03-items/09-attributes.md)）も、そのまま書き出し、読むと同じ意味を持つ。 <!-- rule: decls.package-source -->
- `packages` の項目の `modules` は、パッケージの下のモジュールのソース（`reg.module`）を、ルートからの相対のパスをキーにしたオブジェクト（`{ "widgets": "…" }`）。持つときだけ書き出す。読むと、同じ下のモジュールを持つ。オブジェクトでない・値が文字列でなければ `wrong_type`。 <!-- rule: decls.package-modules -->
- `params` の `default` は、引数の既定値（付けたときだけ入る。値の書き方は、変数の `default` と同じ）。`default` を持つ引数は `name` を持ち、末尾に並ぶ（違うと `invalid_value`）。 <!-- rule: decls.param-default -->
- `enum` の `variants[].fields` は、引数の型の並び（`{ "type": … }`。名前はない）。 <!-- rule: decls.enum-variant-fields -->
- `struct` の `fields` の `private` は、非公開のフィールド（[2.5](#25-rust-の型と-yomi-の型の対応)）のときだけ `true` で書き出し、なければ `false` として読む。 <!-- rule: decls.field-private -->
- 型・`fields`・`variants` の `aliases` は、旧い名前（[2.5](#25-rust-の型と-yomi-の型の対応) の `alias`）の配列（昇順）。持つときだけ書き出し、なければ空として読む。`fields` の `default` は、フィールドの既定値（[2.5](#25-rust-の型と-yomi-の型の対応) の `default`。書き方は変数の `default` と同じ）。持つときだけ書き出す。 <!-- rule: decls.aliases -->
- `default`（変数）は、変数の型に合う JSON の値：`int`・`float` は数（`int` は整数の書き方だけ。`float` は整数の書き方も可）、`fixed` は 10 進の文字列（`"1.5"`・`"-3"`。書き出すときは台本の `${}` と同じ書き方、読むときは最も近い値に丸める。範囲外・読めない文字列は誤り）、`bool`、`str`、`Identity` は `{"id", "name"}`、ほかは `json` パッケージ（[packages/json.md](../packages/json.md)）と同じ `serde_json` の既定の形：`()` は `null`、`list`・タプルは配列、`map` はオブジェクト（キーが `int` なら 10 進の文字列）、`Option` は `null`（`None`）か値そのもの、`Result` は `{"Ok": 値}` か `{"Err": 値}`、`struct` はフィールド名をキーにしたオブジェクト（足りないフィールドは、`Option` なら `None`、ほかは誤り）、タプル構造体はフィールド 1 つなら中の値・2 つ以上なら配列、`enum` は引数なし `"名前"`・引数 1 つ `{"名前": 値}`・2 つ以上 `{"名前": [値, …]}`・名前つきフィールド `{"名前": {フィールド: 値, …}}`。`json` パッケージにない形は 2 つ：キーが `str`・`int` 以外の `map` は `[キー, 値]` の組の配列（キーは重ならない。空の `map` は `{}` も読める）、`Identity` は `{"id", "name"}`。`fixed` は数も読める。`Option<Option<T>>` の `Some(None)` は `null` になり、読むと `None`。 <!-- rule: decls.variable-default -->
- `operators` は、登録した演算子（[2.4](#24-登録の書き方)）。`op` は `add`・`sub`・`mul`・`div`・`rem`・`bitand`・`bitor`・`bitxor`・`shl`・`shr`・`neg`・`pos`・`not`、`lhs`・`rhs`・`returns` は型の文字列（`neg`・`pos`・`not` の `rhs` は `null`）、`package` は登録したパッケージ。並びは `op`・`lhs`・`rhs` の昇順。`doc` は付けたときだけ入る。 <!-- rule: decls.operators -->
- `sugar` の値は、束縛した停止型コマンドの名前。`reg.ignore` したものは `null`。束縛も無視もないものは、省く。 <!-- rule: decls.sugar -->
- 配列の並びは、名前の昇順にする（`packages`・`commands`・`variables`・`types`）。出力が、同じ登録表なら、同じになる（差分が見やすい）。書き出しは、2 文字の字下げで整形し、オブジェクトのキーは名前の順に並べる（上の例は、項目の意味を示すもので、並びと改行の位置は実際の出力と違う）。 <!-- rule: decls.sorted -->

### 読み込み（`from_decls`）

- 作った登録表は、台本のコンパイル（検査・LSP・`assign-ids`）にだけ使える。`Registry::is_decl_only()` が真で、コマンドを実行する関数を持たない。`Vm::new` は `VmErrorKind::DeclOnlyRegistry`、`Vm::load` は `LoadErrorKind::DeclOnlyRegistry` を返す。 <!-- rule: decls-load.usable-for -->
- 方言（[20 章](20-dialects.md)）のファイルを含む台本のコンパイルは、変換を実行するので、変換を動かす登録表も渡す（`Registry::set_dialect_registry`。[20.3](20-dialects.md#203-設定)）。渡さなければ、変換は `dialect_failed`（`reason` は `runtime_error`、`detail` は `decl_only_registry`）になる。 <!-- rule: decls-load.dialects -->
- 書き出した宣言から作った登録表で、同じ台本は、同じ診断（コード・位置・引数）になる。`export_decls` → `from_decls` → `export_decls` は、同じ文字列になる。 <!-- rule: decls-load.same-diagnostics -->
- パッケージ（ソースを含む）を、コマンド・変数・型より先に登録する（ソースの型を使えるように）。型は、使う型を先に登録する順に並べ替えて登録する（互いに使い合う型は `RecursiveType`）。名前の重なり・型の誤りなどの登録のエラーは、`DeclErrorKind::Registry`。 <!-- rule: decls-load.packages-first -->
- 壊れた入力でも、パニックしない。誤り（`DeclError`）は、種類（`DeclErrorKind::code()`：`syntax`・`too_large`・`too_deep`・`not_decls`・`unsupported_version`・`missing_field`・`wrong_type`・`invalid_type`・`invalid_value`・`registry`・`out_of_range`）と、場所（`commands[3].params[0].type` の形）を持つ。入力の大きさは 16 MiB まで、JSON の入れ子は 128 まで、型の名前の入れ子は 34 までで、超えると `too_large`・`too_deep`。 <!-- rule: decls-load.no-panic -->
- 同じオブジェクトに同じキーが重なれば、後に書いたものを使う。`f64` で表せない大きさの数は、`syntax` になる。 <!-- rule: decls-load.duplicate-keys -->
- `packages` の項目の `std`（標準パッケージか。`Package::STD`）は、標準パッケージのときだけ `true` で書き出し、なければ `false` として読む。`packages` の項目の `std` が真偽値でなければ `wrong_type`。 <!-- rule: decls-load.package-std -->
- `packages` の項目の `namespace`（`Package::NAMESPACE`）は、`std` 以外の名前空間を持つときだけ書き出す（`"namespace": "sketch"`）。文字列でない、または `"std": true` と `std` 以外の `namespace` を両方書くと `wrong_type`。`"namespace": "std"` は、`"std": true` と同じ。 <!-- rule: decls-load.package-namespace -->
- `variables` の必須項目は `name`・`type`・`kind`・`default`。配列の項目（`packages`・`commands`・`variables`・`types`・`operators`・`sugar`）は、なければ空として読む。 <!-- rule: decls-load.variables-required -->

## 2.8a 宣言ファイルを足す（`add_decls`）

```rust
impl Registry {
    fn add_decls(&mut self, json: &str) -> Result<(), DeclError>;
    fn value_from_json(&self, ty: &Ty, json: &str) -> Result<Value, DeclError>;
}

impl Value {
    fn to_json(&self) -> String;
}
```

- `add_decls` は、実行できる登録表に、宣言ファイルの宣言のうち、まだないものを足す。ホストの Rust のコードなしで、ホストのコマンドを使う台本を動かすためのもの（`yomi test --decls`。[6.17](06-cli/17-test.md)）。 <!-- rule: add-decls.adds -->
- 登録表にすでにあるパッケージ（名前で比べる）は、そのまま使う。宣言ファイルの、そのパッケージのコマンド・変数は足さない。 <!-- rule: add-decls.existing-package -->
- 同じ名前の型・停止型コマンド（パッケージを持たないもの）・変数は、宣言が同じ（型なら定義、コマンドなら引数と戻り値の型、変数なら型と種類）なら足さない。違えば、`DeclErrorKind::Registry`（`DuplicateType`・`DuplicateCommand`）。 <!-- rule: add-decls.same-name -->
- 足した停止型コマンドは、ふつうの停止型コマンドである（ホストが答える）。足した副作用型・問い合わせ型のコマンドは、**代わりの関数**で動く。代わりの関数は、戻り値の型の初期値（変数の初期値と同じ）を返し、ほかに何もしない。 <!-- rule: add-decls.stops -->
- 宣言ファイルの `sugar` にある束縛は、登録表の束縛を置き換える。ないものは、そのまま。 <!-- rule: add-decls.sugar -->
- 誤りのときは、登録表が途中まで変わっていることがある。`from_decls` で作った登録表に足しても、実行できないまま（`is_decl_only()` は真のまま）。 <!-- rule: add-decls.partial-on-error -->
- `value_from_json` は、型 `ty` の値を、宣言ファイルの変数の `default` と同じ書き方の JSON から読む。名前の型は、この登録表で探す。誤りは、宣言ファイルの読み込みの誤り（場所は空）。範囲（[2.5](#25-rust-の型と-yomi-の型の対応)）のあるフィールドが範囲の外なら `DeclErrorKind::OutOfRange`（場所は `型.フィールド`）。`Program::value_from_json` は登録表を持たないので、範囲を確かめない（`resume` が確かめる）。 <!-- rule: decls-json.value-from-json -->
- `Value::to_json` は、値を、`value_from_json` が読む書き方の、空白のない JSON にする。オブジェクトのキーは、名前の順（`map` の挿入の順は保たない。`map` の等しさは順によらない）。関数の値・`Iter`・`Fiber` は、`null`。型の情報は要らない（値が、構造体のフィールド名・バリアント名を持つ）。書いたものは、その値の型を渡した `value_from_json`（台本で宣言した型の値は `Program::value_from_json`。[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）で、同じ値に読み戻せる（`Option<Option<T>>` の `Some(None)` を除く）。 <!-- rule: decls-json.to-json -->
