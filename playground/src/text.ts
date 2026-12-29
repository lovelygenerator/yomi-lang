// The layout of texts (`gfx::text`, the parts of `ui`): the same lines where they are drawn (the page) and where they are
// measured (the run worker).

const FONT = "system-ui, 'Noto Sans JP', sans-serif";
type Context = Pick<CanvasRenderingContext2D, "font" | "measureText">;

export function fontOf(size: number, name?: string): string {
  return `${size}px ${name ? `"${name}", ` : ""}${FONT}`;
}

/** The lines of a text in the font of `ctx`, wrapped at `maxWidth`. */
export function linesOf(ctx: Context, text: string, maxWidth?: number): string[] {
  const lines: string[] = [];
  for (const para of text.split("\n")) {
    if (maxWidth === undefined) {
      lines.push(para);
      continue;
    }
    let line = "";
    for (const ch of [...para]) {
      const next = line + ch;
      if (line && ctx.measureText(next.trimEnd()).width > maxWidth) {
        const cut = /\s/.test(ch) ? -1 : line.lastIndexOf(" ");
        if (cut > 0) {
          lines.push(line.slice(0, cut));
          line = line.slice(cut + 1) + ch;
        } else {
          lines.push(line.trimEnd());
          line = /\s/.test(ch) ? "" : ch;
        }
      } else {
        line = next;
      }
    }
    lines.push(line);
  }
  return lines;
}

let context: Context | null | undefined;

/** The size of the box of a text, for `Run.ui`; `null` where there is no canvas (then the size is estimated). */
export function measure(text: string, size: number, font: string | undefined, maxWidth: number | undefined, lineHeight: number) {
  if (context === undefined) {
    context = typeof OffscreenCanvas === "undefined" ? null : new OffscreenCanvas(1, 1).getContext("2d");
  }
  if (!context) return null;
  const ctx = context;
  ctx.font = fontOf(size, font);
  const lines = linesOf(ctx, text, maxWidth);
  // The spaces at the end of a text on one line count, for the caret in a text being written
  const width = (line: string) => ctx.measureText(maxWidth === undefined ? line : line.trimEnd()).width;
  return { w: Math.max(0, ...lines.map(width)), h: lines.length * size * lineHeight };
}
