# 05 外部イベントを待つ

承認や通知の到着のように、いつ来るかわからない外部のイベントを待つ手続きは、数時間から数日、休眠することがあります。yomi では、これを標準パッケージ `event` の停止型コマンド `@event::wait` で書きます。

## 台本から

```yomi script
use std::event

label start {
    承認を待っています。 #waiting
    let r = @event::wait(["approved", "rejected"], Some(86400.0)) #wait_decision
    match r {
        Arrived(name, data) => {
            ${name} が届きました。 #arrived
        }
        TimedOut => {
            期限が切れました。 #expired
        }
    }
    end
}
```

- 1 つ目の引数は、待つイベントの名前の一覧です。どれかが届くまで止まります。
- 2 つ目の引数は、期限（秒）で、`Some(秒)` か `None`（期限なし）です。省くと `None` です。
- 戻り値は `event::Outcome` で、`Arrived(名前, データ)`（届いたイベントの名前と、データの文字列）か `TimedOut` です。`match` で分けます。
- データの形は、ホストが決めます。コアとパッケージは解釈しません。JSON の文字列にして渡すと、台本で `json` パッケージで取り出せます（[06 JSON を扱う](06-json.md)）。

## ホストから

`@event::wait` で止まると、`Yield::Stop` が返ります。待っているあいだは、ふつうの停止点なので、保存できます。ホストは、保存して休眠させ、イベントが届いたら、ロードして値を返します。

```rust
"event::wait" => {
    // The script is waiting. Save it and read the wait condition from the save, as a host does
    // for a script that sleeps for a long time.
    let bytes = vm.save()?;
    let wait = pending_stop(&bytes)?.expect("the save is at a stop point");
    waits.push(format!("{} {:?}", wait.command, wait.args));
    // ... time passes, the process may exit. Later, the event arrives and the host resumes from the save.
    let Some((name, data)) = events.next() else {
        break;
    };
    let (loaded, _report) = Vm::load(&program, &reg, config.clone(), &bytes)?;
    vm = loaded;
    let outcome = Outcome::Arrived(name.to_string(), data.to_string());
    vm.resume(Input::Return(outcome.into_value()))?;
}
```

`pending_stop(&bytes)` は、VM を作らずに、セーブから、待っている停止点（ラベル・安定 ID・コマンド・引数）を読みます。多くの休眠中のセーブから、「どのイベントを待っているか」を引いて、届いたイベントの宛先を決めるのに使います。承認フローのホストは、次のように、待ち条件を出力します。

```text
[wait] event::wait [List([Str("submitted")]), Option(None)]
[wait] event::wait [List([Str("approved"), Str("rejected")]), Option(Some(Float(86400.0)))]
```

## 期限はホストが測る

yomi のコアは、時計を持ちません。期限は、ホストが測り、切れたら `Outcome::TimedOut` を返します。実時間でも、テストのための仮想時間でも構いません。待ち始めた時刻は、セーブに入りません。ロードしたあとで、期限を数え直すか、ホストが別に覚えた時刻から測るかは、ホストが決めます。

ホストが返す値は、検査されます。`names` にない名前の `Arrived` や、期限のない待ちへの `TimedOut` は、`resume` が実行時エラーにします（`event.unknown_event`・`event.unexpected_timeout`）。

## 多くの実行をまとめて扱う

承認フローを業務で動かすと、申請ごとに 1 つの実行があり、何十、何百ものセーブが休眠します。届いたイベントの宛先を選び、期限の来たものを見つけ、ロードして再開し、また保存する。この繰り返しは、クレート `yomi-runs` の `Runs` が引き受けます。

```rust
let clock = ManualClock::new(0);
let mut runs = open(source, dir, &clock)?;
// Each request is a run. It saves itself in the directory at every wait.
for (name, amount) in [("req-1", 8_000), ("req-2", 120_000), ("req-3", 600_000)] {
    let id = RunId::new(name)?;
    runs.start(id.clone(), None)?;
    runs.deliver("submitted", &format!(r#"{{"amount":{amount}}}"#), Some(&id))?;
}
```

- `start` は、実行を作って、最初の待ちまで進めて保存します。`deliver(名前, データ, 宛先)` は、その名前を待っている実行をロードして再開し、次の待ちで保存し直します。宛先が `None` なら、待っているすべての実行に届きます。
- `tick` は、期限が来た実行を `TimedOut` で再開します。期限は、待ちに入った時刻から計算した絶対時刻で、`Runs` の索引に入ります（セーブは変わりません）。時計は `Clock` で替えられ、例では手で進める `ManualClock` を使っています。
- `event::wait`・`flow::wait` 以外のコマンド（例の `ui::say`）は、ホストが渡すハンドラが答えます。値ですぐに返すか、休眠させてあとで `resume` で答えるか、失敗にするかを選べます。
- 保存先は、メモリ（`MemoryStore`）かディレクトリ（`DirStore`）で、データベースには `Store` トレイトを実装します。ディレクトリは、別のプロセスで開き直しても続きから動きます。
- 実行には、ホストが付ける名前（`RunId`）と、`Runs` が振る番号（`RunKey`。グループと連番）があります。台本を変えてロードできなくなったセーブは隔離され（`retry` で直してから読み直す）、実行時エラーになった実行は前の待ちへ戻せます（`revive`）。

詳しくは、[host/12-runs.md](../spec/host/12-runs.md) にあります。

## `yomi run` で

`yomi run` は、`名前 データ` の 1 行で、イベントを届けます。データは省けます。期限のある待ちでは、空行が `TimedOut` です。

```text
approved {"approver":"tanaka"}
```

詳しくは、[packages/event.md](../spec/packages/event.md) にあります。

## 次へ

イベントのデータは、たいてい JSON です。[06 JSON を扱う](06-json.md)へ。
