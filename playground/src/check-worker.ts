// The worker that judges the scripts for the "Quality" view (`Yomi.report`). It is apart from the edit worker, because
// exploring the branches can take seconds, and the page starts it again when the scripts change meanwhile.
import { initSync } from "./pkg/yomi_wasm.js";
import decls from "./decls.json";
import { type Project, serve } from "./protocol";
import type { Report } from "./quality-text";
import { YomiOf } from "./yomi-of";

const yomis = new YomiOf(JSON.stringify(decls));

serve((module) => initSync({ module }), (_method, args) => {
  const [project, options] = args as [Project, { start?: string; maxStates: number }];
  return yomis.get(project).report(project.sources, options) as Report;
});
