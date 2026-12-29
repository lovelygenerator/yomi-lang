# yomi-text-metrics

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-text-metrics/README.ja.md)

Text measurement for the charts of Yomi (`yomi-diagram`) that does not depend on the fonts of the machine. `NotoSansJp` gives the advance widths and the pair kerning of Noto Sans JP from tables built into the crate, so a chart is laid out the same on every machine and in WebAssembly; `Estimate` measures without any font. Text is split into grapheme clusters as `yomi-std` does.

Builds with `no_std`.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. The width tables are made from Noto Sans JP, which is under the SIL Open Font License 1.1.
