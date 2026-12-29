// Editor features from yomi's editor queries: completion, hover, signature help, inlay hints, highlights of the same
// name, go to definition (F12 / Ctrl+click), rename (F2), quick fixes on diagnostics, and the rewrites of a dialect's
// converter at the cursor (Ctrl+. / Cmd+.).
import { autocompletion, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { type Diagnostic as CmDiagnostic } from "@codemirror/lint";
import { StateEffect, StateField, type EditorState, type Extension, RangeSetBuilder } from "@codemirror/state";
import {
  Decoration, type DecorationSet, EditorView, hoverTooltip, keymap, showTooltip, type Tooltip, ViewPlugin,
  type ViewUpdate, WidgetType,
} from "@codemirror/view";

export interface Pos { line: number; col: number }
export interface Range { start: Pos; end: Pos }
interface Edit { source: string; range: Range; text: string }
interface Item { label: string; kind: string; detail: string | null; documentation: string | null; replace: Range | null }
interface Signature { label: string; documentation: string | null; params: string[]; active: number }
interface Hint { line: number; col: number; label: string; kind: "parameter" | "type" | "rounded" }
interface Action { title: string; kind: string; diagnostic: { code: string; line: number; col: number } | null; edits: Edit[]; preferred: boolean }
/** Asks the edit worker the editor query `method` for the files, with `state` as the text of the file in the view. */
export interface EditorQueries {
  /** `undefined` when the query failed, or when a newer one of the same method took its place. */
  latest<T>(method: string, state: EditorState, ...args: unknown[]): Promise<T | undefined>;
  call<T>(method: string, state: EditorState, ...args: unknown[]): Promise<T>;
}

/** The document offset of a 1-based line and column counted in characters (Unicode scalar values). */
export function offset(state: EditorState, p: Pos): number {
  const l = state.doc.line(Math.max(1, Math.min(p.line, state.doc.lines)));
  const chars = [...l.text].slice(0, Math.max(0, p.col - 1)).join("");
  return l.from + chars.length;
}

/** The 1-based line and character column of a document offset. */
export function position(state: EditorState, pos: number): Pos {
  const l = state.doc.lineAt(pos);
  return { line: l.number, col: [...l.text.slice(0, pos - l.from)].length + 1 };
}

const KINDS: Record<string, string> = {
  keyword: "keyword", module: "namespace", label: "namespace", fn: "function", method: "method", var: "variable",
  identity: "constant", struct: "class", enum: "enum", variant: "enum", field: "property", trait: "interface",
  impl: "class", value: "text", key: "property", snippet: "text",
};

function appendText(dom: HTMLElement, text: string) {
  if (!text.trim()) return;
  const div = document.createElement("div");
  div.textContent = text.trim();
  dom.append(div);
}

function applyEdits(view: EditorView, edits: Edit[], source: string) {
  const changes = edits
    .filter((e) => e.source === source)
    .map((e) => ({ from: offset(view.state, e.range.start), to: offset(view.state, e.range.end), insert: e.text }));
  view.dispatch({ changes });
}

/** The quick fixes for a diagnostic at `d` with `code` in the module `source`, as actions of a CodeMirror diagnostic. */
export function fixesFor(actions: Action[], code: string, at: Pos, source: string): CmDiagnostic["actions"] {
  return actions
    .filter((a) => a.diagnostic?.code === code && a.diagnostic.line === at.line && a.diagnostic.col === at.col)
    .concat(code === "once_without_id" || code === "missing_text_id" ? actions.filter((a) => a.kind === "addAllIds") : [])
    .map((a) => ({ name: a.title, apply: (view: EditorView) => applyEdits(view, a.edits, source) }));
}

/**
 * The editor features for the module `current()`. `open(module)` shows the file of another module in the view (for go to
 * definition) and tells whether it did.
 */
export function yomiEditor(queries: EditorQueries, current: () => string, open: (module: string) => boolean): Extension[] {
  const complete = async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    const word = ctx.matchBefore(/[\p{L}\p{N}_]*/u);
    const before = ctx.state.sliceDoc(Math.max(0, ctx.pos - 1), ctx.pos);
    if (!ctx.explicit && !word?.text && !".@:\"".includes(before)) return null;
    const p = position(ctx.state, ctx.pos);
    const items = await queries.latest<Item[]>("complete", ctx.state, current(), p.line, p.col) ?? [];
    if (items.length === 0) return null;
    const replace = items.find((i) => i.replace)?.replace;
    const options: Completion[] = items.map((i) => ({
      label: i.label,
      type: KINDS[i.kind],
      detail: i.detail ?? undefined,
      info: i.documentation ?? undefined,
    }));
    return { from: replace ? offset(ctx.state, replace.start) : (word?.from ?? ctx.pos), options, validFor: /^[\p{L}\p{N}_]*$/u };
  };

  const hover = hoverTooltip(async (view, pos) => {
    const p = position(view.state, pos);
    const text = await queries.latest<string>("hover", view.state, current(), p.line, p.col);
    if (!text) return null;
    return {
      pos,
      above: true,
      create: () => {
        const dom = document.createElement("div");
        dom.className = "yomi-hover";
        // Code blocks (```yomi … ```) are shown as code, the rest as text
        let last = 0;
        for (const m of text.matchAll(/```yomi\n([\s\S]*?)\n```/g)) {
          appendText(dom, text.slice(last, m.index));
          const pre = document.createElement("pre");
          pre.textContent = m[1];
          dom.append(pre);
          last = m.index + m[0].length;
        }
        appendText(dom, text.slice(last));
        return { dom };
      },
    };
  });

  const setSignature = StateEffect.define<Tooltip | null>();
  const signature = StateField.define<Tooltip | null>({
    create: () => null,
    update: (value, tr) => tr.effects.find((e) => e.is(setSignature))?.value ?? (tr.docChanged || tr.selection ? null : value),
    provide: (f) => showTooltip.from(f),
  });
  const signaturePlugin = ViewPlugin.fromClass(class {
    update(u: ViewUpdate) {
      if (!u.docChanged && !u.selectionSet) return;
      const view = u.view;
      const { state } = u;
      const pos = state.selection.main.head;
      const p = position(state, pos);
      void queries.latest<Signature | null>("signatureHelp", state, current(), p.line, p.col).then((sig) => {
        if (!sig || view.state.doc !== state.doc || view.state.selection.main.head !== pos) return;
        const tooltip: Tooltip = {
          pos,
          above: true,
          create: () => {
            const dom = document.createElement("div");
            dom.className = "yomi-signature";
            const param = sig.params[sig.active];
            const at = param ? sig.label.indexOf(param) : -1;
            if (at < 0) {
              dom.textContent = sig.label;
            } else {
              const b = document.createElement("b");
              b.textContent = param;
              dom.append(sig.label.slice(0, at), b, sig.label.slice(at + param.length));
            }
            return { dom };
          },
        };
        view.dispatch({ effects: setSignature.of(tooltip) });
      });
    }
  });

  class HintWidget extends WidgetType {
    constructor(readonly text: string, readonly cls: string) { super(); }
    eq(other: HintWidget) { return other.text === this.text && other.cls === this.cls; }
    toDOM() {
      const span = document.createElement("span");
      span.className = `yomi-hint ${this.cls}`;
      span.textContent = this.text;
      return span;
    }
  }
  const hints = ViewPlugin.fromClass(class {
    decorations: DecorationSet = Decoration.none;
    constructor(view: EditorView) { void this.ask(view); }
    update(u: ViewUpdate) {
      this.decorations = this.decorations.map(u.changes);
      if (u.docChanged || u.viewportChanged) void this.ask(u.view);
    }
    async ask(view: EditorView) {
      const { state, viewport } = view;
      const first = state.doc.lineAt(viewport.from).number;
      const last = state.doc.lineAt(viewport.to).number;
      const list = await queries.latest<Hint[]>("inlayHints", state, current(), first, last);
      if (!list || view.state.doc !== state.doc) return;
      const b = new RangeSetBuilder<Decoration>();
      for (const h of list.map((h) => ({ ...h, at: offset(state, h) })).sort((a, c) => a.at - c.at)) {
        b.add(h.at, h.at, Decoration.widget({ widget: new HintWidget(h.label, h.kind), side: h.kind === "parameter" ? -1 : 1 }));
      }
      this.decorations = b.finish();
      view.dispatch({});
    }
  }, { decorations: (v) => v.decorations });

  const same = Decoration.mark({ class: "yomi-same-name" });
  const highlights = ViewPlugin.fromClass(class {
    decorations: DecorationSet = Decoration.none;
    update(u: ViewUpdate) {
      this.decorations = this.decorations.map(u.changes);
      if (u.docChanged || u.selectionSet) void this.ask(u.view, u.state);
    }
    async ask(view: EditorView, state: EditorState) {
      const head = state.selection.main.head;
      const p = position(state, head);
      const ranges = await queries.latest<Range[]>("highlights", state, current(), p.line, p.col) ?? [];
      if (view.state.doc !== state.doc || view.state.selection.main.head !== head) return;
      if (ranges.length === 0 && this.decorations.size === 0) return;
      const marks = ranges
        .map((r) => ({ from: offset(state, r.start), to: offset(state, r.end) }))
        .filter((r) => r.from < r.to)
        .sort((a, b) => a.from - b.from)
        .map((r) => same.range(r.from, r.to));
      this.decorations = Decoration.set(marks);
      view.dispatch({});
    }
  }, { decorations: (v) => v.decorations });

  const goToDefinition = async (view: EditorView, pos = view.state.selection.main.head) => {
    const p = position(view.state, pos);
    const { doc } = view.state;
    const loc = await queries.latest<{ source: string; range: Range } | null>("definition", view.state, current(), p.line, p.col);
    if (!loc || view.state.doc !== doc || (loc.source !== current() && !open(loc.source))) return;
    view.dispatch({ selection: { anchor: offset(view.state, loc.range.start), head: offset(view.state, loc.range.end) }, scrollIntoView: true });
  };
  const rename = async (view: EditorView) => {
    const { state } = view;
    const p = position(state, state.selection.main.head);
    const range = await queries.latest<Range | null>("prepareRename", state, current(), p.line, p.col);
    if (!range || view.state.doc !== state.doc) return;
    const old = state.sliceDoc(offset(state, range.start), offset(state, range.end));
    const name = window.prompt("Rename", old);
    if (!name || name === old) return;
    try {
      const edits = await queries.call<Edit[]>("rename", state, current(), p.line, p.col, name);
      if (view.state.doc === state.doc) applyEdits(view, edits, current());
    } catch (e) {
      window.alert((e as Error).message);
    }
  };

  // The rewrites that a dialect's converter offers at the cursor, as buttons under it
  const setRewrites = StateEffect.define<Tooltip | null>();
  const rewrites = StateField.define<Tooltip | null>({
    create: () => null,
    update: (value, tr) => {
      const e = tr.effects.find((e) => e.is(setRewrites));
      if (e) return e.value;
      return tr.docChanged || tr.selection ? null : value;
    },
    provide: (f) => showTooltip.from(f),
  });
  const showRewrites = async (view: EditorView) => {
    const { doc } = view.state;
    const pos = view.state.selection.main.head;
    const p = position(view.state, pos);
    const list = await queries.latest<Action[]>("dialectActions", view.state, current(), p.line, p.col) ?? [];
    if (list.length === 0 || view.state.doc !== doc) return;
    const tooltip: Tooltip = {
      pos,
      create: () => {
        const dom = document.createElement("div");
        dom.className = "yomi-actions";
        for (const a of list) {
          const button = document.createElement("button");
          button.textContent = a.title;
          button.onclick = () => {
            view.dispatch({ effects: setRewrites.of(null) });
            applyEdits(view, a.edits, current());
            view.focus();
          };
          dom.append(button);
        }
        return { dom };
      },
    };
    view.dispatch({ effects: setRewrites.of(tooltip) });
  };
  const hideRewrites = (view: EditorView) => {
    if (!view.state.field(rewrites)) return false;
    view.dispatch({ effects: setRewrites.of(null) });
    return true;
  };

  return [
    autocompletion({ override: [complete], activateOnTyping: true }),
    rewrites,
    hover,
    signature,
    signaturePlugin,
    hints,
    highlights,
    keymap.of([
      { key: "F12", run: (v) => { void goToDefinition(v); return true; } },
      { key: "F2", run: (v) => { void rename(v); return true; } },
      { key: "Mod-.", run: (v) => { void showRewrites(v); return true; } },
      { key: "Escape", run: hideRewrites },
    ]),
    EditorView.domEventHandlers({
      mousedown: (e, view) => {
        if (!(e.ctrlKey || e.metaKey)) return false;
        const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
        if (pos == null || !view.state.wordAt(pos)) return false;
        void goToDefinition(view, pos);
        return true;
      },
    }),
  ];
}

