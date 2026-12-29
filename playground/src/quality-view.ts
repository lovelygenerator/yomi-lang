// The "Quality" view: the verdict on the scripts as they are, the state of each check and the places to look at. The tab
// that opens it always shows the mark of the verdict.
import { type Check, MARKS, problemText, qualityTexts, type Report, type Status, summaryOf, tallyOf } from "./quality-text";

type Lang = "ja" | "en";
// The problems listed for each check.
const MAX_PROBLEMS = 20;

function element(tag: string, cls: string, text?: string): HTMLElement {
  const e = document.createElement(tag);
  e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function mark(status: Status): HTMLElement {
  const m = element("span", `quality-mark ${status}`, MARKS[status]);
  m.ariaHidden = "true";
  return m;
}

export class QualityView {
  private lang: Lang = "ja";
  private report?: Report;
  private pending = true;
  private trouble?: string;
  private readonly chart = element("div", "quality-chart label-graph");

  /** `place` writes the place of a problem, `jump` goes to it. */
  constructor(
    private box: HTMLElement,
    private tab: HTMLElement,
    private place: (module: string, line: number | null) => string,
    private jump: (module: string, line: number) => void,
  ) {
    this.chart.onclick = (e) => {
      const target = (e.target as Element).closest<SVGGElement>("g[data-line]");
      const line = Number(target?.dataset.line ?? 0);
      if (target && line > 0) this.jump(target.dataset.module ?? "", line);
    };
  }

  setLang(lang: Lang) {
    this.lang = lang;
    this.redraw();
  }

  /** The scripts changed: what is shown is of the scripts before. */
  wait() {
    this.pending = true;
    this.redraw();
  }

  show(report: Report) {
    Object.assign(this, { report, pending: false, trouble: undefined });
    this.redraw();
  }

  /** Shows the label graph with what the exploration reached (`undefined`: there is none). */
  showChart(svg: string | undefined) {
    // The names of the markers must not be those of the graph beside the code
    this.chart.innerHTML = svg?.replace(/(<marker id="|url\(#)/g, "$1quality-") ?? "";
    this.redraw();
  }

  /** There is no verdict: the check took too long, or failed with `message`. */
  giveUp(message?: string) {
    const t = qualityTexts(this.lang);
    Object.assign(this, { report: undefined, pending: false, trouble: message === undefined ? t.slow : t.failed + message });
    this.redraw();
  }

  private redraw() {
    const t = qualityTexts(this.lang);
    const { report } = this;
    const status = report?.verdict ?? "none";
    const word = report || !this.pending ? t.verdicts[status] : t.pending;
    this.tab.replaceChildren(t.quality, mark(status));
    this.tab.ariaLabel = `${t.quality}: ${word}`;
    this.tab.title = word;
    this.tab.classList.toggle("pending", this.pending);
    this.box.classList.toggle("pending", this.pending);

    const head = element("div", `quality-verdict ${status}`);
    const words = element("div", "");
    words.append(element("h2", "", word));
    const tally = report ? t.tally(tallyOf(report)) : (this.trouble ?? "");
    words.append(element("p", "", this.pending && report ? `${tally} — ${t.pending}` : tally));
    head.append(mark(status), words);
    this.box.replaceChildren(head);
    if (!report) return;

    const cards = element("ul", "quality-checks");
    for (const c of report.checks) cards.append(this.card(c));
    const look = element("section", "");
    look.append(element("h3", "", t.look));
    const found = report.checks.filter((c) => c.problems.length > 0);
    if (found.length === 0) look.append(element("p", "quality-note", t.nothing));
    for (const c of found) look.append(this.problems(c, report));
    const parts = element("div", "quality-parts");
    parts.append(look);
    if (this.chart.childElementCount > 0) {
      const chart = element("section", "");
      chart.append(element("h3", "", t.chart), element("p", "quality-note", t.legend), this.chart);
      parts.append(chart);
    }
    this.box.append(cards, parts);
    this.box.append(element("p", "quality-note", t.note));
  }

  private card(c: Check): HTMLElement {
    const t = qualityTexts(this.lang);
    const card = element("li", `quality-check ${c.status}`);
    const words = element("div", "");
    const title = element("div", "quality-name");
    title.append(element("b", "", t.names[c.name]), element("span", "", t.states[c.status]));
    words.append(title, element("div", "quality-summary", summaryOf(c, this.lang)));
    card.append(mark(c.status), words);
    return card;
  }

  private problems(c: Check, report: Report): HTMLElement {
    const t = qualityTexts(this.lang);
    const group = element("section", "quality-problems");
    const list = element("ul", "");
    for (const p of c.problems.slice(0, MAX_PROBLEMS)) {
      const row = element("li", "");
      const line = element(p.module === null ? "div" : "button", "quality-problem");
      line.append(mark(p.status), element("span", "quality-text", problemText(p, report.states, this.lang)));
      if (p.module !== null) {
        const { module, line: at } = p;
        line.append(element("span", "quality-place", this.place(module, at)));
        line.onclick = () => this.jump(module, at ?? 1);
      }
      row.append(line);
      list.append(row);
    }
    group.append(element("h4", "", t.names[c.name]), list);
    const more = c.problems.length - MAX_PROBLEMS;
    if (more > 0) group.append(element("p", "quality-note", t.more(more)));
    return group;
  }
}
