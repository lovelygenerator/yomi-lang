// The panel of the fibers of the run: who spawned whom, what each one waits for, and a timeline of the waits (the record
// is `fiber-log.ts`, in the run worker).
import type { FiberRow, Segment } from "./fiber-log";
import type { FiberChanges } from "./protocol";

const TEXTS = {
  ja: {
    title: "ファイバー", flow: "流れ", state: "状態", now: "今へ", time: "見る時刻", span: "幅", seconds: "{n} 秒", all: "全体", none: "spawn した流れがありません",
    more: "ほか {n} 本（古いもの）", arm: "{label} の腕", timeWait: "時間・フレーム待ち", commandWait: "答え待ち", flowWait: "流れ・チャネル待ち",
    returned: "終わった", cancelled: "取り消し", failed: "エラー", stopped: "止めた", running: "動いている", notYet: "—",
    parent: "親", children: "子", from: "時間", nobody: "なし", jump: "{at} 行目へ", flowWidth: "流れの列の幅", stateWidth: "状態の列の幅",
  },
  en: {
    title: "Fibers", flow: "Flow", state: "State", now: "To now", time: "Time to look at", span: "Span", seconds: "{n} s", all: "All", none: "No spawned flows",
    more: "{n} older ones", arm: "arm of {label}", timeWait: "time or a frame", commandWait: "an answer", flowWait: "a flow or a channel",
    returned: "ended", cancelled: "cancelled", failed: "error", stopped: "stopped", running: "running", notYet: "—",
    parent: "Parent", children: "Children", from: "Time", nobody: "none", jump: "Go to line {at}", flowWidth: "Width of the flows", stateWidth: "Width of the states",
  },
};
const MARKS = { returned: "✓", cancelled: "⊘", failed: "✕", stopped: "■" };
const SPANS = [5, 10, 30, 60];
/** Where the time looked at stands in the timeline (the rest on the right is for what the flows ended with). */
const NOW_AT = 0.75;
const WIDTHS_KEY = "yomi-playground-fiber-columns";
/** The narrowest widths of the two columns and of the timeline. */
const MIN_WIDTHS = [56, 40];
const MIN_TIMELINE = 90;

type Texts = typeof TEXTS.ja;
interface Line { root: HTMLElement; name: HTMLElement; state: HTMLElement; track: HTMLElement }

/** The rows as a tree: each one after its parent, with its depth (a row whose parent is gone is at the top). */
export function treeOf(rows: FiberRow[]): { row: FiberRow; depth: number }[] {
  const known = new Set(rows.map((r) => r.fiber));
  const children = new Map<number | null, FiberRow[]>();
  for (const row of [...rows].sort((a, b) => a.fiber - b.fiber)) {
    const parent = row.parent !== null && known.has(row.parent) ? row.parent : null;
    children.set(parent, [...(children.get(parent) ?? []), row]);
  }
  const out: { row: FiberRow; depth: number }[] = [];
  const add = (parent: number | null, depth: number) => {
    for (const row of children.get(parent) ?? []) {
      out.push({ row, depth });
      add(row.fiber, depth + 1);
    }
  };
  add(null, 0);
  return out;
}

/** The part of the timeline to show around `time`: from its start until the time comes to `NOW_AT`. */
export function windowOf(time: number, span: number): { from: number; to: number } {
  const from = Math.max(0, time - span * NOW_AT);
  return { from, to: from + span };
}

/** What `row` waits for at `time`. */
export function segmentAt(row: FiberRow, time: number): Segment | undefined {
  if (time < row.start || (row.end && time >= row.end.time)) return undefined;
  return row.segments.findLast((s) => s.from <= time && (s.to === undefined || time < s.to));
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  e.className = cls;
  e.textContent = text;
  return e;
}

export class FiberPanel {
  /** The version of the record shown (`RunApi.fibers`). */
  version = 0;
  private rows = new Map<number, FiberRow>();
  private lines = new Map<number, Line>();
  private end = 0;
  private dropped = 0;
  /** The time looked at; `undefined` follows the run. */
  private at?: number;
  private selected?: number;
  private span = 10;
  private t: Texts = TEXTS.ja;

  private title = element("summary", "");
  private bar = element("div", "fiber-bar");
  private slider = element("input", "");
  private clock = element("output", "");
  private now = element("button", "");
  private spans = element("select", "");
  private key = element("div", "fiber-key");
  private table = element("div", "fiber-table");
  private head = element("div", "fiber-head");
  private body = element("div", "");
  private note = element("div", "fiber-note");
  private detail = element("div", "fiber-detail");
  private tip = element("div", "fiber-tip");

