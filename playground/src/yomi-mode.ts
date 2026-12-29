import { StreamLanguage, type StringStream } from "@codemirror/language";

// A simple mode made from the TextMate grammar of the VS Code extension (editors/vscode/syntaxes). The word lists are the
// reserved words and built-in names of yomi-core, which a test of yomi-cli (tests/editor_grammar.rs) compares.
const keywords = new Set(
  "identity label jump call choice use end pub save persistent var let fn if else while for loop in match break continue true false enum struct trait impl self dyn mut return yield script spawn defer select scope type".split(
    " ",
  ),
);
const types = new Set(
  "Self int i64 float f64 fixed bool char str String list Vec map HashMap Option Result Identity Ordering Range Iter Fiber JoinError Sender Receiver".split(
    " ",
  ),
);
const values = new Set(["Some", "None", "Ok", "Err"]);

interface State {
  // Closing characters of the strings and quote lines we are inside (`"` or `」`), innermost last; `}` for `${`.
  stack: string[];
  // How many block comments (`/* … */`, which nest) we are inside.
  comment: number;
  // Number of `#` delimiters for an active raw string (`null` when not inside one).
  rawHashes: number | null;
}

function inComment(stream: StringStream, state: State): string {
  while (!stream.eol() && state.comment > 0) {
    if (stream.match("/*")) state.comment++;
    else if (stream.match("*/")) state.comment--;
    else stream.next();
  }
  return "comment";
}

function inRawString(stream: StringStream, state: State): string {
  const close = `"${"#".repeat(state.rawHashes ?? 0)}`;
  while (!stream.eol()) {
    if (stream.match(close)) {
      state.rawHashes = null;
      return "string";
    }
    stream.next();
  }
  return "string";
}

function inText(stream: StringStream, state: State, close: string): string {
  while (!stream.eol()) {
    if (stream.match("${")) {
      state.stack.push("}");
      return "string";
    }
    const ch = stream.next();
    if (close === '"' && ch === "\\") {
      stream.next();
    } else if (ch === close) {
      state.stack.pop();
      return "string";
    }
  }
  if (close === '"') state.stack.pop();
  return "string";
}

export const yomiLanguage = StreamLanguage.define<State>({
  name: "yomi",
  startState: () => ({ stack: [], comment: 0, rawHashes: null }),
  copyState: (s) => ({ stack: [...s.stack], comment: s.comment, rawHashes: s.rawHashes }),
  token(stream, state) {
    if (state.comment > 0) return inComment(stream, state);
    if (state.rawHashes !== null) return inRawString(stream, state);
    const top = state.stack[state.stack.length - 1];
    if (top === '"' || top === "」") return inText(stream, state, top);
    if (stream.eatSpace()) return null;
    if (top === "}" && stream.peek() === "}") {
      stream.next();
      state.stack.pop();
      return "string";
    }
    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.match("/*")) {
      state.comment = 1;
      return inComment(stream, state);
    }
    const raw = stream.match(/^r(#*)"/) as RegExpMatchArray | null;
    if (raw) {
      state.rawHashes = raw[1].length;
      return inRawString(stream, state);
    }
    if (stream.peek() === '"') {
      stream.next();
      state.stack.push('"');
      return inText(stream, state, '"');
    }
    if (stream.peek() === "「") {
      stream.next();
      state.stack.push("」");
      return inText(stream, state, "」");
    }
    // A `char` literal (`'a'`, `'\n'`, `'\u{1F600}'`); a loop label (`'outer`) has no closing quote
    if (stream.match(/^'(\\u\{[0-9a-fA-F]{1,6}\}|\\x[0-9a-fA-F]{2}|\\[nrt0\\'"$]|[^'\\\n])'/u)) return "string";
    if (stream.match(/^@[\p{L}_][\p{L}\p{N}_]*(::[\p{L}_][\p{L}\p{N}_]*)*/u)) return "macroName";
    // An attribute line (`#[deprecated]`, `#[non_exhaustive]`): its name is a meta word, the rest is colored as usual
    if (stream.match(/^#\[\s*(deprecated|non_exhaustive|requires|ensures|test|history|explore)\b/)) return "meta";
    if (stream.match(/^#[a-z0-9_]+/)) return "labelName";
    if (stream.match(/^(0x[0-9a-fA-F_]+|0o[0-7_]+|0b[01_]+|[0-9][0-9_]*(\.[0-9][0-9_]*)?([eE][+-]?[0-9][0-9_]*)?)(_?(i64|f64|fx))?/)) return "number";
    const word = stream.match(/^[\p{L}_][\p{L}\p{N}_]*/u) as RegExpMatchArray | null;
    if (word) {
      const w = word[0];
      if (keywords.has(w)) return "keyword";
      if (types.has(w)) return "typeName";
      if (values.has(w)) return "atom";
      return "variableName";
    }
    stream.next();
    return null;
  },
  languageData: { commentTokens: { line: "//", block: { open: "/*", close: "*/" } } },
});
