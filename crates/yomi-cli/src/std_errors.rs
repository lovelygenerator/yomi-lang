//! Tests of the texts of command errors (`VmErrorKind::CommandFailed { code, args }`) as the CLI shows them
//! (`yomi_core::messages` with the texts of the built-in packages added; each crate checks that every code has text).

#[cfg(test)]
mod tests {
    use lingokit::Localizer;
    use yomi_core::{DiagArg, VmErrorKind};

    fn message(loc: &Localizer, code: &str, args: &[(&'static str, DiagArg)]) -> String {
        crate::diag::vm_kind_message(
            loc,
            &VmErrorKind::CommandFailed {
                code: code.to_string(),
                args: args.to_vec(),
            },
        )
    }

    #[test]
    fn unknown_codes_print_code_and_args_as_is() {
        let args = [("a", DiagArg::Int(1)), ("b", DiagArg::Str("x y".into()))];
        for lang in ["en", "ja"] {
            let loc = Localizer::only(&crate::LOCALES, lang);
            assert_eq!(
                message(&loc, "host.unknown", &args),
                "host.unknown (a=1, b=x y)"
            );
            assert_eq!(message(&loc, "host::plain", &[]), "host::plain");
        }
    }

    #[test]
    fn ja_text_fills_arguments_into_previous_text() {
        let loc = Localizer::only(&crate::LOCALES, "ja");
        let text = message(
            &loc,
            "text.slice_range",
            &[
                ("start", DiagArg::Int(2)),
                ("end", DiagArg::Int(1)),
                ("len", DiagArg::Int(3)),
            ],
        );
        assert_eq!(
            text,
            "text::slice の範囲 2..1 は 0 <= start <= end <= 3 でなければなりません"
        );
        let text = message(
            &loc,
            "text.result_too_large",
            &[
                ("command", DiagArg::Str("text::repeat".into())),
                ("limit", DiagArg::Int(16_777_216)),
            ],
        );
        assert_eq!(
            text,
            "text::repeat の結果が大きすぎます（上限は 16777216 バイト）"
        );
    }
}
