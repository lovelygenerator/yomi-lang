// The host of the sketch packages (`frame` and `gfx`): draws the shapes of `frame::next` on a canvas and gathers the
// input of each frame (`frame::Tick`).

import { fontOf, linesOf } from "./text";

interface Point { x: number; y: number }

/** The shapes of a frame (`Run.shapes`): operations `[number, count of values, values…]` and the strings they name. */
export interface ShapeList { data: Float64Array; strings: string[] }

const Op = {
  Clear: 1, Circle: 2, Ellipse: 3, Rect: 4, Line: 5, Polyline: 6, Polygon: 7, Bezier: 8, Arc: 9, Path: 10, Text: 11,
  Image: 12, Group: 13, GroupEnd: 14, Clip: 15, ClipEnd: 16, Ime: 17,
} as const;
const CAPS = ["butt", "round", "square"] as const;
const JOINS = ["round", "miter", "bevel"] as const;
/** The counts of the numbers of a colour, and of a paint: the fill colour and the stroke (colour, width, cap, join). */
const COLOR = 4;
const PAINT = 11;

/** A canvas that draws lists of shapes in logical pixels. */
export class SketchCanvas {
  readonly canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  width = 320;
  height = 240;
  /** Where the script takes text (`gfx::ime`, or a text input of `ui`) in the last frame. */
  ime: Point | null = null;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d")!;
    this.resize(this.width, this.height);
  }

  resize(width: number, height: number) {
    this.width = width;
    this.height = height;
    const dpr = window.devicePixelRatio || 1;
    this.canvas.width = Math.round(width * dpr);
    this.canvas.height = Math.round(height * dpr);
    this.canvas.style.aspectRatio = `${width} / ${height}`;
    this.canvas.style.maxWidth = `${width * 2}px`;
  }

  /** Draws one frame (the shapes of every flow that waits at `frame::next`, in order). */
  draw(frames: ShapeList[]) {
    const ctx = this.ctx;
    const dpr = this.canvas.width / this.width;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);
    this.ime = null;
    for (const shapes of frames) this.shapes(shapes);
  }

  /** The canvas position of a mouse event, in logical pixels. */
  point(e: MouseEvent): Point {
    const r = this.canvas.getBoundingClientRect();
    return { x: ((e.clientX - r.left) / r.width) * this.width, y: ((e.clientY - r.top) / r.height) * this.height };
  }

  private shapes({ data, strings }: ShapeList) {
    for (let i = 0; i < data.length; i += 2 + data[i + 1]) this.shape(data[i], data, i + 2, i + 2 + data[i + 1], strings);
  }

  /** Fills and strokes `path` with the paint at `p`. */
  private paint(d: Float64Array, p: number, path: () => void, rule: CanvasFillRule = "nonzero", miter = false) {
    const ctx = this.ctx;
    ctx.beginPath();
    path();
    if (!Number.isNaN(d[p])) {
      ctx.fillStyle = css(d, p);
      ctx.fill(rule);
    }
    if (!Number.isNaN(d[p + COLOR])) this.stroke(d, p + COLOR, miter);
  }

  private line(d: Float64Array, stroke: number, path: () => void) {
    this.ctx.beginPath();
    path();
    this.stroke(d, stroke);
  }

  /** Strokes the current path with the stroke at `p`. */
  private stroke(d: Float64Array, p: number, miter = false) {
    const ctx = this.ctx;
    ctx.strokeStyle = css(d, p);
    ctx.lineWidth = d[p + COLOR];
    ctx.lineCap = CAPS[d[p + COLOR + 1]] ?? "butt";
    ctx.lineJoin = miter ? "miter" : (JOINS[d[p + COLOR + 2]] ?? "round");
    ctx.miterLimit = 4;
    ctx.stroke();
  }

  private arc(x: number, y: number, r: number, start: number, end: number) {
    const full = 2 * Math.PI;
    const d = Math.max(-full, Math.min(full, end - start));
    this.ctx.arc(x, y, r, start, start + d, d < 0);
  }

  private points(d: Float64Array, from: number, to: number) {
    for (let i = from; i < to; i += 2) {
      if (i === from) this.ctx.moveTo(d[i], d[i + 1]);
      else this.ctx.lineTo(d[i], d[i + 1]);
    }
  }

  /** Draws the operation `op` with the values from `v` up to `end` (unknown ones are skipped). */
  private shape(op: number, d: Float64Array, v: number, end: number, strings: string[]) {
    const ctx = this.ctx;
    switch (op) {
      case Op.Clear:
        ctx.save();
        ctx.resetTransform();
        ctx.fillStyle = css(d, v);
        ctx.fillRect(0, 0, this.canvas.width, this.canvas.height);
        ctx.restore();
        break;
      case Op.Circle:
        this.paint(d, v + 3, () => ctx.arc(d[v], d[v + 1], d[v + 2], 0, 2 * Math.PI));
        break;
      case Op.Ellipse:
        this.paint(d, v + 4, () => ctx.ellipse(d[v], d[v + 1], d[v + 2], d[v + 3], 0, 0, 2 * Math.PI));
        break;
      case Op.Rect:
        this.paint(d, v + 4, () => ctx.rect(d[v], d[v + 1], d[v + 2], d[v + 3]), "nonzero", true);
        break;
      case Op.Line:
        this.line(d, v + 4, () => this.points(d, v, v + 4));
        break;
      case Op.Polyline:
        this.line(d, v, () => this.points(d, v + 7, end));
        break;
      case Op.Polygon:
        this.paint(d, v, () => {
          this.points(d, v + PAINT, end);
          ctx.closePath();
        });
        break;
      case Op.Bezier:
        this.line(d, v + 8, () => {
          ctx.moveTo(d[v], d[v + 1]);
          ctx.bezierCurveTo(d[v + 2], d[v + 3], d[v + 4], d[v + 5], d[v + 6], d[v + 7]);
        });
        break;
      case Op.Arc:
        this.line(d, v + 5, () => this.arc(d[v], d[v + 1], d[v + 2], d[v + 3], d[v + 4]));
        break;
      case Op.Path:
        this.paint(d, v, () => this.segments(d, v + PAINT + 1, end), d[v + PAINT] === 1 ? "evenodd" : "nonzero");
        break;
      case Op.Text:
        this.text(d, v, strings);
        break;
      case Op.Ime: {
        const p = ctx.getTransform().transformPoint({ x: d[v], y: d[v + 1] });
        const dpr = this.canvas.width / this.width;
        this.ime = { x: p.x / dpr, y: p.y / dpr };
        break;
      }
      case Op.Image: {
        // The playground has no images: a placeholder of the same place and size.
        const [x, y] = [d[v + 1], d[v + 2]];
        const w = Number.isNaN(d[v + 3]) ? 32 : d[v + 3];
        const h = Number.isNaN(d[v + 4]) ? 32 : d[v + 4];
        ctx.save();
        ctx.fillStyle = "rgba(128, 128, 128, 0.5)";
        ctx.strokeStyle = "rgba(192, 192, 192, 0.8)";
        ctx.setLineDash([3, 2]);
        ctx.lineWidth = 1;
        ctx.fillRect(x, y, w, h);
        ctx.strokeRect(x, y, w, h);
        ctx.restore();
        break;
      }
      case Op.Group:
        ctx.save();
        ctx.translate(d[v], d[v + 1]);
        ctx.rotate(d[v + 2]);
        ctx.scale(d[v + 3], d[v + 4]);
        break;
      case Op.Clip:
        ctx.save();
        ctx.beginPath();
        ctx.rect(d[v], d[v + 1], d[v + 2], d[v + 3]);
        ctx.clip();
        break;
      case Op.GroupEnd:
      case Op.ClipEnd:
        ctx.restore();
        break;
    }
  }

  private segments(d: Float64Array, from: number, end: number) {
    const ctx = this.ctx;
    for (let i = from; i < end;) {
      const p = i + 1;
      switch (d[i]) {
        case 0:
          ctx.moveTo(d[p], d[p + 1]);
          i = p + 2;
          break;
        case 1:
          ctx.lineTo(d[p], d[p + 1]);
          i = p + 2;
          break;
        case 2:
          ctx.quadraticCurveTo(d[p], d[p + 1], d[p + 2], d[p + 3]);
          i = p + 4;
          break;
        case 3:
          ctx.bezierCurveTo(d[p], d[p + 1], d[p + 2], d[p + 3], d[p + 4], d[p + 5]);
          i = p + 6;
          break;
        case 4:
          this.arc(d[p], d[p + 1], d[p + 2], d[p + 3], d[p + 4]);
          i = p + 5;
          break;
        case 5:
          ctx.closePath();
          i = p;
          break;
        default:
          return;
      }
    }
  }

  private text(d: Float64Array, v: number, strings: string[]) {
    const ctx = this.ctx;
    const [s, font, x, y, size] = d.subarray(v, v + 5);
    const [anchor, maxWidth, align, lineHeight] = d.subarray(v + 5 + COLOR, v + 9 + COLOR);
    ctx.font = fontOf(size, Number.isNaN(font) ? undefined : strings[font]);
    const lines = linesOf(ctx, strings[s], Number.isNaN(maxWidth) ? undefined : maxWidth);
    const step = size * lineHeight;
    const widths = lines.map((line) => ctx.measureText(line.trimEnd()).width);
    const width = Math.max(0, ...widths);
    // The anchors go from the top left to the bottom right, three in a row
    const left = x - (width * (anchor % 3)) / 2;
    const top = y - (step * lines.length * Math.floor(anchor / 3)) / 2;
    ctx.fillStyle = css(d, v + 5);
    ctx.textBaseline = "middle";
    ctx.textAlign = "left";
    lines.forEach((line, i) => ctx.fillText(line, left + ((width - widths[i]) * align) / 2, top + step * i + step / 2));
  }
}

