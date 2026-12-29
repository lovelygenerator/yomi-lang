// Node module hooks for running playground TypeScript unit tests directly under Node.js without Vite or node_modules.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const stubs = {
  "@codemirror/language": "export const StreamLanguage = { define: (spec) => spec };",
  "@codemirror/autocomplete": "export const autocompletion = () => ({});",
  "@codemirror/lint": "export {};",
  "@codemirror/state": `
    export const StateEffect = { define: () => ({ of: (v) => v }) };
    export const StateField = { define: (cfg) => cfg };
    export class RangeSetBuilder { add() {} finish() { return {}; } }
  `,
  "@codemirror/view": `
    export const Decoration = { mark: () => ({}), widget: () => ({}), none: {} };
    export const EditorView = { theme: () => ({}), domEventHandlers: () => ({}), decorations: { from: () => ({}) } };
    export const hoverTooltip = () => ({});
    export const keymap = { of: () => ({}) };
    export const showTooltip = { computeN: () => ({}) };
    export const ViewPlugin = { fromClass: () => ({}) };
    export class WidgetType {}
  `,
};

export function resolve(specifier, context, nextResolve) {
  if (specifier in stubs) {
    return { url: `stub:${specifier}`, shortCircuit: true };
  }
  if (specifier.startsWith(".") && context.parentURL?.startsWith("file:")) {
    const dir = path.dirname(fileURLToPath(context.parentURL));
    if (!path.extname(specifier)) {
      const tsPath = path.join(dir, `${specifier}.ts`);
      if (fs.existsSync(tsPath)) {
        return { url: pathToFileURL(tsPath).href, shortCircuit: true };
      }
    }
  }
  return nextResolve(specifier, context);
}

export function load(url, context, nextLoad) {
  if (url.startsWith("stub:")) {
    return { format: "module", source: stubs[url.slice(5)], shortCircuit: true };
  }
  if (url.endsWith("/examples.ts")) {
    // Strip Vite-only `import.meta.glob` and bare JSON import so pure helpers (`isFileName`, `moduleOf`, `fileName`) can be tested.
    const raw = fs.readFileSync(fileURLToPath(url), "utf8");
    const patched = raw
      .replace(/^import index from "\.\/examples\/index\.json";\s*$/m, "const index: Entry[] = [];")
      .replace(/^const sources = import\.meta\.glob.*$/m, "const sources: Record<string, string> = {};");
    return { format: "module-typescript", source: patched, shortCircuit: true };
  }
  return nextLoad(url, context);
}
