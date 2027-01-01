"""Reads Rust sources by their tokens alone: comments and strings, the ranges only tests use, `mod` lines and functions.

No syntax tree is built, so that nothing has to be installed. Macros are not expanded: the tokens written in them count as they
are.
"""

import bisect
import math
import re

# The order matters: raw strings before identifiers, characters before lifetimes (`'a`)
LEX = re.compile(
    r"""(?P<line>//[^\n]*)
  | (?P<block>/\*)
  | (?P<raw>\b[bc]?r(?P<hash>\#*)".*?"(?P=hash))
  | (?P<str>(?:\b[bc])?"(?:\\.|[^"\\])*")
  | (?P<char>(?:\bb)?'(?:\\(?:u\{[^}]*\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])')
  | (?P<word>r\#\w+|\w+)""",
    re.X | re.S,
)
BLOCK_EDGE = re.compile(r"/\*|\*/")
STR = "\x01"  # stands for the contents of a string (not a space, so that its lines do not look blank)
NOT_NL = re.compile(r"[^\n]")


def _block_end(text, i):
    """The end of a `/* */`, which can nest."""
    depth = 0
    for m in BLOCK_EDGE.finditer(text, i):
        depth += 1 if m.group() == "/*" else -1
        if depth == 0:
            return m.end()
    return len(text)


class Source:
    """One file.

    `code` is a copy of the same length, with spaces for comments and `STR` for strings and characters (newlines stay).
    """

    def __init__(self, text):
        self.text = text
        self.starts = [0, *(m.end() for m in re.finditer("\n", text))]
        if self.starts[-1] == len(text):
            self.starts.pop()
        out, done, i = [], 0, 0
        self.doc_lines, self.comment_lines, string_lines = set(), set(), set()
        while m := LEX.search(text, i):
            kind, start, i = m.lastgroup, m.start(), m.end()
            if m.group("line"):
                t = m.group()
                doc = t.startswith("//!") or (t.startswith("///") and not t.startswith("////"))
                fill = " "
            elif kind == "block":
                i = _block_end(text, start)
                t = text[start:i]
                doc = t.startswith("/*!") or (t.startswith("/**") and not t.startswith(("/***", "/**/")))
                fill = " "
            elif kind == "word":
                continue
            else:
                fill = STR
            lines = range(self.line(start), self.line(i - 1) + 1)
            (string_lines if fill == STR else self.doc_lines if doc else self.comment_lines).update(lines)
            out += [text[done:start], NOT_NL.sub(fill, text[start:i])]
            done = i
        self.code = "".join([*out, text[done:]])
        self.kinds = []  # "code", "doc", "comment" or "blank" for each line
        for n, line in enumerate(self.code.split("\n")[: len(self.starts)]):
            self.kinds.append(
                "code" if line.strip() or n in string_lines
                else "blank" if not text[self.starts[n] :].split("\n", 1)[0].strip()
                else "doc" if n in self.doc_lines
                else "comment"
            )
        self.close = _pairs(self.code)
        self.test_functions = 0
        self.tests = _test_ranges(self)

    def line(self, pos):
        """The line of a position, from 0."""
        return bisect.bisect_right(self.starts, pos) - 1

    def in_tests(self, pos):
        return any(a <= pos < b for a, b in self.tests)

    def modules(self):
        """The `mod name;` lines: (name, the value of `#[path]`, the inline modules around it, whether only tests use it)."""
        inline = [(m.group(1), m.end() - 1, self.close.get(m.end() - 1, 0)) for m in re.finditer(r"\bmod\s+(\w+)\s*\{", self.code)]
        for m in re.finditer(r"((?:#\s*\[[^\]]*\]\s*)*)(?:pub\s*(?:\([^)]*\)\s*)?)?\bmod\s+((?:r#)?\w+)\s*;", self.code):
            path = re.search(r'\bpath\s*=\s*"([^"]*)"', self.text[m.start() : m.end(1)])
            outer = [name for name, a, b in inline if a < m.start() < b]
            yield m.group(2).removeprefix("r#"), path and path.group(1), outer, self.in_tests(m.start(2))

    def functions(self):
        return _functions(self)


OPEN, CLOSE = "([{", ")]}"


def _pairs(code):
    """The position of an opening bracket -> that of its closing bracket."""
    stack, pairs = [], {}
    for m in re.finditer(r"[(\[{}\])]", code):
        if m.group() in OPEN:
            stack.append(m.start())
        elif stack:
            pairs[stack.pop()] = m.start()
    return pairs


# ---- What only tests use ----


def _split_args(s):
    args, depth, last = [], 0, 0
    for i, c in enumerate(s):
        depth += (c in OPEN) - (c in CLOSE)
        if c == "," and depth == 0:
            args.append(s[last:i])
            last = i + 1
    return [a.strip() for a in [*args, s[last:]] if a.strip()]


def only_in_tests(predicate):
    """Whether the predicate of a `cfg(...)` holds only in builds of tests."""
    p = predicate.strip()
    if p == "test":
        return True
    m = re.fullmatch(r"(all|any)\s*\((.*)\)", p, re.S)
    if not m:
        return False
    each = [only_in_tests(a) for a in _split_args(m.group(2))]
    return any(each) if m.group(1) == "all" else bool(each) and all(each)


ATTR = re.compile(r"#\s*(!?)\s*\[")
ITEM = re.compile(
    r"(?:pub\b\s*(?:\([^)]*\)\s*)?)?"
    r"(?:(?:default|unsafe|async|safe)\s+|const\s+(?=(?:unsafe\s+|async\s+|extern\b|fn\b))|extern\s*(?:\x01+\s*)?(?=fn\b|unsafe\b|\{))*"
    r"(?P<word>\w+\b|\{)"
)
TO_BRACE = {"fn", "mod", "impl", "trait", "struct", "enum", "union", "macro_rules", "{"}
TO_SEMICOLON = {"use", "static", "const", "type", "let", "extern", "return"}