/** The CSS colour of the four numbers at `p`. */
function css(d: Float64Array, p: number): string {
  return `rgba(${Math.round(d[p] * 255)}, ${Math.round(d[p + 1] * 255)}, ${Math.round(d[p + 2] * 255)}, ${d[p + 3]})`;
}

const PAD_BUTTONS = [
  "South", "East", "West", "North", "LeftTrigger", "RightTrigger", "LeftTrigger2", "RightTrigger2", "Select", "Start",
  "LeftThumb", "RightThumb", "DPadUp", "DPadDown", "DPadLeft", "DPadRight", "Mode",
];
/** What the text area for writing always holds, since phones tell a deleted letter only when there is one. */
const BLANK = " ";
/** How much larger one step of the wheel makes a `ui::pan` (the natural logarithm). */
const ZOOM_STEP = 0.2;
const MOUSE_BUTTONS = ["left", "middle", "right"];

/** Gathers the input between frames, as the `input` of `frame::Tick`. */
export class FrameInput {
  private mouse: Point | null = null;
  private mouseDown = new Set<string>();
  private keysDown = new Set<string>();
  private pressed = { mouse: new Set<string>(), keys: new Set<string>() };
  private released = { mouse: new Set<string>(), keys: new Set<string>() };
  private padsBefore = new Set<string>();
  private text = "";
  private preedit = "";
  private wheel = 0;
  /** The fingers on the canvas. Two of them turn the wheel by how far they spread. */
  private touches = new Map<number, Point>();
  private sketch: SketchCanvas;
  private writer: HTMLTextAreaElement;

