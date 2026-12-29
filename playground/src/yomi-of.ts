import { Yomi } from "./pkg/yomi_wasm.js";
import type { Project } from "./protocol";

/** The `Yomi` for a project, made again only when the dialects change. */
export class YomiOf {
  private yomi?: Yomi;
  private lang = "";
  private dialects = "";

  constructor(private decls: string) {}

  get({ lang, dialects }: Project): Yomi {
    const d = JSON.stringify(dialects);
    if (!this.yomi || d !== this.dialects) {
      this.yomi?.free();
      this.yomi = new Yomi({ lang, decls: this.decls, dialects });
      this.dialects = d;
    } else if (lang !== this.lang) {
      this.yomi.setLang(lang);
    }
    this.lang = lang;
    return this.yomi;
  }
}
