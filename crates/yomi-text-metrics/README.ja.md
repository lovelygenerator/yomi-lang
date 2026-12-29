# yomi-text-metrics

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-text-metrics/README.md) | 日本語

Yomi の図（`yomi-diagram`）のための、マシンのフォントによらない文字の幅の測り方です。`NotoSansJp` は、クレートに入れた表から、Noto Sans JP の送り幅と組の詰め（カーニング）を返すので、どのマシンでも WebAssembly でも同じ配置になります。`Estimate` はフォントなしで測ります。文字は、`yomi-std` と同じく書記素クラスタに分けて測ります。

`no_std` でビルドできます。

## ライセンス

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。幅の表は Noto Sans JP（SIL Open Font License 1.1）から作っています。
