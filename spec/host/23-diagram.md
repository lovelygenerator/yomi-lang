# 23. 図（`yomi-diagram`）

この章は、台本の全体を図にするクレート `yomi-diagram` の約束を定める。台本から **プロジェクトのモデル**（[23.1](#231-プロジェクトのモデル)）を作り、モデルと探索の結果から図（[23.3](#233-図)）を描く。図は、入っているフォントによらない SVG とテキストで出す（文字の幅は、同梱の Noto Sans JP の幅の表で測る。クレート `yomi-text-metrics`）。

この章の API は**不安定**である（semver の約束と 1.0 の凍結の外。[21](21-stability.md)）。CLI は `yomi model`（[6.30](06-cli/30-model.md)）と `yomi diagram`（[6.31](06-cli/31-diagram.md)）、MCP は `model` ツール（[6.11](06-cli/11-mcp.md)）。

## 23.1 プロジェクトのモデル

モデルは、コンパイルした台本が何でできているかを、1 つの JSON にしたものである。図を描く道具と、AI エージェントなどが台本の全体を知るための、共通の形である。

```json
{
  "version": 1,
  "start": "approval::start",
  "modules": [{ "name": "approval", "file": "approval.script.yomi" }],
  "labels": [{ "name": "approval::start", "module": "approval", "params": [], "line": 24,
               "stops": [{ "name": "approval::start#wait_submit", "id": "wait_submit", "kind": "command",
                           "command": "event::wait", "line": 26 }] }],
  "transitions": [{ "from": "approval::start", "to": "approval::review", "kind": "jump", "line": 30 }],
  "variables": [{ "name": "approval::amount", "module": "approval", "kind": "save", "type": "int" }],
  "access": [{ "label": "approval::review", "variable": "approval::amount", "mode": "write", "line": 41 }],
  "contracts": [{ "name": "approval", "file": "approval.contract.yomi", "module": "approval",
                  "rules": [{ "kind": "invariant", "line": 4, "label": null, "text": "amount >= 0",
                              "targets": ["approval::amount"] }] }]
}
```

- `version`：形の版（`MODEL_VERSION`。今は 1）。項目を足すだけなら版を上げない。読む側は、知らない項目を無視する。 <!-- rule: model.version -->
- `start`：開始のラベル（起動ファイルの `start`。なければ `null`）。 <!-- rule: model.start -->
- `modules`：台本のモジュール（コンパイルの順）。`file` は、ファイルから読んだときのパス（なければ `null`）。 <!-- rule: model.modules -->
- `labels`：台本のラベル（モジュールの順、その中は宣言の順）。`params` は引数（`{ "name", "type" }`）。`stops` は、そのラベルの停止点（[13.12](13-source-map.md#1312-停止点の一覧programstop_points)。`name` は報告で使う名前）。 <!-- rule: model.labels -->
- `transitions`：名前のあるラベルへの `jump`・`call`・`spawn`（[13.9](13-source-map.md#139-ラベルの遷移の一覧programlabel_transitions)）。 <!-- rule: model.transitions -->
- `variables`：モジュール変数（[13.13](13-source-map.md#1313-モジュール変数の一覧programmodule_variables)）。`kind` は `save` か `persistent`。 <!-- rule: model.variables -->
- `access`：ラベルがモジュール変数を読む（`read`）・書く（`write`）所（[13.10](13-source-map.md#1310-モジュール変数への書き込みの一覧programvariable_writes)・[13.11](13-source-map.md#1311-モジュール変数の読み出しの一覧programvariable_reads)）。ラベル・行・種類・変数の順に並べる。 <!-- rule: model.access -->
- `contracts`：契約のファイルの契約（[dsl/contract/](../dsl/contract/README.md)）。`rules` は、契約の中の規則の行（契約とラベルの見出しと `}` を除く）を、書いた順に並べたもの。`kind` は行の最初の語、`label` は `label` のブロックの中なら `モジュール::ラベル`、`text` は最初の語と注釈を除いた行、`targets` はその行が指すモデルの名前（`reach` はラベルか停止点、`modifies` と式の変数は `モジュール::変数`、`uses`・`protocol`・`input` はコマンド）。 <!-- rule: model.contracts -->
- 名前は、どれも `モジュール::名前` の形で、探索の報告（[8.2](08-test.md#82-報告)）と同じ書き方である。パッケージのソースと `migrations` モジュールは含めない。 <!-- rule: model.names -->

## 23.2 API

```rust
pub mod project {
    pub const MODEL_VERSION: u32;
    pub struct Model { pub version: u32, pub start: Option<String>, pub modules: Vec<ModelModule>, pub labels: Vec<ModelLabel>,
                       pub transitions: Vec<ModelTransition>, pub variables: Vec<ModelVariable>,
                       pub access: Vec<ModelAccess>, pub contracts: Vec<ModelContract> }
    impl Model { pub fn from_program(program: &Program) -> Model; }

    pub struct Coverage { /* 入らなかったラベル・着かなかった停止点 */ }
    impl Coverage { pub fn new(unreached_labels: Vec<String>, unreached_stops: Vec<String>) -> Self; }
    pub struct PathStep { /* 停止点の名前と答え */ }
    impl PathStep { pub fn new(at: impl Into<String>, answer: Option<String>) -> Self; }
    pub struct States { /* 状態（停止点の名前・破れたか）と答えの矢印 */ }
    impl States { pub fn new(states: Vec<(Option<String>, bool)>, edges: Vec<(usize, usize, String)>) -> Self; }

    pub fn labels_chart(model: &Model, coverage: Option<&Coverage>) -> Chart;
    pub fn variables_chart(model: &Model) -> Chart;
    pub fn path_chart(title: &str, steps: &[PathStep], notes: &[String]) -> Chart;
    pub fn states_chart(title: &str, graph: &States) -> Chart;
}
```

- モデルの型は、どれも `#[non_exhaustive]` で、serde で [23.1](#231-プロジェクトのモデル) の JSON に読み書きする（`ty` の項目は `type` の名前で出す）。`ModelContract::new`・`ModelRule::new` で作れる。 <!-- rule: diagram-api.model-types -->
- `Model::from_program` は、開始のラベルとファイルと契約のないモデルを作る（`start` と `modules[].file` は `None`、`contracts` は空）。呼ぶ側が足す（`yomi model` は、起動ファイルと、集めたファイルと契約のファイルから足す）。 <!-- rule: diagram-api.from-program -->
- 図は `Chart`（図の中身）として返す。`layout`（並べる）と `svg`・`ascii`（書き出す）で描く。 <!-- rule: diagram-api.chart -->

## 23.3 図

- `labels_chart`：ラベルごとに箱を 1 つ置き、遷移を矢印にする（`jump` は実線、`call`・`spawn` は破線で種類を添える）。箱には、停止点の数（`coverage` があれば `着いた数/すべての数`）と、書き込むモジュール変数を添える。開始のラベル（モデルの `start`。`None` なら、最初の `start` という名前のラベル、それもなければ最初のラベル）、開始のラベルから遷移でたどれないラベル、`coverage` で入らなかったラベル、契約の規則が指すラベルを、それぞれ区別して描く。モジュールが 2 つ以上なら、モジュールごとにまとめる。 <!-- rule: diagram-api.labels-chart -->
- `variables_chart`：モジュール変数ごとの箱（種類と型）と、それを読む・書くラベルの箱を置き、読む・書くを矢印の向きで表す。 <!-- rule: diagram-api.variables-chart -->
- `path_chart`：台本とホストの 2 者のシーケンス図。停止点ごとに、台本からホストへの停止と、ホストから台本への答えを描き、通し番号を振る。`notes` は最後に注として添える。 <!-- rule: diagram-api.path-chart -->
- `states_chart`：状態ごとに箱を置き、答えを矢印にする。終わりの状態と、破れた状態を区別して描く。 <!-- rule: diagram-api.states-chart -->
- 図ごとの設定は `Chart::config`（`Config`）で渡す。省いた項目は、`layout` に渡す `Style` の値になる。`node_size`（`NodeSize`）は、流れ図の箱の大きさのそろえ方を選ぶ：`Fit`（既定。1 つずつ中の文字に合わせる）・`SameWidth`（幅を、いちばん広い箱に合わせる）・`Same`（高さも、いちばん高い箱に合わせる）。図全体の同じ形の箱どうしをそろえ、`Initial`・`Final`・`Fork` は変えない。シーケンス図と `ascii` の図には効かない。 <!-- rule: diagram-api.config -->
- 同じ入力からは、同じ図になる。色・大きさ・文字の細かな置き方は定めない。 <!-- rule: diagram-api.deterministic -->

## 関連

- [13. ソースとの対応](13-source-map.md)（モデルの元になる一覧）
- [8. 分岐の探索](08-test.md)（経路・到達の範囲・状態のつながり）
- [6.27 `yomi verify`](06-cli/27-verify.md)（図をまとめた HTML の報告）
