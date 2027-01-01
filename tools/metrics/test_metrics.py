#!/usr/bin/env python3
"""Checks the counting on small sources whose answers are known, and the page. Run: python3 tools/metrics/test_metrics.py"""

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import metrics  # noqa: E402
import page  # noqa: E402
from rust_source import Source, only_in_tests  # noqa: E402


def tests_of(text):
    """The text that only tests use."""
    src = Source(text)
    return [text[a:b] for a, b in src.tests]


def functions(text):
    return {f.name: f for f in Source(text).functions()}


def unsafe_lines(text):
    return [line for line, _ in metrics.measure(("a.rs", text))[1]["unsafe"]]


class Lines(unittest.TestCase):
    def kinds(self, text):
        return Source(text).kinds

    def test_kinds_of_lines(self):
        text = "//! a\n/// b\n// c\n//// d\n\n  \nlet x = 1; // e\n/** f */\n/*! g */\n/* h */\n/**/\n/***/\n"
        want = ["doc", "doc", "comment", "comment", "blank", "blank", "code", "doc", "doc", "comment", "comment", "comment"]
        self.assertEqual(self.kinds(text), want)

    def test_nested_block_comments(self):
        self.assertEqual(self.kinds("/* a /* b */ fn c() {}\n*/ fn d() {}\n"), ["comment", "code"])
        self.assertEqual(self.kinds("/*\n\n*/\n"), ["comment", "blank", "comment"])

    def test_comment_marks_in_strings(self):
        self.assertEqual(self.kinds('let a = "/*";\n// b\nlet c = "*/ // d";\n'), ["code", "comment", "code"])
        self.assertEqual(self.kinds("let a = '\"';\n// b\nlet c = '\\'';\n// d\n"), ["code", "comment", "code", "comment"])

    def test_lines_of_strings_are_code(self):
        self.assertEqual(self.kinds('let a = "b\n\n// c\n";\n'), ["code"] * 4)
        self.assertEqual(self.kinds('let a = r#"b"\n\n"// c\n"#;\n// d\n'), ["code"] * 4 + ["comment"])
        self.assertEqual(self.kinds('let a = br##"b"#\n/*"##;\n// c\n'), ["code", "code", "comment"])

    def test_lifetimes_are_not_characters(self):
        self.assertEqual(self.kinds("fn a<'a>(b: &'a str, c: char) { 'd: loop {} }\n// '\n"), ["code", "comment"])

    def test_raw_identifiers_are_not_raw_strings(self):
        self.assertEqual(self.kinds('let r#type = "a"; // b\n// c "\nlet d = 1;\n'), ["code", "comment", "code"])

    def test_the_last_line_may_have_no_newline(self):
        self.assertEqual(self.kinds("fn a() {}\n// b"), ["code", "comment"])
        self.assertEqual(self.kinds(""), [])
        self.assertEqual(self.kinds("fn a() {}\r\n\r\n// b\r\n"), ["code", "blank", "comment"])


