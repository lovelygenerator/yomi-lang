# 04 保存して再開する

Yomi の特徴は、台本を**止まった点で保存し、あとで再開できる**ことです。保存できるのは、停止点（`vm.run()` が `Yield::Stop` を返した状態）だけです。

## セーブとロード

```rust
let bytes = vm.save()?;
```

`save` が返すのは、チェックサムつきの 1 つのバイト列です。位置・呼び出しの状態（コールスタック）・変数・乱数の状態・停止点の履歴・パッケージごとの状態が入ります。`persistent var` は、全セーブ共通の別のデータで、`save_persistent` で別に取り出します。どちらも、先頭の 32 バイトのヘッダに、データの種類・形式の版数・スキーマの版とハッシュを持ち、`SaveHeader::read` でロードせずに読めます（一覧に版数を出すときなど）。

再開するときは、同じ台本と登録表から `Vm::load` で VM を作ります。別のプロセスでも構いません。

```rust
let (loaded, _report) = Vm::load(&program, &reg, config.clone(), &bytes)?;
vm = loaded;
```

ロードした VM は、保存したときと同じ停止点で止まっています。ホストは、その停止点が求める値を `resume` で返して、続きを実行します。

## `yomi run` で試す

承認フローを、承認待ちまで進めて保存し、別のプロセスで読み込んで再開します（`:save`・`:load` は、`yomi run` の対話コマンドです）。

```sh
printf '\nsubmitted {"amount":120000}\n\n:save wait.save\n:quit\n' | yomi run approval.script.yomi
```

```text
申請を待っています。
[event] submitted
課長の承認を待っています（120000 円）。
[event] approved, rejected (time limit 86400.0 s)
saved to wait.save
```

```sh
printf ':load wait.save\napproved\n\n' | yomi run approval.script.yomi
```

```text
申請を待っています。
loaded from wait.save
[event] approved, rejected (time limit 86400.0 s)
承認されました。購買部へ回します。
(end)
```

2 つ目のプロセスは、申請を受け取る前の状態から始まりますが、`:load` で、承認を待っている点へ移り、`approved` で再開しています。申請の金額や `request` は、セーブに入っていたものです。

## 台本を書き換えたあとでも再開できる

休眠しているセーブがあるあいだに、台本を直したくなります。セーブは、止まったラベルの停止点の**指紋**（各行の内容のハッシュの並び）を持っていて、ロードのとき、直した台本と突き合わせて、止まった位置を探し当てます。行末の**安定 ID**（`#id`）がある行は、ID で決まります。ID も同じ内容の行も見つからなければ、位置を失ったことになり（本文を直した行は、近さで推せても、`Strict` では採りません。公開する台本は、止まる行に ID を付けます）、`LoadPolicy::Strict`（既定）ではロードが失敗します（`position_lost`）。`Lenient` では、推した位置があればそこから続け、なければ、引数なしで始められるラベル（止まっていたラベルか、その呼び出し元）を先頭から始め直します。引数を勝手に作って続けることはしません。ラベルが台本から消えていれば、セーブは無効になり、ロードは失敗します（名前を変えただけなら、移行のファイルに `rename label` を書けば続けられます。下）。

- 止まっている行の本文と選択肢は、保存したときのまま出ます。その行の文を直したときと、`persistent var` や `seen` を読む行は、直した台本といまの値で作り直します。行が使う `fn` や選択肢の `if` だけを直した結果は、次にその行へ来たときに出ます（開発中のリロードでは、すぐ出ます）。
- `call` にも ID を付けられます（`call shop(30) #buy`）。呼び出した先で止まっているセーブは、呼び出し元のどの `call` へ戻るかも持っているので、`call` の引数を直す台本では、`call` にも ID が要ります。
- ID のない停止点と `call` には、`yomi assign-ids 台本.script.yomi` が、自動の ID を書き足します。`--check` なら、書かずに、足りない行を報告します。
- 本文の差し替え表（翻訳）は、`yomi texts update 台本.script.yomi 表.texts` で、直した台本に合わせて書き直せます。直した行の訳はキーを付け替えて残し、原文が変わった訳は `yomi texts check` が `stale`（古い訳）として知らせます。AI エージェントに訳を頼むときは、MCP の `texts_entries`（本文ごとのキー・原文・訳・状態）と `texts_update`（書き直した表を返す。ファイルは書かない）が使えます。
- ラベルのローカル変数（`let`・`for`）は、止まった所の後で読むものだけを合わせます。後ろに `let` を足しても、後で読まない変数を消しても、位置は保たれます。後で読む変数を止まった所の前に足すと、セーブに値がないので、位置を失います（`position_lost`。変数の名前も出ます）。編集中の差し替え（ホットリロード）も同じです。
- `save var` を足したときは、既定値で補います。型を変えたときは、移行のファイル（`名前.migrations.yomi`）を書きます。決まりは、[host/04-save/](../spec/host/04-save/README.md) と [language/14-migrate.md](../spec/language/14-migrate.md) にあります。
- `save var` には、名前のある `fn`（`save var on_rest: fn(int) -> int = heal`）・ラベル（`save var next: label() = town`）と、流れやチャネルの手札（`save var bgm: Option<Fiber<()>> = None`）も置けます。`fn` とラベルは名前で保存するので、名前を変えたときは、移行のファイルに `rename fn v1::game::heal -> game::recover`・`rename label v1::game::town -> game::village` と書きます（止まっているラベルの名前を変えたときも同じです）。書かなかったときや消したときは、型が変わった変数と同じ扱いになります。ラムダ式は置けません（名前がなく、セーブから戻せないため）。
- `struct`・`enum` に既定値のあるフィールドやバリアントを足したとき、宣言の順を変えたときは、ロードが値を名前で今の形に合わせます（`LoadReport::adapted_types`）。フィールドを消したときは `drop 型.フィールド`、フィールドやバリアントの名前を変えたときは `rename`、型の作りを変えたときは `convert type` を、移行のファイルに型ごとに書きます。変数がいくつその型を含んでいても、1 回で済みます。
- ホストが宣言した変数も、凍結スキーマと移行の対象です。ホストの型（`#[derive(YomiType)]`）は、旧い名前を `#[yomi(alias = "旧い名前")]` で、足したフィールドの既定値を `#[yomi(default)]`（`Default` の値）か `#[yomi(default = "関数のパス")]` で書きます。
- 型の変わった変数があるとき、`LoadPolicy::Strict`（既定）はロードを失敗させ、`Lenient` は初期値に戻して続けます（`yomi run --lenient`）。位置を失ったときも同じ分かれ方です。

