#!/usr/bin/env python3
"""Writes the page of the code metrics: index.html and metrics.json, in English and Japanese.

  tools/metrics/page.py OUT               the last commit, and every release that has a tag
  tools/metrics/page.py OUT --root DIR    another clone

Every release is counted again from its tag each time. So the numbers of past releases cannot be lost, and they are always
counted in the same way as those of today.
"""

import argparse
import html
import json
import os
import posixpath
import re
import sys

sys.dont_write_bytecode = True
import metrics  # noqa: E402

REPOSITORY = "https://github.com/lovelygenerator/yomi-lang"
HERE = os.path.dirname(os.path.abspath(__file__))
TAG = re.compile(r"(?:yomi-core-)?v(\d+)\.(\d+)\.(\d+)(-[\w.]+)?")
TOP = 15
LIMIT = metrics.LONG[-1]


def t(en, ja):
    """A text in both languages. The style sheet shows one of them."""
    return f'<span lang="en">{en}</span><span lang="ja">{ja}</span>'


def word(key, *values):
    return t(*(metrics.WORDS[lang][key].format(*values) for lang in ("en", "ja")))


def esc(s):
    return html.escape(str(s))


def releases(root):
    """The versions and their tags, the oldest first."""
    found = []
    for tag in metrics.git(root, "tag").decode().split():
        if m := TAG.fullmatch(tag):
            number = tuple(int(n) for n in m.groups()[:3])
            found.append(((*number, m[4] is None, m[4] or ""), ".".join(m.groups()[:3]) + (m[4] or ""), tag))
    return [(version, tag) for _, version, tag in sorted(found)]


def commit(root, rev):
    return metrics.git(root, "log", "-1", "--format=%H %cs", rev).decode().split()


# ---- Parts of the page ----


def source_link(sha, path, line=None, text=None):
    end = f"#L{line}" if line else ""
    return f'<a href="{REPOSITORY}/blob/{sha}/{esc(path)}{end}">{esc(text or path)}</a>'


def table(heads, rows, last=None):
    """Names to the left, numbers to the right. `last` is the row of the sum."""
    out = ["<div class='scroll'><table><thead><tr>", *(f"<th scope='col'>{h}</th>" for h in heads), "</tr></thead><tbody>"]
    for row in [*rows, *([last] if last else [])]:
        kind = " class='sum'" if row is last else ""
        out.append(f"<tr{kind}><th scope='row'>{row[0]}</th>" + "".join(f"<td>{c}</td>" for c in row[1:]) + "</tr>")
    return "".join([*out, "</tbody></table></div>"])


PARTS = (("code", t("code", "実装")), ("test", t("tests", "テスト")), ("words", t("docs and comments", "説明とコメント")))


def parts(row):
    return {"code": row["code"], "test": row["test"], "words": row["doc"] + row["comment"]}


def bars(rows):
    """Lines of code, tests and comments as stacked bars, one row for each name."""
    most = max(sum(parts(row).values()) for _, row in rows)
    legend = "".join(f"<span><i class='{k}'></i>{name}</span>" for k, name in PARTS)
    out = [f"<p class='legend'>{legend}</p><div class='bars'>"]
    for name, row in rows:
        values = parts(row)
        tip = "".join(f"<span><i class='{k}'></i><b>{values[k]:,}</b> {label}</span>" for k, label in PARTS)
        fills = "".join(f"<i class='{k}' style='width:{values[k] * 100 / most:.2f}%'></i>" for k, _ in PARTS if values[k])
        out.append(f"<div class='bar' tabindex='0'><span class='name'>{name}</span><span class='fill'>{fills}</span>")
        out.append(f"<span class='value'>{sum(values.values()):,}</span><span class='tip' role='tooltip'>{tip}</span></div>")
    return "".join([*out, "</div>"])


