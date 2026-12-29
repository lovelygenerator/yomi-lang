// The templates of `yomi new` (crates/yomi-cli/src/commands/new/<lang>/<kind>/), offered as "new" in the list of
// examples. Only the kinds that need no declaration file of a host (`flow` needs one).
import type { File } from "./examples";

const sources = import.meta.glob<string>("../../crates/yomi-cli/src/commands/new/*/*/*.yomi", {
  query: "?raw",
  import: "default",
  eager: true,
});

export const TEMPLATE_KINDS = ["game", "script", "lib"] as const;
export type TemplateKind = (typeof TEMPLATE_KINDS)[number];

/** The package name that the templates show in comments. */
const PACKAGE = "my_app";

/** The files of the template `kind` with comments and strings in `lang`. */
export function templateFiles(kind: TemplateKind, lang: "ja" | "en"): File[] {
  const dir = `../../crates/yomi-cli/src/commands/new/${lang}/${kind}/`;
  return Object.entries(sources)
    .filter(([path]) => path.startsWith(dir))
    .map(([path, text]) => ({ name: path.slice(dir.length), text: text.replaceAll("PACKAGE_NAME", PACKAGE) }));
}

/** The first text of a file added with "Add a file": the template of `yomi new --file` for its kind (none for a dialect). */
export function newFileText(kind: "core" | "script" | "dialect", module: string, lang: "ja" | "en"): string {
  if (kind === "dialect") return "";
  const file = kind === "core" ? "module.yomi" : "script.script.yomi";
  const text = sources[`../../crates/yomi-cli/src/commands/new/${lang}/file/${file}`] ?? "";
  const name = module.replaceAll("/", "::");
  const last = name.slice(name.lastIndexOf(":") + 1);
  return text.replaceAll("MODULE_USE", name).replaceAll("MODULE_NAME", name).replaceAll("MODULE_LAST", last);
}