class Tests(unittest.TestCase):
    def test_predicates(self):
        for p in ("test", "all(test, feature = \"a\")", "any(test, all(unix, test))", "all(any(test), unix)"):
            self.assertTrue(only_in_tests(p), p)
        for p in ("not(test)", "any(test, unix)", "feature = \"test\"", "all(unix, not(test))", "any()", "testing"):
            self.assertFalse(only_in_tests(p), p)

    def test_what_the_attribute_is_on(self):
        cases = {
            "mod": "#[cfg(test)]\nmod a { fn b() {} }",
            "attributes": "#[cfg(test)]\n#[allow(dead_code)]\n/// c\npub(crate) mod a { fn b() {} }",
            "file": "#[cfg(test)]\nmod a;",
            "fn": "#[test]\nfn a() { b([1; 2], |x| { x }); }",
            "signature": "#[cfg(test)]\npub(crate) const unsafe extern \"C\" fn a(b: [u8; 3]) -> [u8; 3] { b }",
            "use": "#[cfg(test)]\nuse a::{b, c};",
            "const": "#[cfg(test)]\nconst A: B = B { c: 1 };",
            "const without a name": "#[cfg(test)]\nconst _: () = { assert!(true); };",
            "tuple": "#[cfg(test)]\nstruct A(u8, u8);",
            "impl": "#[cfg(test)]\nimpl<T: Fn(u8) -> u8> A for B<T> where T: C { fn d() {} }",
            "macro": "#[cfg(test)]\nmacro_rules! a { () => { b } }",
            "other test attributes": "#[tokio::test(flavor = \"multi_thread\")]\nasync fn a() {}",
        }
        for name, item in cases.items():
            self.assertEqual(tests_of(f"fn before() {{}}\n{item}\nfn after() {{}}\n"), [item], name)

    def test_parts_of_an_item(self):
        self.assertEqual(tests_of("struct A { b: u8, #[cfg(test)] c: Vec<(u8, B<C, D>)>, d: u8 }"), ["#[cfg(test)] c: Vec<(u8, B<C, D>)>,"])
        self.assertEqual(tests_of("struct A { b: u8, #[cfg(test)] pub(crate) c: M<u8, u8> }"), ["#[cfg(test)] pub(crate) c: M<u8, u8> "])
        self.assertEqual(tests_of("enum A { #[cfg(test)] B { c: u8 }, D }"), ["#[cfg(test)] B { c: u8 },"])
        self.assertEqual(tests_of("match a { #[cfg(test)] B(c) => { d(); } e => f, }"), ["#[cfg(test)] B(c) => { d(); }"])
        self.assertEqual(tests_of("match a { #[cfg(test)] b => c(d, e), f => g, }"), ["#[cfg(test)] b => c(d, e),"])
        self.assertEqual(tests_of("fn a() { #[cfg(test)] { b(); } c(); }"), ["#[cfg(test)] { b(); }"])
        self.assertEqual(tests_of("fn a() { #[cfg(test)] b(c); d(); }"), ["#[cfg(test)] b(c);"])
        self.assertEqual(tests_of("fn a() { #[cfg(test)] let b = C { d: 1 }; d(); }"), ["#[cfg(test)] let b = C { d: 1 };"])

    def test_inner_attributes(self):
        self.assertEqual(tests_of("#![cfg(test)]\nfn a() {}\n"), ["#![cfg(test)]\nfn a() {}\n"])
        self.assertEqual(tests_of("mod a { #![cfg(test)] fn b() {} }\nfn c() {}"), ["{ #![cfg(test)] fn b() {} "])

    def test_what_is_not_a_test(self):
        for text in ("#[cfg(not(test))]\nfn a() {}", "#[cfg_attr(test, allow(b))]\nfn a() {}", "// #[test]\nfn a() {}", 'f("#[cfg(test)]");'):
            self.assertEqual(tests_of(text), [], text)


class Unsafe(unittest.TestCase):
    def test_only_the_keyword_counts(self):
        text = '// unsafe\n/* unsafe */\nlet a = "unsafe";\nlet b = r#"unsafe"#;\n#![forbid(unsafe_code)]\nunsafe { c() }\nunsafe fn d() {}\n'
        self.assertEqual(unsafe_lines(text), [6, 7])

    def test_macros_count_as_they_are_written(self):
        self.assertEqual(unsafe_lines("macro_rules! a {\n  () => { unsafe { b() } };\n}\nc! { unsafe { d() } }\n"), [2, 4])


class Watched(unittest.TestCase):
    def count(self, name, text):
        return metrics.measure(("a.rs", text))[1][name]

    def test_what_can_panic(self):
        text = 'a.unwrap(); b.expect("c"); b\n  .expect(&d); panic!("e"); unreachable!(); todo!(); unimplemented!();\n'
        self.assertEqual(self.count("panics", text), 6)
        text = '// a.unwrap()\n"panic!()"; a.unwrap_or(b); self.expect(Token::A); assert!(c);\n#[test]\nfn d() { a.unwrap(); }\n'
        self.assertEqual(self.count("panics", text), 0)

    def test_silenced_lints(self):
        text = '#![allow(a)]\n#[expect(b, reason = "allow(")]\nfn c() {}\n#[cfg_attr(not(d), allow(e))]\nfn f() { g.expect("h") }\n'
        self.assertEqual(self.count("silenced", text), 3)
        self.assertEqual(self.count("silenced", "#[warn(a)]\n#[cfg(test)]\nmod b { #[allow(c)] fn d() {} }"), 0)

    def test_test_functions(self):
        text = "#[cfg(test)]\nmod a {\n  #[test]\n  fn b() {}\n  #[test]\n  #[ignore]\n  fn c() {}\n  fn d() {}\n}\n#[test]\nfn e() {}\n"
        self.assertEqual(self.count("test_functions", text), 3)

    def test_work_left_for_later(self):
        self.assertEqual(self.count("later", "// TODO: a\n/* FIXME */\nlet b = TODOS;\n"), 2)

    def test_dependencies(self):
        manifest = """[package]
name = "a"
[dependencies]
b = { path = "../b" }
c = "1"
e = { package = "d", version = "1" }
[target.'cfg(unix)'.dependencies]
f = "1"
[dev-dependencies]
g = "1"
"""
        lock = "".join(
            f'[[package]]\nname = "{n}"\nversion = "{v}"\n' + (f'source = "{s}"\n' if s else "")
            for n, v, s in (("a", "1.0.0", ""), ("c", "1.0.0", "r"), ("c", "2.0.0", "r"), ("d", "1.0.0", "r"))
        )
        tree = {"crates/a/Cargo.toml": manifest, "crates/b/Cargo.toml": '[package]\nname = "b"\n', "Cargo.lock": lock}
        depends, locked = metrics.dependencies(tree)
        self.assertEqual(depends, {"a": {"own": ["b"], "others": ["c", "d", "f"]}, "b": {"own": [], "others": []}})
        self.assertEqual(locked, {"c": ["1.0.0", "2.0.0"], "d": ["1.0.0"]})