interface Token { line: number; col: number; len: number; kind: string }

/**
 * Highlighting of a dialect file with the ranges that its converter gives (`dialectTokens`). `name()` is the module of
 * the file in the view.
 */
export function dialectHighlight(queries: EditorQueries, name: () => string): Extension {
  const marks = new Map<string, Decoration>();
  const mark = (kind: string) => {
    let m = marks.get(kind);
    if (!m) marks.set(kind, (m = Decoration.mark({ class: `yomi-token-${kind}` })));
    return m;
  };
  return ViewPlugin.fromClass(class {
    decorations: DecorationSet = Decoration.none;
    timer: number | undefined;
    constructor(readonly view: EditorView) { this.schedule(0); }
    update(u: ViewUpdate) {
      this.decorations = this.decorations.map(u.changes);
      if (u.docChanged) this.schedule(200);
    }
    destroy() { clearTimeout(this.timer); }
    schedule(delay: number) {
      clearTimeout(this.timer);
      this.timer = window.setTimeout(async () => {
        const { state } = this.view;
        // No highlighting while the converter does not compile
        const tokens = await queries.latest<Token[]>("dialectTokens", state, name()) ?? [];
        if (this.view.state.doc !== state.doc) return;
        const ranges = tokens
          .filter((t) => t.line <= state.doc.lines)
          .map((t) => ({ from: offset(state, t), to: offset(state, { line: t.line, col: t.col + t.len }), kind: t.kind }))
          .filter((r) => r.from < r.to)
          .sort((a, b) => a.from - b.from || a.to - b.to);
        const b = new RangeSetBuilder<Decoration>();
        let end = 0;
        for (const r of ranges) {
          if (r.from < end) continue;
          b.add(r.from, r.to, mark(r.kind));
          end = r.to;
        }
        this.decorations = b.finish();
        this.view.dispatch({});
      }, delay);
    }
  }, { decorations: (v) => v.decorations });
}

export type { Action };
