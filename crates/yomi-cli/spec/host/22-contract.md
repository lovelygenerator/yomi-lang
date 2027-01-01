# 22. 契約（`yomi-contract`）

契約ファイル（DSL）の書き方と規則は [dsl/contract/](../dsl/contract/README.md) で定める。この章は、それを読み・確かめる Rust の API を定める。

**契約**は、台本を書き換えずに、台本の外から「守ること」を書いたものである。契約のファイル（`名前.contract.yomi`）は、モジュールを 1 つ名前で指し、そのモジュールが呼んでよいコマンド（`uses`）・書いてよいモジュール変数（`modifies`）・停止点と終わりのたびに成り立つ式（`invariant`）・終わりで成り立つ式（`ensures`）・ラベルに入るときに成り立つ式（`requires`）・停止型コマンドの順序と回数（`protocol`）・着けること（`reach`）・終わるまでの長さ（`terminates within`）・進行不能がないこと（`can always end`）を書く。`uses` と `modifies` は台本を動かさずに確かめ、ほかは分岐の探索（[8 章](08-test.md)）で確かめて、破れたときは、そこへの最短の経路（種と答えの列）を返す。`reach` は、着いた経路（証拠）を返す。

契約は、モジュール・ラベル・モジュール変数・コマンド・停止点という、コンパイルした後にも残る名前だけで対象を指す。そのため、コア言語・台本DSL・方言（[20 章](20-dialects.md)）のどのファイルで書いたモジュールにも、同じ契約が掛けられる。

台本の中に書く契約の属性（`#[requires]`・`#[ensures]`・`#![invariant]`。language の [3.10](../language/03-items/10-contracts.md)）は、言語の一部で、実行のたびに VM が確かめる。契約のファイルは、台本を書き換えずに外から足す規則で、両方を一緒に使える。`yomi verify` は、どちらも探索で確かめる。

この章の API は、クレート `yomi-contract` にあり、**不安定**である（semver の約束と 1.0 の凍結の外）。CLI は `yomi verify`（[6.27](06-cli/27-verify.md)）。

## 22.1 契約のファイル

契約ファイルの書き方と規則は、DSL の仕様 [dsl/contract/](../dsl/contract/README.md) で定める（[1. 契約ファイル](../dsl/contract/01-file.md)）。

## 22.2 `uses` と `modifies`

[dsl/contract の 2](../dsl/contract/02-static.md)。

## 22.3 不変条件と順序

[dsl/contract の 3](../dsl/contract/03-explore.md)。

## 22.4 答えの候補

[dsl/contract の 4](../dsl/contract/04-answers.md)。

## 22.5 API