  /** `writer` is an invisible text area right before the canvas. It has the focus while the script takes text, so that input
   * methods and the keyboards of phones work. */
  constructor(sketch: SketchCanvas, writer: HTMLTextAreaElement) {
    this.sketch = sketch;
    this.writer = writer;
    const c = sketch.canvas;
    window.addEventListener("pointermove", (e) => {
      if (this.touches.has(e.pointerId) && this.pinch(e)) return;
      // A hidden canvas has no size: the cursor is not on it
      const p = sketch.point(e);
      this.mouse = Number.isFinite(p.x) && Number.isFinite(p.y) ? p : null;
    });
    document.addEventListener("mouseleave", () => { this.mouse = null; });
    c.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "touch") {
        const p = sketch.point(e);
        this.touches.set(e.pointerId, p);
        if (this.touches.size > 1) return;
        this.mouse = p;
      }
      (sketch.ime ? writer : c).focus();
      const b = MOUSE_BUTTONS[e.button];
      if (b) { this.mouseDown.add(b); this.pressed.mouse.add(b); }
      e.preventDefault();
    });
    for (const up of ["pointerup", "pointercancel"] as const) {
      window.addEventListener(up, (e) => {
        // While another finger is still there, the press goes on
        if (this.touches.delete(e.pointerId) && this.touches.size > 0) return;
        const b = MOUSE_BUTTONS[Math.max(e.button, 0)];
        if (b && this.mouseDown.delete(b)) this.released.mouse.add(b);
      });
    }
    c.addEventListener("mousedown", (e) => e.preventDefault());
    c.addEventListener("contextmenu", (e) => e.preventDefault());
    c.addEventListener("wheel", (e) => { this.wheel -= e.deltaY / 100; e.preventDefault(); }, { passive: false });
    c.addEventListener("keydown", (e) => {
      if (e.ctrlKey || e.metaKey) return;
      this.down(e);
      if (e.key.length === 1) this.text += e.key;
      if (e.key !== "Tab") e.preventDefault();
    });
    writer.addEventListener("keydown", (e) => {
      // The keys of an input method are not for the script; those of a phone have no code
      if (e.ctrlKey || e.metaKey || e.isComposing || e.keyCode === 229) return;
      this.down(e);
      if (e.key.length > 1 && e.key !== "Tab") e.preventDefault();
    });
    writer.addEventListener("compositionupdate", (e) => { this.preedit = e.data; });
    writer.addEventListener("compositionend", () => { this.preedit = ""; this.written(); });
    writer.addEventListener("input", (e) => { if (!(e as InputEvent).isComposing) this.written(); });
    writer.value = BLANK;
    for (const target of [c, writer] as HTMLElement[]) {
      target.addEventListener("keyup", (e) => {
        if (this.keysDown.delete(e.code)) this.released.keys.add(e.code);
      });
      target.addEventListener("blur", () => {
        for (const k of this.keysDown) this.released.keys.add(k);
        this.keysDown.clear();
      });
    }
  }

  /** Moves a finger. Whether there are two, which turn the wheel in the middle of them instead of moving the mouse. */
  private pinch(e: PointerEvent): boolean {
    if (this.touches.size < 2) {
      this.touches.set(e.pointerId, this.sketch.point(e));
      return false;
    }
    const spread = () => {
      const [a, b] = [...this.touches.values()];
      return { far: Math.max(Math.hypot(a.x - b.x, a.y - b.y), 1), middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
    };
    const before = spread().far;
    this.touches.set(e.pointerId, this.sketch.point(e));
    const { far, middle } = spread();
    this.wheel += Math.log(far / before) / ZOOM_STEP;
    this.mouse = middle;
    return true;
  }

  private down(e: KeyboardEvent) {
    if (e.repeat) return;
    this.keysDown.add(e.code);
    this.pressed.keys.add(e.code);
  }

  /** Takes what the text area has over its blank; without the blank, a phone deleted a letter. */
  private written() {
    const { value } = this.writer;
    if (value === "") this.pressed.keys.add("Backspace");
    this.text += value.startsWith(BLANK) ? value.slice(BLANK.length) : value;
    this.writer.value = BLANK;
  }

  /** Follows the place where the script takes text, after a frame is drawn. */
  follow() {
    const { sketch: { ime, canvas, width }, writer } = this;
    if (ime) {
      const scale = canvas.clientWidth / width;
      writer.style.left = `${canvas.offsetLeft + ime.x * scale}px`;
      writer.style.top = `${canvas.offsetTop + ime.y * scale}px`;
      if (document.activeElement === canvas) writer.focus();
    } else if (document.activeElement === writer) {
      canvas.focus();
    }
  }

  /** The input since the previous call. */
  take() {
    const pads = [...navigator.getGamepads?.() ?? []].filter((p): p is Gamepad => p !== null);
    const padsDown = new Set<string>();
    for (const p of pads) p.buttons.forEach((b, i) => { if (b.pressed && PAD_BUTTONS[i]) padsDown.add(PAD_BUTTONS[i]); });
    const axis = (i: number) => {
      const v = pads[0]?.axes[i] ?? 0;
      return Math.abs(v) < 0.1 ? 0 : Math.max(-1, Math.min(1, v));
    };
    const input = {
      mouse: this.mouse,
      mouse_down: [...this.mouseDown],
      mouse_pressed: [...this.pressed.mouse],
      mouse_released: [...this.released.mouse],
      keys_down: [...this.keysDown],
      keys_pressed: [...this.pressed.keys],
      keys_released: [...this.released.keys],
      text: this.text,
      wheel: this.wheel,
      pads_down: [...padsDown],
      pads_pressed: [...padsDown].filter((b) => !this.padsBefore.has(b)),
      pads_released: [...this.padsBefore].filter((b) => !padsDown.has(b)),
      left_stick: { x: axis(0), y: axis(1) },
      right_stick: { x: axis(2), y: axis(3) },
      preedit: this.preedit,
    };
    this.pressed.mouse.clear();
    this.pressed.keys.clear();
    this.released.mouse.clear();
    this.released.keys.clear();
    this.padsBefore = padsDown;
    this.text = "";
    this.wheel = 0;
    return input;
  }
}
