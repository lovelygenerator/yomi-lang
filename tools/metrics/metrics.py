#!/usr/bin/env python3
"""What the code is made of, by crate or by directory: lines (code, tests, comments), the length and complexity of functions,
and what to watch for the quality (`unsafe`, calls that can panic, silenced lints, dependencies).

  tools/metrics/metrics.py                        by crate
  tools/metrics/metrics.py yomi-core              inside a crate, by directory
  tools/metrics/metrics.py yomi-core/src/compile  one level deeper (several places can be given)
  tools/metrics/metrics.py --top 20               more of the longest and most complex functions (10 by default, 0 for none)
  tools/metrics/metrics.py --rev yomi-core-v0.5.1 a commit instead of the working tree
  tools/metrics/metrics.py --compare HEAD~20      what changed since a commit, or since a file that `--json` wrote
  tools/metrics/metrics.py --json out.json        every table and every function, for programs

Needs Python 3.11 or later and Git, nothing else. Only tracked and new `.rs` files count, not what Git ignores.

How it counts (an approximation from the tokens, without a syntax tree; macros are not expanded):

- A line with any code is a line of code, even with a comment on it. The lines of a string are code.
- Tests are the files under `tests/` and `benches/` of a package, what `#[cfg(test)]` or `#[test]` is on, and the files of a
  `#[cfg(test)]` module.
- `unsafe` counts the keyword, not the word in a comment or a string.
- What can panic are the calls of `unwrap()` and `expect("...")` and the macros `panic!`, `unreachable!`, `todo!` and
  `unimplemented!`, outside tests and examples. Assertions, indexes and arithmetic are not counted.
- Silenced lints are the `allow` and `expect` attributes outside tests and examples.
- Test functions are those with a test attribute. One of them can run many cases; the tests in doc comments are not counted.
- Dependencies are those in the `[dependencies]` of a crate, with the optional ones and those of some targets only.
- Functions are those outside tests and examples.
- Lines of a function are its lines of code. Complexity is 1 and the branches: if, while, for, loop, &&, || and the arms of a
  `match` but one (`?` is no branch). Maintainability is the 0 to 100 index of Visual Studio; long functions reach 0 whatever
  they hold, so read it as a trend, not as a grade.

The tests are in test_metrics.py. Increase METHOD when a change here changes the numbers of the same code.
"""

import argparse
import collections
import io
import json
import locale
import multiprocessing as mp
import os
import posixpath
import re
import subprocess
import sys
import tarfile
import tomllib
import unicodedata

sys.dont_write_bytecode = True
from rust_source import Source  # noqa: E402

METHOD = 1
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LONG, COMPLEX, POOR = (50, 100, 150), (10, 20, 50), (20, 10)
# A directory with more lines than this also gets a table of its own
BIG = 20_000


# ---- Reading ----


def git(root, *args):
    return subprocess.run(["git", "-C", root, *args], capture_output=True, check=True).stdout


def wanted(path):
    return path.endswith(".rs") or posixpath.basename(path) in ("Cargo.toml", "Cargo.lock")


def read_tree(root, rev=None):
    """The `.rs` files and those of Cargo: path -> contents."""
    if rev:
        with tarfile.open(fileobj=io.BytesIO(git(root, "archive", "--format=tar", rev))) as tar:
            return {m.name: tar.extractfile(m).read().decode() for m in tar if m.isfile() and wanted(m.name)}
    files = {}
    for name in git(root, "ls-files", "-coz", "--exclude-standard").decode().split("\0"):
        path = os.path.join(root, name)
        if name and wanted(name) and os.path.isfile(path):
            with open(path, encoding="utf-8", newline="") as f:
                files[name] = f.read()
    return files


PANIC = re.compile(r"\.\s*unwrap\s*\(\s*\)|\.\s*expect\s*\(\s*\x01|\b(?:panic|unreachable|todo|unimplemented)\s*!")
SILENCED = re.compile(r"#\s*!?\s*\[[^\]]*\b(?:allow|expect)\s*\(")
LATER = re.compile(r"\b(?:TODO|FIXME|XXX)\b")
FUNCTION_COLUMNS = ["path", "name", "line", "lines", "complexity", "maintainability"]


