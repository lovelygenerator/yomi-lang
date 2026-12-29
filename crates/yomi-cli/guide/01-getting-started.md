# 01 はじめに

5 分ほどで、台本を動かして書き換えるところまで進みます。そのあとで、このガイドの通しの例を動かします。

## ブラウザで試す

何も入れずに試すなら、[Playground](https://lovelygenerator.github.io/yomi-lang/) を開きます。例の一覧からゲームを選んで「実行」を押し、動いている間にコードの数を書き換えてください。半秒後に差し替わり、ゲームはその場から続きます。

手元のファイルで書くときは、次の `yomi` コマンドを使います。

## `yomi` コマンドを入れる

Rust 1.95 以上があれば、次で入ります。

```sh
cargo install yomi-cli
yomi version
```

Rust がないときは、[Releases](https://github.com/lovelygenerator/yomi-lang/releases) にある、ビルド済みの実行ファイル（0.5.0 から）を PATH の通った所に置きます。

## プロジェクトを作って動かす

`yomi new` は、雛形から新しいプロジェクトのディレクトリを作ります。ここでは、会話を書く雛形 `script` を使います。

```sh
yomi new my-story --template script
cd my-story
yomi run
```

`yomi run` は、本文の 1 行ごとに止まり、Enter で進みます。選択肢は番号で選びます。

```text
案内人「ようこそ。どちらへ行きますか？」
1: 「町へ」
2: 「森へ」
町はにぎやかだ。
（おわり）
```

動いたのは `main.script.yomi` です。

```yomi script
/// プレイヤーに話しかける案内人
identity guide = "案内人"

label start {
    guide「ようこそ。どちらへ行きますか？」 #welcome
    choice {
        「町へ」 #to_town   => jump town
        「森へ」 #to_forest => jump forest
    }
}

label town {
    町はにぎやかだ。 #town
}

label forest {
    森は静かだ。 #forest
}
```

- `label` は、台本のまとまりです。`start` から始まり、`jump` で別のラベルへ移ります。
- `guide「…」` は、`identity` で決めた話し手のせりふです。何も飾らない行は、地の文になります。
- `choice` は選択肢です。行の後ろの `#town` などは、行を見分けるための安定 ID です。付けなくても動きます（[04 保存して再開する](04-save-and-resume.md)）。

## 動かしたまま書き換える

`--watch` を付けて動かし、最初のせりふで止めておきます。

```sh
yomi run --watch
```

別のウィンドウで `main.script.yomi` の「ようこそ。」を好きな言葉に変えて保存すると、止まっている所を保ったまま差し替わります。始めからやり直す必要はありません。

書き換えたら、次の 2 つで確かめます。

```sh
yomi check
yomi test
```

`yomi check` は、動かさずに、型の誤りや未定義の名前を見つけます。`yomi test` は、選択肢をすべてたどり、途中で実行時エラーにならないかを確かめます。

## 絵の動くゲームを作る

`--template` を省くと、毎フレーム絵を描くゲームの雛形になります。

```sh
yomi new my-game
```

ターミナルには絵が出ないので、`yomi run` は図形の数だけを表示します。絵を見ながら作るには、Playground の例の一覧で「新しく作る（雛形）」の「ゲーム（スケッチ）」を選びます。同じ雛形が開きます。自分のアプリに組み込むときは、Bevy で描けます（[09 スケッチを描く](09-sketch.md)）。

雛形は、ほかに `flow`（ホストのコマンドを待つ流れと契約）と `lib`（ライブラリ）があります。既にあるディレクトリには、`yomi init` で作ります。

## プロジェクトにファイルを足す

`yomi new --file` で、ファイルを 1 つずつ足せます。名前はモジュールの名前で、置き場所と拡張子は種類で決まります。

```sh
yomi new --file module combat          # combat.yomi（pub fn とテスト）
yomi new --file script quest::forest   # quest/forest.script.yomi
yomi new --file test combat            # tests/combat.yomi
yomi new --file contract quest::forest # quest/forest.contract.yomi（契約の骨組み）
```

`--dry-run` を付けると何も書かず、`--json` を付けると作るファイルの一覧と中身を JSON で出します（AI エージェントが、書く前に確かめるときに使います）。

## エディタを用意する

VS Code では、[拡張](https://github.com/lovelygenerator/yomi-lang/tree/main/editors/vscode)を入れると、色付け・入力中の診断・補完・デバッガが使えます。拡張は、PATH にある `yomi` コマンドを呼びます。

## 承認フローを動かす

次の章からの、通しの例です。購入申請を受け取り、金額で承認者を決め、承認を待って結果を知らせます。わからない書き方は、あとの章で順に説明します。

新しい空のディレクトリを作り、次を `approval.script.yomi` に保存します。空のディレクトリにするのは、起動ファイルのあるディレクトリより下の `.yomi` が、まとめて 1 つのプログラムとして読まれるからです（`yomi.toml` を持つ下のディレクトリは、別のプロジェクトとして除かれます）。リポジトリを手元に取ってあるなら、`examples/approval/` に同じファイルがあります（あとの章には、リポジトリのルートで動かすコマンドもあります）。

```yomi script
// 購入申請の承認フロー。
// 申請（JSON）が届くと、金額で承認者を決めて、承認を待ち、結果を知らせる。
// 実行: yomi run examples/approval/approval.script.yomi
use std::event
use std::json

// この金額（円）以下の申請は、承認を待たずに通す
save var auto_limit: int = 10000
// 承認を待つ時間（秒）
save var deadline: float = 86400.0
// 処理中の申請（JSON のまま持つ）
save var request: str = ""
// 処理中の申請の金額（円）
save var amount: int = 0

// 金額から、承認者を決める
fn approver_for(price: int) -> str {
    if price > 500000 {
        return "部長"
    }
    return "課長"
}

label start {
    申請を待っています。 #idle
    let r = @event::wait(["submitted"]) #wait_submit
    match r {
        Arrived(name, data) => {
            request = data
            jump review
        }
        TimedOut => {
            end
        }
    }
}

label review {
    match json::get_int(request, "amount") {
        Some(a) => {
            amount = a
        }
        None => {
            申請の形式が正しくありません。 #invalid
            end
        }
    }
    if amount <= auto_limit {
        jump approved
    }
    jump wait_approval
}

label wait_approval {
    ${approver_for(amount)}の承認を待っています（${amount} 円）。 #waiting
    let r = @event::wait(["approved", "rejected"], Some(deadline)) #wait_decision
    match r {
        Arrived(name, data) => {
            if name == "approved" {
                jump approved
            }
            match json::get_str(data, "reason") {
                Some(reason) => {
                    却下されました。理由：${reason} #rejected
                }
                None => {
                    却下されました。 #rejected_plain
                }
            }
            end
        }
        TimedOut => {
            期限が切れました。申請者に知らせます。 #expired
            end
        }
    }
}

label approved {
    承認されました。購買部へ回します。 #approved
    end
}
```

検査してから動かします。

```sh
yomi check approval.script.yomi
yomi run approval.script.yomi
```

`@event::wait` で止まると、届いたイベントを `名前 データ` の 1 行で受け付けます。Enter で 1 行進め、`[event] 待ち: submitted` と出たら `submitted {"amount":120000}` を、もう一度進めて `[event] 待ち: approved, rejected` と出たら `approved` を入力します。

```text
申請を待っています。
[event] 待ち: submitted
課長の承認を待っています（120000 円）。
[event] 待ち: approved, rejected（期限 86400.0 秒）
承認されました。購買部へ回します。
（おわり）
```

金額が 10000 円以下なら、承認を待たずに通ります。`rejected {"reason":"予算超過"}` を送れば、理由つきの却下になります。

入力をまとめて流すこともできます。`--auto` は、本文の行で止まらずに進みます（`printf` は、Windows では Git Bash などで使えます）。

```sh
printf 'submitted {"amount":120000}\napproved\n' | yomi run approval.script.yomi --auto
```

## 次へ

[02 台本の基本](02-script-basics.md)で、この台本に出てくる書き方を順に見ます。先に Rust から動かしたいときは、[03 Rust に組み込む](03-embedding.md)へ進んでもかまいません。