def trend(title, note, points, form):
    """A small line chart: one value for each release, from zero."""
    width, height, left, right, top, bottom = 280, 120, 14, 44, 16, 22
    most = max(v for _, v in points) or 1
    xs = [left + i * (width - left - right) / max(1, len(points) - 1) for i in range(len(points))]
    ys = [top + (height - top - bottom) * (1 - v / most) for _, v in points]
    path = "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in zip(xs, ys))
    base = height - bottom
    out = [f"<figure><figcaption><b>{title}</b><small>{note}</small></figcaption><svg viewBox='0 0 {width} {height}' aria-hidden='true'>"]
    out.append(f"<path class='axis' d='M{left} {base}H{width - right}'/><path class='line' d='{path}'/>")
    for i, ((name, value), x, y) in enumerate(zip(points, xs, ys)):
        end = i == len(points) - 1
        out.append(f"<g class='dot'><title>{esc(name)}: {form(value)}</title><circle class='hit' cx='{x:.1f}' cy='{y:.1f}' r='14'/>")
        out.append(f"<circle cx='{x:.1f}' cy='{y:.1f}' r='4'/></g>")
        if end or i == 0:
            out.append(f"<text x='{x:.1f}' y='{height - 6}' text-anchor='{'middle' if i else 'start'}'>{esc(name)}</text>")
            place = (x + 9, y + 4, "start") if end else (x, y - 9, "start")
            out.append(f"<text class='now' x='{place[0]:.1f}' y='{place[1]:.1f}' text-anchor='{place[2]}'>{form(value)}</text>")
    return "".join([*out, "</svg></figure>"])


def changed(now, before, version, form="{:+,}"):
    if before is None:
        return ""
    amount = form.format(now - before) if now != before else None
    return t(f"{amount or 'no change'} since {version}", f"{version} から{' ' + amount if amount else '変わりなし'}")


def folded(title, body):
    return f"<details><summary>{title}</summary>{body}</details>"


def line_row(row):
    return [f"{row[k]:,}" for k in metrics.LINE_COLUMNS]


def function_row(row):
    counts, means = metrics.function_cells(row)
    return [*(f"{n:,}" for n in counts), *((f"{n:.1f}" for n in means) if row["functions"] else ("", "", ""))]


def watch_row(row):
    return [f"{row[k]:,}" for k in metrics.WATCH_COLUMNS]


def tables(rows):
    """The three tables of a place: lines, what to watch, functions."""
    names = metrics.order(rows)
    whole = metrics.total(rows)
    total = word("total")
    functions = [n for n in names if rows[n]["functions"]]
    lengths = [word("longer", n) for n in metrics.LONG] + [word("complexity", n) for n in metrics.COMPLEX]
    heads = [word("functions"), *lengths, *(word("maintainability", n) for n in metrics.POOR)]
    heads += [word(k) for k in ("mean_lines", "mean_complexity", "mean_maintainability")]
    depends = [k for k in metrics.DEPENDS if any(k in r for r in rows.values())]
    line_heads = [word("name"), *(word(k) for k in metrics.LINE_COLUMNS)]
    out = [table(line_heads, [[esc(n), *line_row(rows[n])] for n in names], [total, *line_row(whole)])]
    out.append(
        table(
            [word("watch"), *(word(k) for k in [*metrics.WATCH_COLUMNS, *depends])],
            [[esc(n), *watch_row(rows[n]), *(rows[n].get(k, "") for k in depends)] for n in names],
            [total, *watch_row(whole), *("" for _ in depends)],
        )
    )
    if functions:
        body = [[esc(n), *function_row(rows[n])] for n in functions]
        out.append(table([word("function_of"), *heads], body, [total, *function_row(whole)]))
    return "".join(out)


def function_name(sha, path, name, line):
    return f"<code>{esc(name)}</code><br><small>{source_link(sha, path, line)}</small>"


def function_table(sha, functions):
    rows = [[function_name(sha, *f[:3]), f"{f[3]:,}", f[4], f"{f[5]:.0f}"] for f in functions]
    return table([word("function"), word("line_count"), word("score"), word("index")], rows)


def grown(now, before):
    """The functions over the limit that became longer or are new: (function, its lines before)."""
    lengths = {}
    for path, name, _, lines, *_ in before:
        lengths[path, name] = max(lines, lengths.get((path, name), 0))
    found = [(f, lengths.get((f[0], f[1]), 0)) for f in now if f[3] > LIMIT]
    return sorted((x for x in found if x[0][3] > x[1]), key=lambda x: x[1] - x[0][3])


# ---- The page ----


def dates_of(history):
    return {version: date for version, date, _ in history}


def unsafe_in_crates(found):
    return sum(path.startswith("crates/") for path, _, _ in found["unsafe"])