### リリースの前に互換を確かめる

前のリリースのセーブが読めるかは、`yomi release --dry-run --saves セーブのディレクトリ` で確かめます。凍結スキーマとの差のうち移行で扱っていないものと、実際のセーブが `Strict` でロードできるかを調べ、凍結スキーマは書きません。

`yomi release` は、凍結スキーマと一緒に、停止点ごとのセーブの見本を `schema/v<版>.saves/` に書きます（探索で、それぞれの停止点に最初に着いたときのセーブ）。次の版からは、`yomi compat` が、見本を今の台本に `Strict` でロードし、位置を失ったセーブを失敗として知らせ、ロードしたあとの分岐を探索して実行時エラーを探します。`yomi release` も、旧版の見本を同じように確かめます。

```
yomi compat                       # 見本をすべて確かめる
yomi compat --saves 遊んだセーブ/   # 実際のセーブも足す
yomi compat --allow-lost-positions   # 位置を失ったセーブを警告にして、始め直した続きを確かめる
```

見本は、移行（`migrate`）を書いたあとに、それが旧版のどの停止点のセーブでも通るかを確かめるのに使えます。

ホストの型を含むセーブは、ホストの登録表でしか読めないので、ホストのコード（テストやリリースの前の手順）で、取っておいた前のリリースのセーブを `Vm::load` に `Strict` で渡して確かめます（`cargo run -p yomi-std --example approval -- セーブのディレクトリ`）。

```rust
    let mut loaded = 0;
    for entry in std::fs::read_dir(dir)? {
        let bytes = std::fs::read(entry?.path())?;
        let config = VmConfig::default().load_policy(LoadPolicy::Strict);
        let (_, report) = Vm::load(&program, &reg, config, &bytes)?;
        if !report.migrate_failed_vars.is_empty() {
            return Err(format!("migration failed: {:?}", report.migrate_failed_vars).into());
        }
        loaded += 1;
    }
```

## 関数の値・反復子を持ったまま止まる

関数の値を持つローカル変数は、停止点をまたいで使えます。セーブには、コードではなく、`fn` の名前、またはラムダを書いた位置と捕まえた値が入り、ロードは今の台本から同じ関数を探します。ラムダの本体を書き換えると見つからず、止まっていた位置を失います（既定の `LoadPolicy::Strict` では `position_lost` のエラー、`Lenient` ではラベルの先頭からやり直し。空白などの書式だけの違いは同じとみなします）。

反復子（`Iter<T>`）は途中の状態を持つので、セーブに入りません。反復子を持つ停止点のセーブは、その前の「反復子を持たない停止点」（チェックポイント）の状態と、そこからの入力（再開の値・止まっている間に `set_var` で書いた変数）を持ち、ロードはチェックポイントから台本を実行し直して戻します（再生）。再生ではホストに停止を知らせないので、音や画面などの副作用は二重になりません。副作用型のコマンドは再生でもう一度呼ばれるので、状態を変えずに外へ働きかけるだけのもの（ログを書くなど）は、登録のときに `.skip_on_replay()` を付けます。台本を直して再生が合わなくなったときは、チェックポイントへ戻り、`LoadReport::replay` が理由を知らせます。

## 動いている VM の台本を差し替える

開発中は、台本を保存したら、いまの停止点のまま反映してほしいものです。`vm.reload(&新しい Program)` は、停止点・変数・コールスタック・履歴を、新しい台本へ引き継いだ VM を返します。位置が見つからなければ `Err` で、元の VM は変わりません（`Arc` で持つ VM では `vm.reload_shared(Arc<Program>)`）。`yomi run --watch` は、これをファイルの変更で自動で行い、`:reload` は手動で行います。

## ロールバック

`vm.snapshot()` と `vm.restore()` は、メモリ上の複製で、1 つ前の停止点へ戻せます。バイト列を作らないので軽く、「戻る」操作に向きます。

## 次へ

休眠中のセーブは、外部のイベントで再開されます。[05 外部イベントを待つ](05-waiting-for-events.md)へ。