```rust
pub fn parse(src: &str) -> Result<Vec<Contract>, Vec<ContractError>>;
pub fn validate(program: &Program, registry: &Registry, contract: &Contract) -> Vec<ContractError>;
pub fn check_static(program: &Program, contract: &Contract) -> Vec<Breach>;
pub fn input_values(program: &Program, registry: &Registry, contracts: &[Contract])
    -> HashMap<String, Vec<Value>>;

pub fn auto_answers(program: &Program, registry: &Registry, ty: &Ty, literals: &Literals) -> Vec<Value>;
pub fn command_auto_answers(program: &Program, registry: &Registry, command: &str, literals: &Literals) -> Vec<Value>;

pub struct ContractHost<'c, 'h> { /* … */ }
impl<'c, 'h> ContractHost<'c, 'h> {
    pub fn new(program: &Program, registry: &Registry, contracts: &'c [Contract],
               inputs: HashMap<String, Vec<Value>>, inner: &'h mut dyn ExploreHost) -> Self;
    pub fn rules(&self) -> &[Rule];   // Violation::rule の添字 → 規則
}
pub struct Rule { pub contract: usize, pub kind: RuleKind, pub index: usize }  // index はその種類の一覧の添字（Requires はラベルの requires を契約の中で書いた順に数える。Terminates・CanAlwaysEnd は 0）
pub enum RuleKind { Invariant, Ensures, Requires, Protocol, Reach, Terminates, CanAlwaysEnd }
// rules() の並び：種類ごとに Invariant・Ensures・Requires・Protocol・Terminates・Reach・CanAlwaysEnd の順、種類の中は契約の順・書いた順
pub enum ReachOutcome { Reached(WitnessPath), Unreachable, Unknown }
impl ContractHost<'_, '_> {
    pub fn reach_outcomes(&self, report: &ExploreReport) -> Vec<(usize, ReachOutcome)>;  // (規則の添字, 結果)
    pub fn dead_end_violations(&self, report: &ExploreReport) -> Vec<(usize, DeadEndPath)>; // can always end（規則の添字, 経路）
    pub fn undecided(&self, report: &ExploreReport) -> Vec<usize>;  // 判定できない can always end（規則の添字）
    pub fn untried(&self, report: &ExploreReport) -> Vec<usize>;    // 試さなかった規則（規則の添字）
}
impl ExploreHost for ContractHost<'_, '_> { /* … */ }

impl Contract {
    pub fn new(name: impl Into<String>, module: impl Into<String>) -> Self;
    pub fn with_invariant(self, expr: impl Into<String>) -> Self;
    pub fn with_uses<S: Into<String>>(self, commands: impl IntoIterator<Item = S>) -> Self;
    pub fn with_modifies<S: Into<String>>(self, variables: impl IntoIterator<Item = S>) -> Self;
    pub fn with_label(self, rules: LabelRules) -> Self;
    pub fn with_input(self, command: impl Into<String>, values: InputValues) -> Self;
    pub fn with_event(self, name: impl Into<String>, data: impl Into<String>) -> Self;
    pub fn with_protocol(self, kind: ProtocolKind) -> Self;
    pub fn with_ensures(self, expr: impl Into<String>) -> Self;
    pub fn with_reach(self, target: impl Into<String>, condition: Option<String>) -> Self;
    pub fn with_terminates_within(self, answers: u32) -> Self;
    pub fn with_can_always_end(self) -> Self;
    pub fn to_source(&self) -> String;
    pub fn without_lines(self) -> Self;
}
pub enum ProtocolKind {
    // returns は JSON の値の文字列（protocol の行の returns）
    Before { first: String, returns: Option<String>, then: String },     // protocol <first> [returns v] before <then>
    AtMost { command: String, returns: Option<String>, times: u32 },     // protocol <command> [returns v] at most <times>
    NeverAfter { command: String, after: String, returns: Option<String> }, // protocol <command> never after <after> [returns v]
    Eventually { command: String, returns: Option<String> },             // protocol <command> [returns v] eventually
    LeadsTo { trigger: String, command: String, returns: Option<String> }, // protocol <trigger> leads to <command> [returns v]
}

impl LabelRules {
    pub fn new(label: impl Into<String>) -> Self;
    pub fn with_uses<S: Into<String>>(self, commands: impl IntoIterator<Item = S>) -> Self;
    pub fn with_modifies<S: Into<String>>(self, variables: impl IntoIterator<Item = S>) -> Self;
    pub fn with_requires(self, expr: impl Into<String>) -> Self;
}

pub struct Breach {
    pub rule_line: u32,          // 規則の行（一覧の最初の行）
    pub label: Option<String>,   // `label` の中の規則ならそのラベル
    pub kind: BreachKind,        // Uses(コマンド) / Modifies(モジュール::変数)
    pub module: String, pub unit: String, pub unit_kind: UnitKind,
    pub line: u32, pub col: u32, // 違反の位置（col は分からなければ 0）
}
```