  constructor(readonly box: HTMLDetailsElement, private jump: (module: string, line: number) => void) {
    this.slider.type = "range";
    this.slider.min = "0";
    this.slider.step = "0.01";
    this.now.type = "button";
    this.tip.hidden = true;
    this.tip.setAttribute("role", "tooltip");
    this.bar.append(this.slider, this.clock, this.now, this.spans);
    this.table.append(this.head, this.body);
    box.append(this.title, this.bar, this.key, this.table, this.note, this.detail, this.tip);
    this.slider.oninput = () => this.look(Number(this.slider.value));
    this.now.onclick = () => this.look(undefined);
    this.spans.onchange = () => {
      this.span = Number(this.spans.value);
      this.redraw();
    };
    this.body.onclick = (e) => this.click(e);
    this.body.ondblclick = () => this.jumpToSelected();
    this.body.onpointermove = (e) => { if (e.pointerType === "mouse") this.showTip(e.target as Element, e.clientX, e.clientY + 16); };
    this.body.onpointerleave = () => { this.tip.hidden = true; };
    this.body.addEventListener("focusin", (e) => {
      const target = e.target as Element;
      if (!target.matches(":focus-visible")) return;
      const r = target.getBoundingClientRect();
      this.showTip(target, r.left + 8, r.bottom);
    });
    this.body.addEventListener("focusout", () => { this.tip.hidden = true; });
    this.restoreWidths();
  }

  setLang(lang: "ja" | "en") {
    this.t = TEXTS[lang];
    const t = this.t;
    this.title.textContent = t.title;
    this.now.textContent = t.now;
    this.slider.setAttribute("aria-label", t.time);
    this.spans.setAttribute("aria-label", t.span);
    this.spans.replaceChildren(
      ...SPANS.map((n) => new Option(t.seconds.replace("{n}", String(n)), String(n))),
      new Option(t.all, "0"),
    );
    this.spans.value = String(this.span);
    this.key.replaceChildren(...([["time", t.timeWait], ["command", t.commandWait], ["flow", t.flowWait]] as const).map(([kind, text]) => {
      const item = element("span", "", text);
      item.prepend(element("i", kind));
      return item;
    }));
    const flow = element("div", "", t.flow);
    const state = element("div", "", t.state);
    flow.append(this.grip(0, t.flowWidth));
    state.append(this.grip(1, t.stateWidth));
    this.head.replaceChildren(flow, state, element("div", "fiber-axis"));
    this.redraw();
  }

  /** Empties the panel for a new run. */
  clear() {
    this.version = 0;
    this.rows.clear();
    this.end = this.dropped = 0;
    this.at = this.selected = undefined;
    this.redraw();
  }

  update({ version, time, rows, all, dropped }: FiberChanges) {
    if (version === this.version && time === this.end) return;
    if (all) this.rows.clear();
    for (const row of rows) this.rows.set(row.fiber, row);
    this.version = version;
    this.end = time;
    this.dropped = dropped;
    if (this.at !== undefined && this.at > time) this.at = undefined;
    this.redraw();
  }

  private look(time: number | undefined) {
    this.at = time;
    this.redraw();
  }

  private get window(): { from: number; to: number; time: number } {
    const time = this.at ?? this.end;
    if (this.span === 0) return { from: 0, to: Math.max(1, this.end) / NOW_AT, time };
    return { ...windowOf(time, this.span), time };
  }

  private nameOf(row: FiberRow): string {
    return `[${row.fiber}] ${row.arm ? this.t.arm.replace("{label}", row.label) : row.label}`;
  }

  private stateOf(row: FiberRow, time: number): string {
    if (time < row.start) return this.t.notYet;
    if (row.end && time >= row.end.time) return this.t[row.end.how];
    return segmentAt(row, time)?.text ?? this.t.running;
  }

  /** How `row` ended, as written after its bar. */
  private endOf(end: NonNullable<FiberRow["end"]>): string {
    const text = end.how === "cancelled" ? this.t.cancelled : end.text;
    return text ? `${MARKS[end.how]} ${text}` : MARKS[end.how];
  }