def _item_end(src, i):
    """The end of what an attribute is on: an item, a statement, a field, a variant or a `match` arm."""
    code, n = src.code, len(src.code)
    m = ITEM.match(code, i)
    word = m.group("word") if m else ""
    if word == "{":
        return src.close.get(m.start("word"), n) + 1
    field = word not in TO_BRACE | TO_SEMICOLON and re.compile(r"(?:pub\b\s*(?:\([^)]*\)\s*)?)?\w+\s*:(?!:)").match(code, i)
    arm, angle = False, 0
    while i < n:
        c = code[i]
        if c in OPEN:
            i = src.close.get(i, n)
            if c == "{" and (word in TO_BRACE or arm):
                end = i + 1
                comma = re.compile(r"\s*,").match(code, end)
                return comma.end() if arm and comma else end
        elif c in CLOSE:
            return i  # the end of the brackets around it (the last field)
        elif c == ";":
            return i + 1
        elif code.startswith("=>", i):
            arm = True
            i += 1
        elif code.startswith("->", i):
            i += 1
        elif field and c in "<>":
            angle += 1 if c == "<" else -1
        elif c == "," and angle == 0 and word not in TO_BRACE | TO_SEMICOLON:
            return i + 1
        elif arm and not c.isspace():
            arm = False  # an arm without braces goes on to its `,`
        i += 1
    return n


def _test_ranges(src):
    code, out = src.code, []
    for m in ATTR.finditer(code):
        end = src.close.get(m.end() - 1)
        if end is None:
            continue
        body = code[m.end() : end].strip()
        cfg = re.fullmatch(r"cfg\s*\((.*)\)", body, re.S)
        function = re.fullmatch(r"(?:\w+\s*::\s*)*test\s*(?:\(.*\))?", body, re.S)
        src.test_functions += bool(function)
        if not (only_in_tests(cfg.group(1)) if cfg else function) or (out and m.start() < out[-1][1]):
            continue
        if m.group(1):  # `#![cfg(test)]`: the module around it, or the whole file
            around = [(a, b) for a, b in src.close.items() if a < m.start() < b]
            out.append(max(around) if around else (0, len(code)))
            continue
        i = end + 1
        while True:  # the attributes that follow
            i += len(code[i:]) - len(code[i:].lstrip())
            a = ATTR.match(code, i)
            if not a or a.end() - 1 not in src.close:
                break
            i = src.close[a.end() - 1] + 1
        out.append((m.start(), _item_end(src, i)))
    return out


# ---- Functions ----

KEYWORDS = set(
    "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return"
    " static struct super trait true type unsafe use where while".split()
)
TOKEN = re.compile(r"\x01+|r#\w+|\d[\w.]*|\w+|=>|->|::|\.\.=|&&|\|\||<<=?|>>=?|[<>=!+\-*/%&|^]=|\.\.|[^\s\w]")


class Function:
    """`lines` counts the lines of code from `fn` to `}`: no blank lines or comments, and with the functions inside it."""

    __slots__ = ("name", "line", "lines", "complexity", "maintainability", "test")

    def __init__(self, **values):
        for name, value in values.items():
            setattr(self, name, value)


def branches(code):
    """The branches of the cyclomatic complexity: if, while, for, loop, &&, || and the arms of a `match` but one. `?` is no branch."""
    n, before, header = 0, "", False
    for m in TOKEN.finditer(code):
        t = m.group()
        if t in ("&&", "||"):  # not `&&x` (a reference to a reference) or `|| x` (a closure without arguments)
            n += before in (")", "]", "}", "?") or (before not in KEYWORDS - {"true", "false"} and bool(re.match(r"[\w\x01]", before)))
        elif t == "impl":
            header = True
        elif t in ("{", ";"):
            header = False
        elif t == "for":
            n += not header and not re.compile(r"\s*<").match(code, m.end())
        elif t in ("if", "while", "loop", "=>"):
            n += 1
        elif t == "match":
            n -= 1
        before = t
    return n


def maintainability(code, complexity, lines):
    """The maintainability index from 0 to 100, by the formula of Visual Studio: Halstead volume, complexity and lines."""
    tokens = TOKEN.findall(code)
    volume = len(tokens) * math.log2(max(2, len(set(tokens))))
    raw = 171 - 5.2 * math.log(max(1, volume)) - 0.23 * complexity - 16.2 * math.log(max(1, lines))
    return max(0.0, raw * 100 / 171)


def _functions(src):
    code, found = src.code, []
    for m in re.finditer(r"\bfn\s+((?:r#)?\w+)", code):
        i, n = m.end(), len(code)
        while i < n and code[i] not in "{;":
            i = src.close.get(i, n) + 1 if code[i] in "([" else i + 1
        if i < n and code[i] == "{" and i in src.close:
            found.append((m.start(), i, src.close[i] + 1, m.group(1)))
    for start, body, end, name in found:
        own, last = [], body  # a function inside another one counts for itself
        for s, _, e, _ in found:
            if last <= s and e <= end and s > start:
                own.append(code[last:s])
                last = e
        complexity = 1 + sum(branches(part) for part in [*own, code[last:end]])
        first, final = src.line(start), src.line(end - 1)
        lines = src.kinds[first : final + 1].count("code")
        yield Function(
            name=name, line=first + 1, lines=lines, complexity=complexity,
            maintainability=maintainability(code[start:end], complexity, lines), test=src.in_tests(start),
        )