class Functions(unittest.TestCase):
    def complexity(self, body):
        return functions("fn a() {" + body + "}")["a"].complexity

    def test_branches(self):
        self.assertEqual(self.complexity(""), 1)
        self.assertEqual(self.complexity("if a && b || c {} else if d {}"), 5)
        self.assertEqual(self.complexity("while a {} for b in c {} loop { break }"), 4)
        self.assertEqual(self.complexity("match a { 1 | 2 => b, 3 if c => d, _ => e }"), 4)
        self.assertEqual(self.complexity("match a { _ => match b { 1 => c, _ => d } }"), 2)
        self.assertEqual(self.complexity("a()?; b()?;"), 1)

    def test_what_looks_like_a_branch(self):
        self.assertEqual(self.complexity("let b = c.map(|| d); let e = || f; g(&&h, || i); return || j;"), 1)
        self.assertEqual(self.complexity("let b: fn(&u8) = c; let d: &dyn for<'x> Fn(&'x u8) = &e;"), 1)
        self.assertEqual(self.complexity("impl B for C {} b(1)"), 1)
        self.assertEqual(self.complexity('b("if x && y"); /* if z */'), 1)
        self.assertEqual(self.complexity("a[0] && b() && 1 == 1 && !c"), 4)

    def test_a_function_inside_another_counts_for_itself(self):
        found = functions("fn a() {\n  if x {}\n  fn b() {\n    if y && z {}\n  }\n  if w {}\n}\n")
        self.assertEqual((found["a"].complexity, found["b"].complexity), (3, 3))
        self.assertEqual((found["a"].lines, found["b"].lines), (7, 3))

    def test_lines_of_code_only(self):
        f = functions("/// a\nfn b(\n  c: u8,\n) {\n  // d\n\n  e();\n}\n")["b"]
        self.assertEqual((f.line, f.lines), (2, 5))

    def test_what_has_no_body(self):
        self.assertEqual(list(functions("trait A { fn b(c: [u8; 2]); fn d() {} } type E = fn(u8) -> u8;")), ["d"])

    def test_maintainability(self):
        # 8 tokens, all different, 1 line: (171 - 5.2 ln(8 log2 8) - 0.23) * 100 / 171
        self.assertAlmostEqual(functions("fn a() { b; }")["a"].maintainability, 90.2, places=1)
        self.assertEqual(functions("fn a() {" + "b(c, 1);\n" * 9999 + "}")["a"].maintainability, 0)


FILES = {
    "Cargo.toml": "",
    "crates/a/Cargo.toml": "",
    "crates/a/src/lib.rs": "mod b;\n#[cfg(test)]\nmod checks;\n#[cfg(test)]\nmod given { mod deep; }\n#[cfg(test)]\n#[path = \"odd/name.rs\"]\nmod c;\n",
    "crates/a/src/b.rs": "mod inner;\nfn x() {}\n",
    "crates/a/src/b/inner.rs": "fn y() {\n  unsafe {}\n}\n",
    "crates/a/src/checks.rs": "mod more;\nfn t() {}\n",
    "crates/a/src/checks/more.rs": "fn t() {}\n",
    "crates/a/src/given/deep.rs": "fn t() {}\n",
    "crates/a/src/odd/name.rs": "fn t() {}\n",
    "crates/a/src/tests/runner.rs": "fn not_a_test() {}\n",
    "crates/a/tests/all.rs": "fn t() {}\n",
    "crates/a/examples/e.rs": "fn e() {}\n",
    "crates/a/build.rs": "fn main() {}\n",
    "tools/c/Cargo.toml": "",
    "tools/c/benches/d.rs": "fn t() {}\n",
}