def measure(item):
    """The numbers of one file. Whether it is a file of tests is known only after every file is read."""
    path, text = item
    src = Source(text)
    lines = collections.Counter()
    for n, kind in enumerate(src.kinds):
        end = src.starts[n + 1] if n + 1 < len(src.starts) else len(text)
        tests = kind == "code" and any(a < end and src.starts[n] < b for a, b in src.tests)
        lines["test" if tests else kind] += 1
    return path, {
        "lines": dict(lines),
        "unsafe": [(src.line(m.start()) + 1, src.in_tests(m.start())) for m in re.finditer(r"(?<!r#)\bunsafe\b", src.code)],
        "functions": [(f.name, f.line, f.lines, f.complexity, round(f.maintainability, 2), f.test) for f in src.functions()],
        "modules": list(src.modules()),
        "panics": sum(not src.in_tests(m.start()) for m in PANIC.finditer(src.code)),
        "silenced": sum(not src.in_tests(m.start()) for m in SILENCED.finditer(src.code)),
        "later": len(LATER.findall(text)),
        "test_functions": src.test_functions,
    }


# ---- Sorting into groups ----


def package_of(path, packages):
    d = posixpath.dirname(path)
    while d and d not in packages:
        d = posixpath.dirname(d)
    return d


def roles(files, packages):
    """Path -> "code", "test" or "example". Under `src/`, tests are the files of a `#[cfg(test)]` module and those below it."""
    role, children = {}, collections.defaultdict(list)
    for path, f in files.items():
        part = posixpath.relpath(path, package_of(path, packages) or ".").split("/")[0]
        role[path] = "test" if part in ("tests", "benches") else "example" if part == "examples" else "code"
        folder, name = posixpath.split(path)
        inside = folder if name in ("lib.rs", "main.rs", "mod.rs") else path[:-3]
        for module, given, outer, test in f["modules"]:
            if given:
                found = [posixpath.join(inside if outer else folder, *outer, given)]
            else:
                found = [posixpath.join(inside, *outer, module) + end for end in (".rs", "/mod.rs")]
            children[path] += [(posixpath.normpath(child), test) for child in found]
    todo = [child for path in files for child, test in children[path] if test]
    while todo:
        path = todo.pop()
        if role.get(path) == "code":
            role[path] = "test"
            todo += [child for child, _ in children[path]]
    return role


def crate_of(path):
    """The crate for what is under `crates/`, and the top directory for the rest."""
    first, _, rest = path.partition("/")
    return rest.split("/")[0] if first == "crates" else first + "/"


def below(path, place, folders):
    """The next part of a path after `place` (the next two after a `src` or `tests`). `x.rs` and `x/` are one."""
    parts = posixpath.relpath(path, place).split("/")
    name = "/".join(parts[: 2 if parts[0] in ("src", "tests") else 1])
    return name[:-3] if name.endswith(".rs") and f"{place}/{name[:-3]}" in folders else name


COLUMNS = ["lines", "code", "test", "example", "doc", "comment", "blank", "unsafe", "panics", "silenced", "later", "test_functions"]
COLUMNS += ["functions", "function_lines"]
COLUMNS += [f"longer_{n}" for n in LONG] + ["complexity"] + [f"complexity_{n}" for n in COMPLEX]
COLUMNS += ["maintainability"] + [f"maintainability_{n}" for n in POOR]


def empty():
    return dict.fromkeys(COLUMNS, 0)


def add(row, file, role):
    for kind, n in file["lines"].items():
        row[role if kind == "code" else kind] += n
        row["lines"] += n
    row["unsafe"] += len(file["unsafe"])
    row["later"] += file["later"]
    row["test_functions"] += file["test_functions"]
    if role == "code":
        row["panics"] += file["panics"]
        row["silenced"] += file["silenced"]
    for _, _, lines, complexity, score, test in file["functions"]:
        if test or role != "code":
            continue
        row["functions"] += 1
        row["function_lines"] += lines
        row["complexity"] += complexity
        row["maintainability"] += score
        for n in LONG:
            row[f"longer_{n}"] += lines > n
        for n in COMPLEX:
            row[f"complexity_{n}"] += complexity > n
        for n in POOR:
            row[f"maintainability_{n}"] += score < n


def total(table):
    return {k: sum(row.get(k, 0) for row in table.values()) for k in dict.fromkeys(k for row in [empty(), *table.values()] for k in row)}


