// The worker that compiles and runs the scripts (`run-host.ts` does the work).
import { initSync } from "./pkg/yomi_wasm.js";
import decls from "./decls.json";
import { serve } from "./protocol";
import { RunHost } from "./run-host";

const host = new RunHost(JSON.stringify(decls));
serve((module) => initSync({ module }), (method, args) =>
  (host as unknown as Record<string, (...args: unknown[]) => unknown>)[method](...args));