- `parse` は、契約のファイルを読む。誤りは、すべて行の順に返す。 <!-- rule: contract-api.parse -->
- `Contract::new` と `with_*`（下）は、契約をコードで組み立てる。組み立てた契約の行（`line`）は 0（ファイルから読んでいない）で、`validate` のエラーの行も 0 になる。 <!-- rule: contract-api.builders -->
- `Contract::to_source` は、契約を契約のファイルの形で書く（下の「書き出し」）。`parse` で読み直すと、行を除いて同じ契約になる（`without_lines` は、すべての行を 0 にした契約を返す。比べるため）。ただし、名前や式に改行・`,`・`//` などを含み、ファイルの形で書けない契約は、読み直すと違う契約になるか、誤りになる。 <!-- rule: contract-api.to-source -->
- `validate` は、名前（モジュール・ラベル・変数・コマンド・`reach` の対象）があるか、`input` の値を読めるか、`invariant`・`ensures`・`requires`・`where` が `bool` の式かを確かめる。`requires` とラベルの `where` はラベルの引数の名前と型で、停止点の `where` はその停止点のラベルのローカル変数の名前と型で、型を検査する。 <!-- rule: contract-api.validate -->
- `check_static` は、[22.2](#222-uses-と-modifies) の違反を返す。名前の誤りは確かめない（`validate`）。 <!-- rule: contract-api.check-static -->
- `auto_answers` は、入力の自動の有限化（[dsl の契約の 4.2](../dsl/contract/04-answers.md#42-入力の自動の有限化)）の候補を、型 `ty` と `literals`（[8.1](08-test.md#81-探索の-api) の `literals`）から作る。 <!-- rule: contract-api.auto-answers -->
- `command_auto_answers` は、停止型 `command` の戻り値の型で `auto_answers` と同じ候補を作る。戻り値に範囲（[2.4](02-registry.md#24-登録の書き方)）があれば、範囲の中の候補と範囲の端だけにする。コマンドがなければ空。`yomi verify` は、これを使う。範囲のあるフィールドの候補は、どちらも範囲の中だけにする。 <!-- rule: contract-api.command-auto-answers -->
- `ContractHost` は、`input` を書いたコマンドに `inputs` で答え、ほかの停止点と世界（[8.1](08-test.md#81-探索の-api)）を `inner` に任せ、[22.3](#223-不変条件と順序) のとおり規則を確かめる探索のホストである。`program` は `protocol` の `returns` の値を読むのに使う。`inner` が写せる（`ExploreHost::fork`）なら、記録ごと写せる。`requires` と、ラベルが対象の `reach` があれば、そのラベルを `watched_labels`（[8.1](08-test.md#81-探索の-api)）で返す。`protocol` と `terminates within` の記録は、`inner` の世界の後ろに足して、世界の一部にする。`Violation::message` は、式が偽なら `false`、評価が実行時エラーならそのコード（`division_by_zero` など）、`protocol` なら `before`・`at_most`・`never_after`・`eventually`・`leads_to`、`terminates within` なら `within`、`can always end` なら `dead_end`。`reach_outcomes` は探索の報告から `reach` を判定し、`dead_end_violations` は報告の `dead_ends` を `can always end` の規則ごとに返す（`can always end` がなければ空）。`undecided` は、反復深化の報告で判定できない `can always end` の規則を返す（幅優先なら空）。`untried` は、試さなかった規則（[dsl/contract の 3.7](../dsl/contract/03-explore.md#37-試さなかった規則)）を返す（`halted` の報告なら空）。`ContractHost` は、試した規則の番号を `ExploreHost::reached` で探索に伝えるので、`witnesses`（[8.2](08-test.md#82-報告)）には `reach` のほかの規則の番号と、規則の数以上の番号も入る。 <!-- rule: contract-api.contract-host -->

### 整形とエディタ

```rust
pub fn format(src: &str) -> Result<String, Vec<ContractError>>;

pub mod editor {
    pub const KEYWORDS: &[&str];                  // 契約ファイルのキーワード（色付け・補完・ホバー）
    pub fn tokens(src: &str) -> Vec<Token>;       // 行の順の名前とキーワード
    pub fn place_at(src: &str, line: u32, col: u32) -> Place;  // その位置に書けるもの（行・桁は 1 から、桁は文字の数）
    pub fn outline(src: &str) -> Vec<Outline>;    // 契約と、その中の label
    pub fn is_name(name: &str) -> bool;           // 契約・ラベルの名前に書けるか
    pub enum TokenKind { Keyword, Contract, Module, Label, StopId, Command, Variable }
    pub struct Token { pub line: u32, pub col: u32, pub len: u32, pub kind: TokenKind, pub text: String,
                       pub module: Option<String>, pub label: Option<String> }
    pub enum Place { LineStart { module: Option<String>, in_label: bool }, Module, Label { module: String },
                     StopId { module: String, label: String }, Command { stop_only: bool },
                     Variable { module: String }, Expression { module: String, label: Option<String> }, Nothing }
    pub struct Outline { pub name: String, pub line: u32, pub col: u32, pub end_line: u32, pub children: Vec<Outline> }
}
```

- `format` は、[dsl/contract の 6](../dsl/contract/06-format.md) の標準書式にして返す。`parse` がエラーを返すファイルは整えず、そのエラーを返す。 <!-- rule: contract-api.format -->
- `editor` は、エディタ（Language Server）が使う、契約ファイルだけで分かること。名前がどの宣言を指すかは、エディタが台本のコンパイルの結果で決める。
  - `tokens` の名前は、モジュールを書いた名前（`other::debt`）では `module` がそのモジュール、`text` が最後の名前。書いていなければ `module` は契約のモジュール。コマンドの `text` は `@` を除いた名前（`json::*` は `json`）。`StopId` の `label` は、`#` の前のラベル。式の中では、呼び出し（`名前(`）・フィールド（`.名前`）・予約語（`true`・`false`・`old` など）・文字列の中を除いた名前を `Variable` とする。`requires` の行の `Variable` の `label` は、その `label` ブロックのラベル（引数と同じ名前かは、エディタが確かめる）。 <!-- rule: contract-api.token-names -->
  - `place_at` の位置は、カーソルがその文字の前にあるとする。まだ書いていない行は、その前の行のブロックの中とする。 <!-- rule: contract-api.place-at -->

### 書き出し

`Contract::to_source` は、次の順に 1 行ずつ書く（字下げは 4 文字）。`yomi verify` と MCP の `verify` が構造化した契約の誤りを示す行は、この形での行である。

1. `contract <名前> for <モジュール> {`
2. 不変条件ごとに `invariant <式>`、`ensures` ごとにその行、`protocol` ごとにその行、`reach` ごとにその行、`terminates within <n>`、`can always end`
3. `uses` があれば `uses <名前>, …`（空なら `uses -`）。`modifies` も同じ
4. ラベルごとに `label <名前> {`、その `uses`・`modifies`（3 と同じ）、`requires` ごとにその行、`}`
5. 答えごとに `input <コマンド> = <JSON>` か `input <コマンド> in <a>..=<b>`
6. イベントごとに `event <名前>`（データが空のとき）か `event <名前> = <データ>`
7. `}`

コマンドの名前には `@` を付けない。

## 22.6 エラー

エラーのコードは [dsl/contract の 5](../dsl/contract/05-errors.md)。エラーは、行と桁（1 から）を持つ。`validate` のエラーの桁は、行の先頭（1）である。

## 22.7 関連

- [8 章](08-test.md)：分岐の探索（`ExploreHost::inspect`・`max_depth`・`stop_on_violation`）
- [13.10](13-source-map.md#1310-モジュール変数への書き込みの一覧programvariable_writes)：モジュール変数への書き込みの一覧
- [9.10](09-debug.md)：式の評価（`Vm::evaluate_module`）
- [6.27](06-cli/27-verify.md)：`yomi verify`
- [6.12](06-cli/12-lsp.md)・[6.13](06-cli/13-fmt.md)：Language Server と `yomi fmt` での契約ファイル