  /** Draws what came last (also after the panel was opened). */
  redraw() {
    if (!this.box.open) return;
    const alone = this.rows.size < 2;
    for (const e of [this.bar, this.key, this.table]) e.hidden = alone;
    this.note.textContent = alone ? this.t.none : this.dropped > 0 ? this.t.more.replace("{n}", String(this.dropped)) : "";
    this.slider.max = String(this.end);
    this.slider.value = String(this.at ?? this.end);
    this.now.disabled = this.at === undefined;
    const view = this.window;
    this.clock.textContent = `${view.time.toFixed(2)}s`;
    this.drawAxis(view);

    // The flows that ended before the part shown are left out, except those with children in it
    const shown = new Set<number>();
    for (const row of this.rows.values()) {
      if (row.start > view.to || (row.end && row.end.time < view.from)) continue;
      for (let r: FiberRow | undefined = row; r && !shown.has(r.fiber); r = r.parent === null ? undefined : this.rows.get(r.parent)) shown.add(r.fiber);
    }
    const tree = alone ? [] : treeOf([...this.rows.values()].filter((r) => shown.has(r.fiber)));
    const kept = new Set(tree.map(({ row }) => row.fiber));
    for (const [fiber, line] of this.lines) {
      if (kept.has(fiber)) continue;
      line.root.remove();
      this.lines.delete(fiber);
    }
    let after: Element | null = null;
    for (const { row, depth } of tree) {
      const line = this.lines.get(row.fiber) ?? this.addLine(row.fiber);
      const place: Element | null = after ? after.nextElementSibling : this.body.firstElementChild;
      if (place !== line.root) this.body.insertBefore(line.root, place);
      after = line.root;
      this.drawLine(line, row, depth, view);
    }
    this.drawDetail(view.time);
  }

  private addLine(fiber: number): Line {
    const root = element("button", "fiber-row");
    root.type = "button";
    root.dataset.fiber = String(fiber);
    const line: Line = { root, name: element("span", "name"), state: element("span", "state"), track: element("span", "track") };
    root.append(line.name, line.state, line.track);
    this.lines.set(fiber, line);
    return line;
  }

  private drawLine(line: Line, row: FiberRow, depth: number, { from, to, time }: { from: number; to: number; time: number }) {
    line.name.textContent = this.nameOf(row);
    line.name.style.setProperty("--depth", String(Math.min(depth, 8)));
    line.state.textContent = this.stateOf(row, time);
    line.root.classList.toggle("over", time < row.start || (row.end !== undefined && time >= row.end.time));
    line.root.setAttribute("aria-pressed", String(row.fiber === this.selected));
    const x = (t: number) => (100 * (Math.max(from, Math.min(to, t)) - from)) / (to - from);
    // The marks stay the same elements where they can, so that a click between two draws is not lost
    let count = 0;
    const mark = <K extends "u" | "b" | "em">(tag: K, cls: string, left: number, text = "", tip?: string): HTMLElement => {
      let e = line.track.children[count++] as HTMLElement | undefined;
      if (e?.localName !== tag) {
        const made = element(tag, cls);
        if (e) e.replaceWith(made);
        else line.track.append(made);
        e = made;
      }
      e.className = cls;
      e.style.left = `${left}%`;
      if (e.textContent !== text) e.textContent = text;
      if (tip !== undefined) e.dataset.tip = tip;
      return e;
    };
    mark("u", "", x(time));
    for (const s of row.segments) {
      const end = s.to ?? this.end;
      if (end < from || s.from > to) continue;
      const tip = `${s.text}\n${s.from.toFixed(2)}s–${s.to === undefined ? "" : `${s.to.toFixed(2)}s`}`;
      mark("b", s.kind, x(s.from), "", tip).style.width = `${x(end) - x(s.from)}%`;
    }
    if (row.end && row.end.time >= from && row.end.time <= to) {
      const text = this.endOf(row.end);
      mark("em", row.end.how, x(row.end.time), text, `${text}\n${row.end.time.toFixed(2)}s`);
    }
    while (line.track.children.length > count) line.track.lastElementChild!.remove();
  }

  private drawAxis({ from, to }: { from: number; to: number }) {
    const axis = this.head.lastElementChild;
    if (!axis) return;
    const step = [0.5, 1, 2, 5, 10, 20, 60, 120, 300, 600].find((s) => (to - from) / s <= 5) ?? 1800;
    const ticks: HTMLElement[] = [];
    for (let t = Math.ceil(from / step) * step; t < to; t += step) {
      const tick = element("span", "", `${Number(t.toFixed(1))}s`);
      tick.style.left = `${(100 * (t - from)) / (to - from)}%`;
      ticks.push(tick);
    }
    axis.replaceChildren(...ticks);
  }

