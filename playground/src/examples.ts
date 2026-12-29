// The example sources (examples/**/*.yomi). index.json gives their order, titles and files (`file` for an example of one
// file, `files` for one of several); scripts/check-examples.mjs checks them.
import index from "./examples/index.json";

export type Kind = "core" | "script" | "dialect";

/** A file of the playground: `name` is its file name (`main.yomi`, `story.script.yomi`, `quiz.flow.yomi`). */
export interface File { name: string; text: string }

export interface Example {
  id: string;
  /** The group in the list of examples: the kind of its file, or "multi" for an example of several files. */
  group: Kind | "multi";
  title: { en: string; ja: string };
  files: File[];
}

interface Entry { id: string; file?: string; files?: string[]; title: { en: string; ja: string } }

const sources = import.meta.glob<string>("./examples/**/*.yomi", { query: "?raw", import: "default", eager: true });

const NAME = /^([\p{L}_][\p{L}\p{N}_]*)(?:\.([\p{L}_][\p{L}\p{N}_]*))?\.yomi$/u;

/** Whether `name` is a file name of the playground: `module.yomi` or `module.dsl.yomi` with identifiers. */
export const isFileName = (name: string): boolean => NAME.test(name);

/**
 * The module, the kind and the dialect of a file name: `name.yomi` is the core language, `name.script.yomi` a script
 * file and `name.other.yomi` a file in the dialect `other`.
 */
export function moduleOf(name: string): { module: string; kind: Kind; dialect?: string } {
  const m = NAME.exec(name);
  const module = m?.[1] ?? name.replace(/\..*$/, "");
  const dsl = m?.[2];
  if (dsl === undefined) return { module, kind: "core" };
  if (dsl === "script") return { module, kind: "script" };
  return { module, kind: "dialect", dialect: dsl };
}

/** The file name of `module` with `kind` (`dialect` names the dialect of a dialect file). */
export const fileName = (module: string, kind: Kind, dialect?: string): string =>
  kind === "core" ? `${module}.yomi` : kind === "script" ? `${module}.script.yomi` : `${module}.${dialect}.yomi`;

const base = (path: string) => path.slice(path.lastIndexOf("/") + 1);

export const examples: Example[] = (index as Entry[]).map((e) => {
  if (e.files) {
    return { id: e.id, group: "multi", title: e.title, files: e.files.map((f) => ({ name: base(f), text: sources[`./examples/${f}`] })) };
  }
  // An example of one file is the module `main`.
  const kind = moduleOf(base(e.file!)).kind;
  return { id: e.id, group: kind, title: e.title, files: [{ name: fileName("main", kind), text: sources[`./examples/${e.file}`] }] };
});
