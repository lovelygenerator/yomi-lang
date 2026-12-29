// The result of `Yomi.report` and the sentences that the "Quality" view shows for it.
export type Status = "pass" | "attention" | "fail" | "none";
export type CheckName = "check" | "format" | "tests" | "paths" | "coverage" | "contracts";

export interface Problem {
  kind: string; status: Status; name?: string; message?: string; module: string | null; line: number | null;
}
export interface Check {
  name: CheckName; status: Status; counts: Record<string, number>; reason?: string; problems: Problem[];
}
/** What the exploration reached of a label (`module::label`). */
export interface ReachedLabel { name: string; reached: boolean; stops: number; reachedStops: number }
export interface Report { verdict: Status; states: number; labels: ReachedLabel[]; checks: Check[] }

export const MARKS: Record<Status, string> = { pass: "✓", attention: "!", fail: "✗", none: "–" };

type Counts = Record<string, number>;
const TEXTS = {
  ja: {
    code: "コード", quality: "品質", pending: "確認中…", slow: "時間がかかりすぎるので、確認を止めました。終わらない処理がないか確かめてください。", failed: "確認できませんでした：",
    look: "見る所", nothing: "見る所はありません。", more: (n: number) => `… ほか ${n} 件`,
    chart: "探索が着いた所", legend: "黄色の破線は、入らなかったラベル。stops は「着いた停止点/すべての停止点」。押すと、その行へ移動します。",
    note: "旧版のセーブ・契約のファイル・golden は、ここでは確かめません。手元で yomi report を使うと、まとめて確かめて 1 つの HTML にできます。",
    verdicts: { pass: "合格", attention: "要注意", fail: "失敗", none: "未確認" },
    states: { pass: "合格", attention: "要注意", fail: "失敗", none: "未確認" },
    names: { check: "検査", format: "整形", tests: "テスト", paths: "経路", coverage: "網羅", contracts: "契約" },
    tally: (n: Record<Status, number>) => `合格 ${n.pass}・要注意 ${n.attention}・失敗 ${n.fail}・未確認 ${n.none}`,
    reasons: {
      checkFailed: "検査が失敗したので、動かしていません", noStart: "開始のラベル（start）がありません", noTests: "#[test] がありません",
      noContracts: "契約（#[requires] など）がありません", notExplored: "探索を始められませんでした",
    } as Record<string, string>,
    summaries: {
      check: (c: Counts) => (c.errors + c.warnings === 0 ? "エラーも警告もありません" : `エラー ${c.errors}、警告 ${c.warnings}`),
      format: (c: Counts, bad: number) => (bad === 0 ? "すべて整形済みです" : `${c.files} 個のうち ${bad} 個のファイルに整形が要ります`),
      tests: (c: Counts) => (c.failed === 0 ? `${c.total} 件のテストがすべて通りました` : `${c.total} 件のうち ${c.failed} 件が失敗しました`),
      paths: (c: Counts, bad: number) => (bad === 0 ? `${c.states} 個の状態、終わりまで ${c.paths} 本の経路でエラーなし` : `${c.states} 個の状態で、見る所が ${bad} 件`),
      coverage: (c: Counts) => `ラベル ${c.reachedLabels}/${c.labels}、停止点 ${c.reachedStops}/${c.stops}${c.skippedLabels ? `（中を探索しなかったラベル ${c.skippedLabels}）` : ""}`,
      contracts: (c: Counts) => (c.broken === 0 ? "条件をすべて守っています" : `${c.broken} 件の違反`),
    },
    problems: {
      unformatted: () => "整形が要ります", formatFailed: (p) => `整形できません：${p.message}`, test: (p) => `${p.name}：${p.message}`,
      unanswered: (p) => `答えの候補が分からない停止点です：${p.name}`, deadEnd: (p) => `ここから終わりへ進めません：${p.name}`,
      truncated: (_, states) => `探索を ${states} 個の状態で打ち切りました。その先は確かめていません`,
      label: (p) => `入らなかったラベル：${p.name}`, stop: (p) => `着かなかった停止点：${p.name}`, option: (p) => `選ばれなかった選択肢：${p.name}`,
    } as Record<string, (p: Problem, states: number) => string>,
  },
  en: {
    code: "Code", quality: "Quality", pending: "Checking...", slow: "This took too long, so the check was stopped. See whether something never ends.", failed: "Could not check: ",
    look: "Where to look", nothing: "Nothing to look at.", more: (n: number) => `... and ${n} more`,
    chart: "What the exploration reached", legend: "Dashed and yellow: labels never entered. stops: the stop points reached, of all. Click a box to go to its line.",
    note: "Saves of older versions, contract files and golden files are not checked here. yomi report on your computer checks them all and writes one HTML file.",
    verdicts: { pass: "Passed", attention: "Needs attention", fail: "Failed", none: "Not checked" },
    states: { pass: "OK", attention: "Attention", fail: "Failed", none: "Not checked" },
    names: { check: "Check", format: "Format", tests: "Tests", paths: "Paths", coverage: "Coverage", contracts: "Contracts" },
    tally: (n: Record<Status, number>) => `${n.pass} OK, ${n.attention} attention, ${n.fail} failed, ${n.none} not checked`,
    reasons: {
      checkFailed: "Not run, because the check failed", noStart: "No start label (start)", noTests: "No #[test]",
      noContracts: "No contracts (#[requires] and the like)", notExplored: "The exploration could not start",
    } as Record<string, string>,
    summaries: {
      check: (c: Counts) => (c.errors + c.warnings === 0 ? "No errors, no warnings" : `Errors: ${c.errors}, warnings: ${c.warnings}`),
      format: (c: Counts, bad: number) => (bad === 0 ? "Everything is formatted" : `Files to format: ${bad} of ${c.files}`),
      tests: (c: Counts) => (c.failed === 0 ? `All tests passed (${c.total})` : `${c.failed} of ${c.total} failed`),
      paths: (c: Counts, bad: number) => (bad === 0 ? `No errors (states: ${c.states}, paths to the end: ${c.paths})` : `Places to look at: ${bad} (states: ${c.states})`),
      coverage: (c: Counts) => `Labels ${c.reachedLabels}/${c.labels}, stop points ${c.reachedStops}/${c.stops}${c.skippedLabels ? ` (labels not explored inside: ${c.skippedLabels})` : ""}`,
      contracts: (c: Counts) => (c.broken === 0 ? "Every condition holds" : `Broken: ${c.broken}`),
    },
    problems: {
      unformatted: () => "needs formatting", formatFailed: (p) => `cannot be formatted: ${p.message}`, test: (p) => `${p.name}: ${p.message}`,
      unanswered: (p) => `a stop point with no known answers: ${p.name}`, deadEnd: (p) => `no way to the end from here: ${p.name}`,
      truncated: (_, states) => `the exploration stopped at ${states} states; nothing after them was checked`,
      label: (p) => `label never entered: ${p.name}`, stop: (p) => `stop point never reached: ${p.name}`, option: (p) => `option never chosen: ${p.name}`,
    } as Record<string, (p: Problem, states: number) => string>,
  },
};
export const qualityTexts = (lang: "ja" | "en") => TEXTS[lang];

/** What a check found, in one line. */
export function summaryOf(check: Check, lang: "ja" | "en"): string {
  const t = TEXTS[lang];
  if (check.reason) return t.reasons[check.reason] ?? check.reason;
  return t.summaries[check.name](check.counts, check.problems.length);
}

/** A problem in one line, without its place. */
export function problemText(p: Problem, states: number, lang: "ja" | "en"): string {
  return TEXTS[lang].problems[p.kind]?.(p, states) ?? p.message ?? p.name ?? p.kind;
}

export function tallyOf(report: Report): Record<Status, number> {
  const tally = { pass: 0, attention: 0, fail: 0, none: 0 };
  for (const c of report.checks) tally[c.status]++;
  return tally;
}