def page(now, name, sha, date, history):
    """`history` has (version, date, numbers) for each release, the oldest first. The last can be the commit of `now`."""
    whole = metrics.total(now["tables"][""])
    past = [(v, n) for v, d, n in history if v != name]
    version, before = past[-1] if past else (None, None)
    old = before and metrics.total(before["tables"][""])
    crates = metrics.with_dependencies(now)
    points = [(v, metrics.total(n["tables"][""])) for v, _, n in history]
    if name not in dates_of(history):
        points.append((name, whole))
    dates = {**dates_of(history), name: date}
    duplicated = {n: v for n, v in now["locked"].items() if len(v) > 1}

    def share(row):
        return row[f"longer_{LIMIT}"] * 100 / max(1, row["functions"])

    most = metrics.COMPLEX[-1]
    tests = f"{whole['test'] / max(1, whole['code']):.2f}"
    functions, calls, rate = f"{whole['functions']:,}", f"{whole['test_functions']:,}", f"{share(whole):.1f}%"

    def figure(name, note, value, was):
        change = changed(value, was, version)
        return f"<div class='figure'><dt>{name}</dt><dd class='big'>{value:,}</dd><dd class='change'>{change}</dd><dd class='note'>{note}</dd></div>"

    def of(key):
        return whole[key], old and old[key]

    figures = [
        figure(
            t("lines of code", "実装の行数"),
            t("Without tests, examples, comments and blank lines.", "テスト・例・コメント・空行を除いた行です。"),
            *of("code"),
        ),
        figure(
            t("lines of tests", "テストの行数"),
            t(
                f"{tests} for each line of code, in {calls} test functions.",
                f"実装 1 行あたり {tests} 行です。テスト関数は {calls} 個です。",
            ),
            *of("test"),
        ),
        figure(
            t("<code>unsafe</code> in the crates", "クレートの中の <code>unsafe</code>"),
            t("Places where the compiler cannot check memory safety.", "メモリの安全をコンパイラが確かめられない所です。"),
            unsafe_in_crates(now),
            before and unsafe_in_crates(before),
        ),
        figure(
            t(f"functions over {LIMIT} lines", f"{LIMIT} 行を超える関数"),
            t(
                f"{rate} of {functions} functions. Long ones are harder to read and to change.",
                f"関数 {functions} 個の {rate} です。長いほど、読むのも直すのも難しくなります。",
            ),
            *of(f"longer_{LIMIT}"),
        ),
        figure(
            t(f"functions with a complexity over {most}", f"複雑度が {most} を超える関数"),
            t("Complexity is the number of branches, and one.", "複雑度は、分岐の数に 1 を足したものです。"),
            *of(f"complexity_{most}"),
        ),
        figure(
            t("calls that can panic", "panic しうる呼び出し"),
            t("Places where the code stops if what it takes for granted is wrong.", "前提が崩れたときに、そこで止まる所です。"),
            *of("panics"),
        ),
    ]

    def series(pick):
        return [(v, pick(r)) for v, r in points]

    charts = [
        trend(
            t(f"Functions over {LIMIT} lines", f"{LIMIT} 行を超える関数"),
            t("share of all functions", "関数全体に占める割合"),
            series(share),
            "{:.1f}%".format,
        ),
        trend(
            t("Mean complexity", "平均の複雑度"),
            t("of a function", "関数 1 つあたり"),
            series(lambda r: r["complexity"] / max(1, r["functions"])),
            "{:.1f}".format,
        ),
        trend(
            t("Calls that can panic", "panic しうる呼び出し"),
            t("for 1,000 lines of code", "実装 1,000 行あたり"),
            series(lambda r: r["panics"] * 1000 / max(1, r["code"])),
            "{:.1f}".format,
        ),
        trend(
            t("Lines of tests", "テストの行数"),
            t("for each line of code", "実装 1 行あたり"),
            series(lambda r: r["test"] / max(1, r["code"])),
            "{:.2f}".format,
        ),
    ]
    plain, high = ["code", "test", "test_functions", "unsafe", "panics", "silenced", "functions"], metrics.COMPLEX[1]
    keys = [*plain, f"longer_{LIMIT}", f"complexity_{high}"]
    heads = [t("release", "版"), t("date", "日付"), *(word(k) for k in plain), word("longer", LIMIT), word("complexity", high)]
    heads += [word("mean_complexity"), word("mean_maintainability")]
    by_release = []
    for version_, row in reversed(points):
        _, complexity, score = metrics.function_cells(row)[1]
        by_release.append([esc(version_), dates[version_], *(f"{row[k]:,}" for k in keys), f"{complexity:.1f}", f"{score:.1f}"])

    inside = []
    for crate in metrics.order(now["tables"][""]):
        place = "crates/" + crate
        if place not in now["tables"]:
            continue
        deeper = [p for p in now["tables"] if p.startswith(place + "/")]
        inner = [folded(f"<code>{esc(posixpath.relpath(p, place))}</code>", tables(now["tables"][p])) for p in deeper]
        size = f"{now['tables'][''][crate]['code']:,}"
        title = f"<code>{esc(crate)}</code> <small>{t(f'{size} lines of code', f'実装 {size} 行')}</small>"
        inside.append(folded(title, tables(now["tables"][place]) + "".join(inner)))

    lists = [
        (word("longest"), function_table(sha, metrics.longest(now["functions"], TOP))),
        (word("most_complex"), function_table(sha, metrics.most_complex(now["functions"], TOP))),
    ]
    rows = [[f"<small>{source_link(sha, p)}</small>", f"{n:,}"] for p, n in metrics.largest(now["files"], TOP)]
    lists.append((word("largest"), table([word("place"), word("code")], rows)))
    if before:
        more = grown(now["functions"], before["functions"])
        rows = [[function_name(sha, *f[:3]), lines or t("new", "新規"), f[3]] for f, lines in more[:TOP]]
        title = t(f"Functions over {LIMIT} lines that grew since {version}", f"{version} から伸びた、{LIMIT} 行を超える関数")
        count = f"<p>{t(f'{len(more)} functions.', f'{len(more)} 個です。')}</p>"
        lists.append((title, count + (table([word("function"), esc(version), esc(name)], rows) if rows else "")))
    if now["unsafe"]:
        rows = [f"<li><small>{source_link(sha, p, line, f'{p}:{line}')}</small></li>" for p, line, _ in now["unsafe"]]
        lists.append((t("Where <code>unsafe</code> is", "<code>unsafe</code> のある所"), f"<ul>{''.join(rows)}</ul>"))
    if duplicated:
        rows = [[f"<code>{esc(n)}</code>", esc(", ".join(v))] for n, v in duplicated.items()]
        lists.append((t("Dependencies in more than one version", "複数の版が入っている依存"), table([t("crate", "クレート"), t("versions", "版")], rows)))

    outside, twice = len(now["locked"]), len(duplicated)
    values = {
        "NAME": esc(name), "SHA": sha, "SHORT": sha[:7], "DATE": date, "REPOSITORY": REPOSITORY,
        "FIGURES": "".join(figures),
        "RELEASE_BARS": bars([(esc(v), r) for v, r in reversed(points)]),
        "CHARTS": "".join(charts),
        "RELEASES": table(heads, by_release),
        "CRATE_BARS": bars([(esc(n), crates[n]) for n in metrics.order(crates)]),
        "CRATES": tables(crates),
        "INSIDE": "".join(inside),
        "LOCKED": t(
            f"<code>Cargo.lock</code> has {outside} crates from outside, {twice} of them in more than one version.",
            f"<code>Cargo.lock</code> にある外のクレートは {outside} 個です。そのうち {twice} 個は、複数の版が入っています。",
        ),
        "LISTS": "".join(f"<section><h3>{title}</h3>{body}</section>" for title, body in lists),
    }
    with open(os.path.join(HERE, "page.html"), encoding="utf-8") as f:
        return re.sub(r"\{\{(\w+)\}\}", lambda m: values[m[1]], f.read())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out", metavar="OUT", help="the directory to write to")
    ap.add_argument("--root", default=metrics.ROOT, metavar="DIR", help="the clone to count (this one by default)")
    args = ap.parse_args()
    sha, date = commit(args.root, "HEAD")
    now, name, history = None, "main", []
    for version, tag in releases(args.root):
        at, day = commit(args.root, tag)
        found = metrics.collect(metrics.read_tree(args.root, tag))
        history.append((version, day, found))
        if at == sha:
            now, name = found, version
    now = now or metrics.collect(metrics.read_tree(args.root, "HEAD"))
    text = page(now, name, sha, date, history)
    data = {"commit": sha, "date": date, "version": name, **now}
    data["releases"] = [{"version": v, "date": d, "tables": n["tables"]} for v, d, n in history]
    os.makedirs(args.out, exist_ok=True)
    for file, contents in (("metrics.json", json.dumps(data, separators=(",", ":"))), ("index.html", text)):
        with open(os.path.join(args.out, file), "w", encoding="utf-8", newline="\n") as f:
            f.write(contents)


if __name__ == "__main__":
    main()
