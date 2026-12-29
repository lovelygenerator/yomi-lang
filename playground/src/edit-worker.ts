// The worker that answers the editor: diagnostics, completion, hover, formatting and the label transition graph. It is
// apart from the run worker, so that checking an edit does not hold up the frames of a game.
import { initSync, Yomi } from "./pkg/yomi_wasm.js";
import decls from "./decls.json";
import { type DiagramDir, type LabelGraph, renderLabelGraph, resetDiagramLayout } from "./diagram";
import { type Project, serve } from "./protocol";
import type { ReachedLabel } from "./quality-text";
import { YomiOf } from "./yomi-of";

const yomis = new YomiOf(JSON.stringify(decls));
type Query = (sources: unknown, ...args: unknown[]) => unknown;

serve((module) => initSync({ module }), (method, args) => {
  if (method === "relayout") return resetDiagramLayout();
  const [project, ...rest] = args as [Project, ...unknown[]];
  const yomi = yomis.get(project);
  if (method === "graph") return graph(yomi, project, rest[0] as DiagramDir, rest[1] as ReachedLabel[] | undefined);
  return (yomi as unknown as Record<string, Query>)[method](project.sources, ...rest);
});

/** The SVG of the label transition graph (with `reached`, what the exploration reached on it), or `null` without labels. */
async function graph(yomi: Yomi, project: Project, dir: DiagramDir, reached?: ReachedLabel[]): Promise<string | null> {
  const compiled = yomi.compile(project.sources);
  const graph = compiled.labelGraph() as LabelGraph;
  compiled.free();
  if (graph.nodes.length === 0) return null;
  if (reached) {
    const of = new Map(reached.map((l) => [l.name, l]));
    for (const n of graph.nodes) n.coverage = of.get(`${n.module}::${n.name}`);
  }
  return (await renderLabelGraph(graph, dir, reached ? "quality" : "code")).svg;
}
