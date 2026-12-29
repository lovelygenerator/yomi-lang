// Sharing the files in the URL's fragment: `#core=…` or `#script=…` for the one file `main` (the old form, still read),
// and `#files=…` for the rest (JSON of the files and the active one). The text is compressed with deflate-raw, in
// base64url. The fragment is not sent to the server, so this works on a static host.
import { type File, fileName, moduleOf } from "./examples";

export interface Shared { files: File[]; active: number }

async function pipe(bytes: Uint8Array<ArrayBuffer>, stream: CompressionStream | DecompressionStream): Promise<Uint8Array<ArrayBuffer>> {
  const out = new Blob([bytes]).stream().pipeThrough(stream);
  return new Uint8Array(await new Response(out).arrayBuffer());
}

function toBase64Url(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function fromBase64Url(s: string): Uint8Array<ArrayBuffer> {
  const b = atob(s.replace(/-/g, "+").replace(/_/g, "/"));
  return Uint8Array.from(b, (c) => c.charCodeAt(0));
}

const deflate = async (text: string) => toBase64Url(await pipe(new TextEncoder().encode(text), new CompressionStream("deflate-raw")));
const inflate = async (data: string) => new TextDecoder().decode(await pipe(fromBase64Url(data), new DecompressionStream("deflate-raw")));

/** The URL of the current page that holds `shared`. */
export async function shareUrl(shared: Shared): Promise<string> {
  const url = new URL(location.href);
  const [only] = shared.files;
  const { module, kind } = moduleOf(only.name);
  if (shared.files.length === 1 && module === "main" && kind !== "dialect") {
    url.hash = `${kind}=${await deflate(only.text)}`;
  } else {
    url.hash = `files=${await deflate(JSON.stringify(shared))}`;
  }
  return url.toString();
}

/** The files in the fragment of the current URL, if it holds them. */
export async function readShared(): Promise<Shared | undefined> {
  const m = /^#(core|script|files)=([A-Za-z0-9_-]+)$/.exec(location.hash);
  if (!m) return undefined;
  try {
    const text = await inflate(m[2]);
    if (m[1] !== "files") return { files: [{ name: fileName("main", m[1] as "core" | "script"), text }], active: 0 };
    const shared = JSON.parse(text) as Shared;
    const ok = Array.isArray(shared.files) && shared.files.length > 0
      && shared.files.every((f) => typeof f?.name === "string" && typeof f?.text === "string");
    if (!ok) return undefined;
    const active = Number.isInteger(shared.active) && shared.active >= 0 && shared.active < shared.files.length ? shared.active : 0;
    return { files: shared.files.map((f) => ({ name: f.name, text: f.text })), active };
  } catch {
    return undefined;
  }
}
