# 03 Rust に組み込む

台本は、ホスト（Rust のアプリケーション）が動かします。台本は、ホストが登録したコマンドで止まり、ホストが値を返すと続きを実行します。このガイドのホストは、[`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs) にあります。

```text
cargo run -p yomi-std --example approval
```

## 依存

```toml
[dependencies]
yomi-core = "0.4"
yomi-std = "0.4"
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

`compile` は、ソースの並びを型検査して `Program` にします。成功すると警告も返り、誤りは診断の一覧で返ります。コアはファイルを読まないので、ソースはそれぞれ、名前・種類・本文を持つ `Source` で渡します。`approval.script.yomi` は台本（素の行・引用行・安定 ID を書ける）なので `Source::script`、コア言語（`名前.yomi`）なら `Source::core` です。コア言語に台本の構文を書くと、エラー `script_syntax_in_core` になります。ファイルのパスからは、`Source::from_path` で名前と種類が決まります。`Vm` は、`Program` と `Registry` を借りて動きます。`VmConfig` は、実行の上限などの設定です（[07 安全に動かす](07-running-safely.md)）。

借りた参照を持てない場所（ゲームエンジンのコンポーネント・長く生きるタスクなど）に `Vm` を置くときは、`Vm::new_shared(Arc<Program>, Arc<Registry>, config)` を使います。できる `Vm` は、何も借りず（`Vm<'static>`）、`Program` と `Registry` は、最後の `Vm` を捨てたときに解放されます。ロードは `Vm::load_shared` です。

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

毎フレームなど、ホストの側で台本を動かす回数を決めるときは、開始ラベルから動かす代わりに、`vm.start_label("main::update", 引数)` でラベルを引数つきで始められます。ラベルの末尾で `Yield::Returned(戻り値)` が返り、VM は待機中に戻ります。`vm.call_fn("main::draw", 引数)` は、`fn` を呼んで値を返します。止まっている間にも呼べて、VM の状態（乱数を含む）は変わりません。毎フレーム呼ぶなら、`program.label_entry("main::update")`・`program.fn_entry("main::draw")` で名前を前もって解決し、`vm.start_label_entry`・`vm.call_fn_entry` で呼べます。開始ラベルを持たない VM は、`VmConfig::start("")` で作ります（[host/01-execution.md](../spec/host/01-execution.md) の 1.4b）。

## 次へ

停止点では、状態をバイト列に保存できます。[04 保存して再開する](04-save-and-resume.md)へ。