def collect(tree, places=()):
    """Every table ("" is the one by crate, the others are by place), and the functions and the `unsafe` outside tests.

    The sums of complexity, maintainability and function lines are kept as sums: divide them by the number of functions.
    """
    packages = {posixpath.dirname(p) for p in tree if posixpath.basename(p) == "Cargo.toml"}
    sources = sorted(((p, t) for p, t in tree.items() if p.endswith(".rs")), key=lambda x: -len(x[1]))
    with mp.Pool() as pool:
        files = dict(pool.imap_unordered(measure, sources, chunksize=4))
    role = roles(files, packages)
    folders, size = set(), collections.Counter()
    for path, f in files.items():
        d = posixpath.dirname(path)
        while d:
            folders.add(d)
            size[d] += sum(f["lines"].values())
            d = posixpath.dirname(d)
    big = {d for d in folders if size[d] > BIG and re.fullmatch(r"crates/[^/]+/src/.+", d)}
    crates = {d for d in folders if re.fullmatch(r"crates/[^/]+", d)}
    tables = {place: collections.defaultdict(empty) for place in ["", *sorted({*places, *crates, *big})]}
    functions, unsafe, sizes = [], [], []
    for path in sorted(files):
        f = files[path]
        add(tables[""][crate_of(path)], f, role[path])
        for place in tables:
            if place and path.startswith(place + "/"):
                add(tables[place][below(path, place, folders)], f, role[path])
        code = f["lines"].get("code", 0)
        sizes += [[path, code]] if role[path] == "code" and code else []
        functions += [[path, *x[:-1]] for x in f["functions"] if role[path] == "code" and not x[-1]]
        unsafe += [[path, line, "test" if test else role[path]] for line, test in f["unsafe"]]
    depends, locked = dependencies(tree)
    return {
        "method": METHOD,
        "tables": {place: dict(table) for place, table in tables.items()},
        "function_columns": FUNCTION_COLUMNS,
        "functions": functions,
        "files": sizes,
        "unsafe": unsafe,
        "dependencies": depends,
        "locked": locked,
    }


def dependencies(tree):
    """Crate -> what it depends on: crates of this repository and others. And the versions in `Cargo.lock`."""
    manifests = {p: tomllib.loads(t) for p, t in tree.items() if re.fullmatch(r"crates/[^/]+/Cargo\.toml", p)}
    own = {m["package"]["name"] for m in manifests.values() if "package" in m}
    found = {}
    for path, m in sorted(manifests.items()):
        names = set()
        for part in [m, *m.get("target", {}).values()]:
            names |= {d.get("package", k) if isinstance(d, dict) else k for k, d in part.get("dependencies", {}).items()}
        found[path.split("/")[1]] = {"own": sorted(names & own), "others": sorted(names - own)}
    locked = collections.defaultdict(set)
    for package in tomllib.loads(tree.get("Cargo.lock", "")).get("package", []):
        if "source" in package:
            locked[package["name"]].add(package["version"])
    return found, {name: sorted(versions) for name, versions in sorted(locked.items())}


def order(table):
    """The names of the rows: those with the most code first."""
    return sorted(table, key=lambda name: (-table[name]["code"], -table[name]["lines"], name))


def longest(functions, count):
    return sorted(functions, key=lambda f: (-f[3], f[0], f[2]))[:count]


def largest(files, count):
    return sorted(files, key=lambda f: (-f[1], f[0]))[:count]


def most_complex(functions, count):
    return sorted(functions, key=lambda f: (-f[4], f[0], f[2]))[:count]


# ---- Writing ----