class Repository(unittest.TestCase):
    def test_groups(self):
        found = metrics.collect(FILES, ["crates/a/src/b"])
        crates = found["tables"][""]
        self.assertEqual({name: (r["code"], r["test"], r["example"]) for name, r in crates.items()}, {"a": (8, 13, 1), "tools/": (0, 1, 0)})
        parts = found["tables"]["crates/a"]
        self.assertEqual(parts["src/b"]["code"], 5)
        self.assertEqual(parts["src/checks"]["test"], 3)
        self.assertEqual(parts["build.rs"]["code"], 1)
        self.assertEqual(list(found["tables"]["crates/a/src/b"]), ["inner.rs"])
        self.assertEqual(sorted(f[1] for f in found["functions"]), ["main", "not_a_test", "x", "y"])
        self.assertEqual(found["unsafe"], [["crates/a/src/b/inner.rs", 2, "code"]])
        for name, row in crates.items():
            self.assertEqual(row["lines"], sum(row[k] for k in ("code", "test", "example", "doc", "comment", "blank")), name)

    def test_working_tree_commit_and_comparison(self):
        def run(*args):
            out = io.StringIO()
            out.reconfigure = lambda **_: None
            with mock.patch.object(sys, "argv", ["metrics.py", "--root", d, "--lang", "en", *args]), contextlib.redirect_stdout(out):
                metrics.main()
            return out.getvalue()

        def git(*args):
            subprocess.run(["git", "-C", d, "-c", "user.name=a", "-c", "user.email=a@example.com", *args], check=True, capture_output=True)

        with tempfile.TemporaryDirectory() as d:
            for name, text in FILES.items():
                os.makedirs(os.path.dirname(os.path.join(d, name)) or d, exist_ok=True)
                with open(os.path.join(d, name), "w", encoding="utf-8") as f:
                    f.write(text)
            git("init", "-q")
            git("add", ".")
            git("commit", "-q", "-m", "a")
            saved = os.path.join(d, "saved.json")
            first = run("--json", saved)
            self.assertEqual(first, run("--rev", "HEAD"))
            self.assertIn("no change", run("--compare", saved))
            with open(os.path.join(d, "crates/a/build.rs"), "a", encoding="utf-8") as f:
                f.write("fn long() {\n" + "    a();\n" * 160 + "}\n")
            for since in (saved, "HEAD"):
                text = run("--compare", since, "a")
                self.assertIn("+162", text)
                self.assertIn("Functions over 150 lines that grew: 1", text)

    def test_page(self):
        tags = ["v0.10.0", "yomi-core-v0.9.1", "yomi-ui-v0.9.9", "v0.9.0", "v1.0.0", "v1.0.0-rc.1", "other"]
        with mock.patch.object(metrics, "git", lambda *_: "\n".join(tags).encode()):
            self.assertEqual([v for v, _ in page.releases("")], ["0.9.0", "0.9.1", "0.10.0", "1.0.0-rc.1", "1.0.0"])
        now = metrics.collect(FILES)
        before = metrics.collect({**FILES, "crates/a/build.rs": "fn main() {\n}\n"})
        text = page.page(now, "main", "0" * 40, "2026-01-02", [("0.1.0", "2026-01-01", before)])
        self.assertNotIn("{{", text)
        self.assertEqual(text.count('<span lang="en">'), text.count('<span lang="ja">'))
        self.assertIn("-1 since 0.1.0", text)
        grown = [["a.rs", "f", 1, 160, 1, 0.0], ["a.rs", "g", 1, 155, 1, 0.0], ["a.rs", "h", 1, 170, 1, 0.0]]
        since = [["a.rs", "f", 1, 155, 1, 0.0], ["a.rs", "h", 1, 170, 1, 0.0]]
        self.assertEqual([(f[1], lines) for f, lines in page.grown(grown, since)], [("g", 0), ("f", 155)])


if __name__ == "__main__":
    unittest.main()
