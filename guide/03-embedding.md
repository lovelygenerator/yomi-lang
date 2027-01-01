# 03 Rust に組み込む

台本は、ホスト（Rust のアプリケーション）が動かします。台本は、ホストが登録したコマンドで止まり、ホストが値を返すと続きを実行します。このガイドのホストは、[`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs) にあります。

```text
cargo run -p yomi-std --example approval
```

## 依存

```toml
[dependencies]
yomi-core = "0.5"
yomi-std = "0.5"
```

`yomi-core` が、コンパイラと VM とセーブです。`yomi-std` は、標準パッケージ（`event`・`json`・`text` など）です。公開前は、リポジトリのパスを指定します。

## 登録表

台本が使えるコマンドは、`Registry` に登録したものだけです。承認フローのホストは、本文を表示する 1 つのコマンドを自分で作り、標準パッケージをまとめて登録します。そして、素の行（`申請を待っています。` のような、飾りのない行）を、そのコマンドに束縛します。

```rust
let mut reg = Registry::new();
reg.stop::<(String,), ()>("ui::say")?;
yomi_std::register_all(&mut reg)?;
reg.bind(Sugar::Plain, "ui::say")?;
```

`register_all` は、停止型コマンド（`flow::wait`・`event::wait`・`input::text` など。`yomi_std::STOP_COMMANDS`）を持つパッケージも登録します。停止型コマンドに答えないホストは、代わりに `yomi_std::register_compute` を使います。

`reg.stop::<(String,), ()>` は、「`String` を 1 つ受け取り、何も返さない、停止型のコマンド」の登録です。型は、Rust の型から決まります。束縛がないと、台本に素の行を書いたときにコンパイルエラーになります。

## コンパイルと実行

```rust
// `approval.script.yomi` is a script file (plain lines)
let (program, _warnings) = compile(
    &[Source::script("approval", source)],
    &reg,
    &CompileOptions::default(),
)
.map_err(|d| format!("{d:?}"))?;
let config = VmConfig::default().max_cost_per_run(Some(100_000));
let mut vm = Vm::new(&program, &reg, config.clone())?;
```

`compile` は、ソースの並びを型検査して `Program` にします。成功すると警告も返り、誤りは診断の一覧で返ります。コアはファイルを読まないので、ソースはそれぞれ、名前・種類・本文を持つ `Source` で渡します。`approval.script.yomi` は台本DSL（素の行・引用行・安定 ID を書ける）なので `Source::script`、コア言語（`名前.yomi`）なら `Source::core` です。コア言語に台本DSLの構文を書くと、エラー `script_syntax_in_core` になります。ファイルのパスからは、`Source::from_path` で名前と種類が決まります。`Vm` は、`Program` と `Registry` を借りて動きます。`VmConfig` は、実行の上限などの設定です（[07 安全に動かす](07-running-safely.md)）。

借りた参照を持てない場所（ゲームエンジンのコンポーネント・長く生きるタスクなど）に `Vm` を置くときは、`Vm::new_shared(Arc<Program>, Arc<Registry>, config)` を使います。できる `Vm` は、何も借りず（`Vm<'static>`）、`Program` と `Registry` は、最後の `Vm` を捨てたときに解放されます。ロードは `Vm::load_shared` です。1 つの `Program` を多くのスレッドの VM で同時に動かすときは、スレッドごとに `program.unshared()` で写しを作ると、文字列や `enum` の値を作る所でスレッドどうしが待ち合いません。

`vm.run()` は、次の停止点か、台本の終わりまで進みます。

```rust
match vm.run()? {
    Yield::End => break,
    Yield::Stop { command, args, .. } => match reg.command(command).name.as_str() {
        "ui::say" => {
            if let Some(Value::Str(text)) = args.first() {
                shown.push(text.to_string());
            }
            vm.resume(Input::Return(Value::Unit))?;
        }
```

`Yield::Stop` は、止まったコマンド（`command`）と、評価済みの引数（`args`）です。ホストは、コマンドの名前で分け、処理をして、`vm.resume(Input::Return(値))` で戻り値を返します。値の型は、登録したコマンドの戻り値と合っていなければなりません。

毎フレームなど、ホストの側で台本を動かす回数を決めるときは、開始ラベルから動かす代わりに、`vm.start_label("main::update", 引数)` でラベルを引数つきで始められます。ラベルの末尾で `Yield::Returned(戻り値)` が返り、VM は待機中に戻ります。`vm.call_fn("main::draw", 引数)` は、`fn` を呼んで値を返します。止まっている間にも呼べて、VM の状態（乱数を含む）は変わりません。そのため、`random` を引く `fn` は、呼ぶたびに同じ値を返します。引く所がないかは、`program.random_draws(&entry, &registry)` で前もって調べられます。毎フレーム呼ぶなら、`program.label_entry("main::update")`・`program.fn_entry("main::draw")` で名前を前もって解決し、`vm.start_label_entry`・`vm.call_fn_entry` で呼べます。画面のボタンなどで、どの停止点からでも決まったラベルへ移るときは、`vm.jump_label("main::map", 引数)` を使います。今の停止点には答えずに捨て、`call` の積み重ねも捨てて、`start_label` と同じようにラベルを始めます（変数・パッケージの状態・履歴は残ります）。捨てた流れの `defer` は、次の `run` の先頭で、移った先のラベルより前に動きます。移る前に `vm.snapshot()` を取っておけば、`restore` で元の停止点へ戻れます。開始ラベルを持たない VM は、`VmConfig::start("")` で作ります（[host/01-execution/](../spec/host/01-execution/README.md) の 1.4b）。

## 並んで動く流れ（ファイバー）

台本は、`spawn ラベル(引数)` で、ラベルを別の流れ（ファイバー）として始められます（見張りの巡回と会話を並べる、など）。他言語（Unity・Kotlin など）のコルーチンに相当する協調的な仕組みですが、Lua や Python のコルーチンのように `yield` で手動中断・再開するものではありません（Yomi の `yield` はブロックを受け取るラベル専用です）。流れの間では、`channel()` で作るチャネル（`Sender<T>`・`Receiver<T>`）で値を渡せます。待ちは `h.join()`・`rx.recv()` のほか、`join h`・`while let Some(v) = recv rx { … }` とも書けます。いくつかの待ちのうち、先に終わったものを選ぶときは `select { … }` を使い、`@flow::wait(5.0) => …` の腕を足すと時間切れになります。流れの一覧からは、`while let Some(r) = hs.join_next() { … }` で終わった順に結果を受け取れます。チャネルは `close()` で閉じます。`defer tx.close()` と書けば、ブロックを抜けるとき（流れが `cancel` で取り消されたときも）に閉じるので、閉じ忘れを防げます（待ち合ったまま止まるのを防ぐ書き方は、[12 章](12-deadlock.md)）。流れは停止点・`join`・`recv`・`select`・流れの終わりでだけ VM が自動で切り替え、`vm.run()` は、待っている停止点のうち最も早く止まったものを返します。`Yield::Stop` の `fiber` が、止まった流れの番号です（本流は `FiberId::MAIN`）。`vm.resume` は `run` が返した停止点に答え、ほかの流れの停止点には `vm.resume_fiber(fiber, 入力)` で答えます。待っている停止点は `vm.waiting()` で一覧できます。本流でない流れが実行時エラーになると、その流れだけが終わり、ほかの流れは続きます。ホストは `vm.run()` のたびに `vm.failed_fibers()` を見て、流れの番号とエラーを記録できます（台本の側では `h.join()` が `Err(JoinError::Failed(コード))` になります）。`VmConfig::default().record_fibers(true)` にすると、`vm.fiber_events()` で、流れの始まり（始めた流れとラベル）と終わり方も分かります。親子のツリーや、流れの記録を画面に出すときに使います。本流のエラーは、今までどおり `vm.run()` の `Err` です。空の枠への `image::move` のように、対象の無いコマンドは、台本を止めずに警告を残します。`vm.run()` のたびに `vm.command_warnings()` を見て、記録してください（自分のコマンドでは、`ctx.warn(コード, 引数)` を呼んで `Ok` を返します）。`h.cancel()` は、その流れが始めた流れにも及びます。流れがふつうに終わったときとエラーのときは、始めた流れは続きます。続ける側は、`Fiber::parent()` の手札で親の終わり方を見て、自分で終わるかを決められます。`spawn` を使わない台本では、今までと同じに動きます（[language/ の 11.4](../spec/language/11-stops-fibers/04-fibers.md)、[host/01-execution/](../spec/host/01-execution/README.md) の 1.4）。

## 前もってコンパイルする

台本を前もってコンパイルして配るときは、`program.to_bytes(&reg)`（コンパイルに使った登録表を渡す）でバイト列に書き出し、実行の側で `Program::from_bytes(&bytes, &reg)?` で読みます。登録表は、コンパイルしたときと同じ宣言のものを渡します（違うと `registry_mismatch`）。Yomi の版が違うと読めないので、Yomi を上げたら書き出し直します。コマンドラインでは `yomi build 台本 -o 出力` で書き出し、`yomi run 出力` で動かせます。コンパイル済みのプログラムだけを動かすホストは、yomi-core を `default-features = false, features = ["std"]` で使い、コンパイラをビルドから外せます。標準ライブラリのない組み込み機器では `std` も外します（[host/18-compiled.md](../spec/host/18-compiled.md)）。

## 次へ

停止点では、状態をバイト列に保存できます。[04 保存して再開する](04-save-and-resume.md)へ。
