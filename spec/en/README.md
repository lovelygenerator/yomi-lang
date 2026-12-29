# Yomi specification: English summaries

> Recite it, and it runs.

The Yomi specification is written in Japanese. This part gives English readers summaries of the two parts that describe what scripts can write:

| Summary | Full text (Japanese) |
| --- | --- |
| [The core language](language.md) | [`spec/language/`](../language/README.md) |
| [The script DSL](script-dsl.md) | [`spec/dsl/script/`](../dsl/script/README.md) |

Each summary follows the chapters of the full text, in the same order and with the same numbers, and links to them. A summary says what each chapter decides and shows a short example; the full text is the normative one, with the grammar (EBNF), every rule, the diagnostics and the differences from Rust. The grammar is collected in [appendix B](../language/appendix-grammar.md) (core language) and [the appendix of the script DSL](../dsl/script/appendix-grammar.md); the EBNF is the same in any language.

The other parts (host integration in `spec/host/` and the standard packages in `spec/packages/`) have no summary here. For embedding Yomi in Rust, read [the guide](../../guide/en/README.md) and the API documentation of each crate on docs.rs.
