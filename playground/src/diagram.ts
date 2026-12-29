/**
 * Lazy-loaded wrapper around `yomi-diagram-wasm` (`src/pkg-diagram`).
 * The WASM binary is fetched only when the user opens the transition graph panel. Used in the edit worker.
 */

export interface LabelNode {
  module: string;
  name: string;
  line: number;
  col: number;
  /** What the exploration reached of the label, to draw it on the graph. */
  coverage?: { reached: boolean; stops: number; reachedStops: number };
}

export interface LabelEdge {
  module: string;
  label: string;
  toModule: string;
  toLabel: string;
  kind: "jump" | "call" | "spawn";
  line: number;
  col: number;
}

export interface LabelGraph {
  nodes: LabelNode[];
  edges: LabelEdge[];
}

export interface RenderedDiagram {
  svg: string;
  width: number;
  height: number;
}

export type DiagramDir = "TB" | "LR";

interface DiagramRenderer {
  renderLabelGraph(graphJson: string, dir?: string): RenderedDiagram;
  relayout(): void;
}

/** The graphs of the page. Each has its own renderer, which keeps the places of its nodes across the edits. */
export type GraphUse = "code" | "quality";
const renderers = new Map<GraphUse, Promise<DiagramRenderer>>();

function getRenderer(use: GraphUse): Promise<DiagramRenderer> {
  let renderer = renderers.get(use);
  if (!renderer) {
    renderer = (async () => {
      const mod = await import("./pkg-diagram/yomi_diagram_wasm.js");
      await mod.default();
      return new mod.Renderer() as DiagramRenderer;
    })();
    // A failed download is tried again
    renderer.catch(() => renderers.delete(use));
    renderers.set(use, renderer);
  }
  return renderer;
}

/** Renders a label transition graph to SVG, loading the diagram WASM on first use. */
export async function renderLabelGraph(graph: LabelGraph, dir: DiagramDir, use: GraphUse): Promise<RenderedDiagram> {
  const renderer = await getRenderer(use);
  return renderer.renderLabelGraph(JSON.stringify(graph), dir);
}

/** Discards the remembered layouts of the renderers that have been loaded. */
export async function resetDiagramLayout(): Promise<void> {
  for (const renderer of renderers.values()) (await renderer).relayout();
}