  private drawDetail(time: number) {
    const row = this.selected === undefined ? undefined : this.rows.get(this.selected);
    this.detail.hidden = !row || this.rows.size < 2;
    if (!row || this.detail.hidden) return;
    const { t } = this;
    const segment = segmentAt(row, time);
    const parent = row.parent === null ? undefined : this.rows.get(row.parent);
    const children = [...this.rows.values()].filter((r) => r.parent === row.fiber);
    const list = document.createElement("dl");
    const item = (name: string, ...value: (string | Node)[]) => {
      const dd = document.createElement("dd");
      dd.append(...value);
      list.append(element("dt", "", name), dd);
    };
    const over = row.end && time >= row.end.time ? row.end : undefined;
    const state = this.stateOf(row, time);
    if (segment?.line !== undefined) {
      const go = element("button", "", t.jump.replace("{at}", `${segment.module ?? row.module}:${segment.line}`));
      go.type = "button";
      go.onclick = () => this.jumpToSelected();
      item(t.state, `${state} `, go);
    } else {
      item(t.state, over?.text ? `${state}: ${over.text}` : state);
    }
    item(t.parent, parent ? this.nameOf(parent) : row.parent === null ? t.nobody : `[${row.parent}]`);
    item(t.children, children.map((c) => this.nameOf(c)).join(", ") || t.nobody);
    item(t.from, `${row.start.toFixed(2)}s–${row.end ? `${row.end.time.toFixed(2)}s` : ""}`);
    // Replaced only when it changed: a click on the button needs it to stay
    const name = element("strong", "", this.nameOf(row));
    if (this.detail.textContent !== `${name.textContent}${list.textContent}`) this.detail.replaceChildren(name, list);
  }

  private jumpToSelected() {
    const row = this.selected === undefined ? undefined : this.rows.get(this.selected);
    const segment = row && segmentAt(row, this.window.time);
    if (segment?.line !== undefined) this.jump(segment.module ?? row!.module, segment.line);
  }

  /** Selects a flow; a click in its timeline also looks at that time. */
  private click(e: MouseEvent) {
    const line = (e.target as Element).closest<HTMLElement>(".fiber-row");
    if (!line) return;
    this.selected = Number(line.dataset.fiber);
    const track = line.querySelector(".track")!.getBoundingClientRect();
    if (e.detail === 1 && e.clientX > track.left) {
      const { from, to } = this.window;
      const time = from + ((e.clientX - track.left) / track.width) * (to - from);
      this.at = time >= this.end ? undefined : time;
    }
    this.redraw();
  }

  private showTip(target: Element, x: number, y: number) {
    const line = target.closest<HTMLElement>(".fiber-row");
    const row = line && this.rows.get(Number(line.dataset.fiber));
    this.tip.hidden = !row;
    if (!row) return;
    const mark = target.closest<HTMLElement>("[data-tip]");
    this.tip.textContent = `${this.nameOf(row)}\n${mark?.dataset.tip ?? this.stateOf(row, this.window.time)}`;
    const { offsetWidth: w, offsetHeight: h } = this.tip;
    this.tip.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`;
    this.tip.style.top = `${y + h > innerHeight ? y - h - 28 : y}px`;
  }

  /** The handle at the right of the column `i`: drag it, or use the arrow keys; a double click gives the first width. */
  private grip(i: number, label: string): HTMLElement {
    const grip = element("span", "fiber-grip");
    grip.tabIndex = 0;
    grip.setAttribute("role", "separator");
    grip.setAttribute("aria-orientation", "vertical");
    grip.setAttribute("aria-label", label);
    let drag: { x: number; width: number } | undefined;
    grip.onpointerdown = (e) => {
      drag = { x: e.clientX, width: this.width(i) };
      grip.setPointerCapture(e.pointerId);
      e.preventDefault();
    };
    grip.onpointermove = (e) => { if (drag) this.setWidth(i, drag.width + e.clientX - drag.x); };
    grip.onpointerup = grip.onpointercancel = () => {
      if (drag) this.storeWidths();
      drag = undefined;
    };
    grip.ondblclick = () => {
      this.table.style.removeProperty(`--column-${i}`);
      this.storeWidths();
    };
    grip.onkeydown = (e) => {
      const by = { ArrowLeft: -12, ArrowRight: 12 }[e.key];
      if (!by) return;
      e.preventDefault();
      this.setWidth(i, this.width(i) + by);
      this.storeWidths();
    };
    return grip;
  }

  private width(i: number): number {
    return this.head.children[i].getBoundingClientRect().width;
  }

  private setWidth(i: number, width: number) {
    const most = this.table.clientWidth - this.width(1 - i) - MIN_TIMELINE;
    this.table.style.setProperty(`--column-${i}`, `${Math.round(Math.max(MIN_WIDTHS[i], Math.min(most, width)))}px`);
  }

  private storeWidths() {
    localStorage.setItem(WIDTHS_KEY, JSON.stringify([0, 1].map((i) => parseFloat(this.table.style.getPropertyValue(`--column-${i}`)) || null)));
  }

  private restoreWidths() {
    let widths: unknown;
    try {
      widths = JSON.parse(localStorage.getItem(WIDTHS_KEY) ?? "[]");
    } catch {
      return; // stored by a broken version
    }
    if (!Array.isArray(widths)) return;
    widths.slice(0, 2).forEach((w, i) => { if (typeof w === "number") this.table.style.setProperty(`--column-${i}`, `${w}px`); });
  }
}