WORDS = {
    "en": {
        "lines": "all lines", "code": "code", "test": "tests", "example": "examples", "doc": "docs", "comment": "comments",
        "blank": "blank", "unsafe": "unsafe", "panics": "can panic", "silenced": "silenced lints", "later": "TODO",
        "test_functions": "test functions", "own": "own crates", "others": "other crates", "watch": "to watch in",
        "largest": "Largest files", "functions": "functions", "longer": "over {} lines", "complexity": "complexity over {}",
        "maintainability": "maintainability under {}", "mean_lines": "mean lines", "mean_complexity": "mean complexity",
        "mean_maintainability": "mean maintainability", "total": "total", "name": "lines of", "function_of": "functions of",
        "place": "place", "function": "function", "line_count": "lines", "score": "complexity", "index": "maintainability",
        "by_crate": "By crate", "longest": "Longest functions", "most_complex": "Most complex functions",
        "since": "{} (since {})", "same": "no change", "before": "before", "now": "now", "none": "none",
        "grown": "Functions over {} lines that grew: {}",
    },
    "ja": {
        "lines": "全体", "code": "実装", "test": "テスト", "example": "例", "doc": "説明", "comment": "コメント",
        "blank": "空行", "unsafe": "unsafe", "panics": "panicしうる所", "silenced": "lintの例外", "later": "TODO",
        "test_functions": "テスト関数", "own": "自分のクレートへの依存", "others": "外のクレートへの依存", "watch": "気をつける所",
        "largest": "大きいファイル", "functions": "関数", "longer": "{}行超", "complexity": "複雑度{}超",
        "maintainability": "保守性{}未満", "mean_lines": "平均行数", "mean_complexity": "平均複雑度",
        "mean_maintainability": "平均保守性", "total": "合計", "name": "行数", "function_of": "実装の関数",
        "place": "場所", "function": "関数", "line_count": "行", "score": "複雑度", "index": "保守性",
        "by_crate": "クレート別", "longest": "長い関数", "most_complex": "複雑な関数",
        "since": "{}（{} からの増減）", "same": "変わりなし", "before": "前", "now": "今", "none": "なし",
        "grown": "{} 行を超える関数で、伸びたもの：{} 個",
    },
}
LINE_COLUMNS = ["lines", "code", "test", "example", "doc", "comment", "blank"]
WATCH_COLUMNS = ["unsafe", "panics", "silenced", "later", "test_functions"]
DEPENDS = ["own", "others"]


def function_heads(w):
    heads = [w["functions"], *(w["longer"].format(n) for n in LONG), *(w["complexity"].format(n) for n in COMPLEX)]
    heads += [w["maintainability"].format(n) for n in POOR]
    return heads, [w["mean_lines"], w["mean_complexity"], w["mean_maintainability"]]


def function_cells(row):
    n = max(1, row["functions"])
    counts = [row["functions"], *(row[f"longer_{k}"] for k in LONG), *(row[f"complexity_{k}"] for k in COMPLEX)]
    counts += [row[f"maintainability_{k}"] for k in POOR]
    return counts, [row["function_lines"] / n, row["complexity"] / n, row["maintainability"] / n]


def width(s):
    return sum(2 if unicodedata.east_asian_width(c) in "WF" else 1 for c in s)


def grid(rows):
    """Prints a table: names to the left, numbers to the right."""
    sizes = [max(width(row[i]) for row in rows) for i in range(len(rows[0]))]
    for name, *cells in rows:
        cells = [" " * (size - width(cell)) + cell for cell, size in zip(cells, sizes[1:])]
        print("  ".join([name + " " * (sizes[0] - width(name)), *cells]).rstrip())


def with_dependencies(found):
    """The table by crate, with the numbers of dependencies as columns."""
    depends = found["dependencies"]
    return {n: {**row, **({k: len(depends[n][k]) for k in DEPENDS} if n in depends else {})} for n, row in found["tables"][""].items()}


def show(table, old, w):
    names = [*order(table), w["total"]]
    table = {**table, w["total"]: total(table)}
    if old is not None:
        names[-1:-1] = [n for n in order(old) if n not in table]
        old = {**old, w["total"]: total(old)}
        names = [n for n in names if table.get(n) != old.get(n)]
        if not names:
            print(w["same"])
            return

    def cells(name, pick, form):
        now = pick(table.get(name) or empty())
        if old is None:
            return [format(n, form) for n in now]
        changes = [n - b for n, b in zip(now, pick(old.get(name) or empty()))]
        return [format(n, "+" + form) if n else "." for n in changes]

    grid([[w["name"], *(w[k] for k in LINE_COLUMNS)], *([n, *cells(n, lambda r: [r[k] for k in LINE_COLUMNS], ",")] for n in names)])
    print()
    watched = WATCH_COLUMNS + [k for k in DEPENDS if any(k in row for row in table.values())]
    grid([[w["watch"], *(w[k] for k in watched)], *([n, *cells(n, lambda r: [r.get(k, 0) for k in watched], ",")] for n in names)])
    print()
    counts, means = function_heads(w)
    rows = [n for n in names if (table.get(n) or empty())["functions"] or (old or {}).get(n, empty())["functions"]]
    parts = ((lambda r: function_cells(r)[0], ","), (lambda r: function_cells(r)[1], ".1f"))
    grid([[w["function_of"], *counts, *means], *([n, *(c for pick, form in parts for c in cells(n, pick, form))] for n in rows)])


def show_functions(title, functions, w):
    print(f"\n{title}")
    heads = [w["place"], w["function"], w["line_count"], w["score"], w["index"]]
    grid([heads, *([f"{path}:{line}", name, str(n), str(c), f"{m:.0f}"] for path, name, line, n, c, m in functions)])


def show_growth(now, before, count, w):
    """The functions over the largest limit that became longer, or are new there."""

    def lengths(functions):
        out = {}
        for path, name, _, lines, *_ in functions:
            out[path, name] = max(lines, out.get((path, name), 0))
        return out

    now, before = lengths(now), lengths(before)
    grown = [(before.get(k, 0), n, *k) for k, n in now.items() if n > LONG[-1] and n > before.get(k, 0)]
    print("\n" + w["grown"].format(LONG[-1], len(grown)))
    if grown and count:
        rows = sorted(grown, key=lambda x: x[0] - x[1])[:count]
        grid([[w["place"], w["function"], w["before"], w["now"]], *([p, name, str(a) if a else w["none"], str(b)] for a, b, p, name in rows)])


def default_language():
    names = [os.environ.get(k) for k in ("LC_ALL", "LC_MESSAGES", "LANG")]
    name = next((n for n in names if n), None) or locale.getlocale()[0] or ""
    return "ja" if name.lower().startswith("ja") else "en"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("places", nargs="*", metavar="PLACE", help="a crate, or a directory in it")
    ap.add_argument("--root", default=ROOT, metavar="DIR", help="the repository to count (this one by default)")
    ap.add_argument("--rev", metavar="COMMIT", help="count a commit instead of the working tree")
    ap.add_argument("--compare", metavar="COMMIT|FILE", help="show what changed since then")
    ap.add_argument("--top", type=int, default=10, metavar="N", help="how many functions to list")
    ap.add_argument("--json", metavar="FILE", help="write every number to a file")
    ap.add_argument("--lang", choices=sorted(WORDS), default=default_language(), help="the language of the tables (from the locale)")
    args = ap.parse_args()
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8")  # a Windows console may use another encoding
    w = WORDS[args.lang]
    try:
        tree = read_tree(args.root, args.rev)
        places = []
        for place in args.places:
            place = place.replace("\\", "/").strip("/")
            found = next((p for p in (place, "crates/" + place) if any(f.startswith(p + "/") for f in tree)), None)
            if not found:
                ap.error(f"no Rust files in {place}")
            places.append(found)
        now, old = collect(tree, places), None
        if args.compare and os.path.isfile(args.compare):
            with open(args.compare, encoding="utf-8") as f:
                old = json.load(f)
            if old["method"] != METHOD:
                ap.error(f"{args.compare} was counted in another way (method {old['method']}, now {METHOD}): compare with a commit")
            if missing := [p for p in places if p not in old["tables"]]:
                ap.error(f"{args.compare} has no table of {', '.join(missing)}: compare with a commit")
        elif args.compare:
            old = collect(read_tree(args.root, args.compare), places)
    except subprocess.CalledProcessError as e:
        ap.error(e.stderr.decode(errors="replace").strip())
    if args.json:
        with open(args.json, "w", encoding="utf-8", newline="\n") as f:
            json.dump(now, f, ensure_ascii=False, separators=(",", ":"))
    for i, place in enumerate(places or [""]):
        title = place or w["by_crate"]
        print(("\n" if i else "") + "■ " + (w["since"].format(title, args.compare) if old else title))
        if place:
            show(now["tables"][place], old and old["tables"].get(place, {}), w)
        else:
            show(with_dependencies(now), old and with_dependencies(old), w)

    def inside(rows):
        return [x for x in rows if not places or x[0].startswith(tuple(p + "/" for p in places))]

    if old:
        show_growth(inside(now["functions"]), inside(old["functions"]), args.top, w)
    elif args.top:
        print("\n" + w["largest"])
        grid([[w["place"], w["code"]], *([path, f"{n:,}"] for path, n in largest(inside(now["files"]), args.top))])
        show_functions(w["longest"], longest(inside(now["functions"]), args.top), w)
        show_functions(w["most_complex"], most_complex(inside(now["functions"]), args.top), w)
    if unsafe := inside(now["unsafe"]):
        print("\nunsafe")
        for path, line, role in unsafe:
            print(f"{path}:{line}" + ("" if role == "code" else f" ({w[role]})"))


if __name__ == "__main__":
    main()
