//! Unit tests that every diagnostic and runtime error has its text in English and Japanese, with its arguments shown.

use super::*;
use crate::{DiagArg, DiagCode, LoadErrorKind, Registry, Sugar, Ty, VmErrorKind};

fn text_registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const LANGS: [Lang; 2] = [Lang::En, Lang::Ja];

fn s(v: &str) -> DiagArg {
    DiagArg::Str(v.to_string())
}

// @spec: messages.covers-all-codes
#[test]
fn every_diagnostic_code_has_text_in_en_and_ja() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for code in DiagCode::ALL {
            let id = format!("diag-{}", code.as_str());
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
        }
    }
}

/// Values of arguments that choose the wording (or must be of a form); other arguments get a value made from their name.
const SAMPLE_VALUES: &[(DiagCode, &str, &str)] = &[
    (DiagCode::InvalidTestFn, "reason", "params"),
    (DiagCode::QuestionReturnType, "reason", "fn"),
    (DiagCode::StableIdNotAllowed, "reason", "fn"),
    (DiagCode::RustOnlySyntax, "what", "macro"),
    (DiagCode::ForeignSyntax, "what", "await"),
    (DiagCode::CannotDelegate, "reason", "const"),
    (DiagCode::InvalidImplTarget, "reason", "type"),
    (DiagCode::InvalidDyn, "reason", "self_type"),
    (DiagCode::ConstraintNotMet, "form", "param"),
    (DiagCode::PrivateItem, "vis", "private"),
    (DiagCode::PrivateField, "vis", "private"),
    (DiagCode::BraceKindMismatch, "expected", "block"),
    (DiagCode::InvalidMutRef, "what", "label"),
    (DiagCode::MutRefConflict, "what", "call"),
    (DiagCode::UnclosedBracket, "open", "("),
    (DiagCode::InvalidConstFn, "reason", "trait"),
    (DiagCode::ConstFnViolation, "what", "fn"),
    (DiagCode::InvalidTypeArg, "reason", "missing_field"),
    (DiagCode::InvalidBreakValue, "reason", "while"),
    (DiagCode::StartLabelNotStartable, "reason", "yields"),
];

/// Arguments per code, made from [`DiagCode::arg_names`]. `suggestions` is left out, as when there is no close name,
/// except for the codes that always have some.
fn sample_args(code: DiagCode) -> Vec<(&'static str, DiagArg)> {
    let value = |name: &str| match name {
        "candidates" | "suggestions" | "missing" | "arms" | "names" => {
            DiagArg::List(vec![format!("@{name}1"), format!("@{name}2")])
        }
        "decl_line" | "decl_col" | "limit" | "version" | "len" | "index" => DiagArg::Int(77),
        _ => s(SAMPLE_VALUES
            .iter()
            .find(|(c, n, _)| *c == code && *n == name)
            .map_or(&format!("@{name}"), |(.., v)| v)),
    };
    let suggests = matches!(
        code,
        DiagCode::IdentityTypo | DiagCode::PossibleMistypedStatement
    );
    let names = code.arg_names().iter();
    names
        .filter(|n| suggests || **n != "suggestions")
        .map(|n| (*n, value(n)))
        .collect()
}

/// Arguments for tools (such as a quick fix), not shown in the message.
const TOOL_ARGS: &[(DiagCode, &str)] = &[
    (DiagCode::ModuleNotImported, "via"),
    (DiagCode::NonExhaustiveMatch, "arms"),
    (DiagCode::ForeignSyntax, "new"),
    (DiagCode::PrivateItem, "decl_module"),
    (DiagCode::PrivateItem, "decl_line"),
    (DiagCode::PrivateItem, "decl_col"),
    (DiagCode::PrivateField, "decl_module"),
    (DiagCode::PrivateField, "decl_line"),
    (DiagCode::PrivateField, "decl_col"),
];

/// Arguments that choose the wording instead of being shown.
const SELECTOR_ARGS: &[(DiagCode, &str)] = &[
    (DiagCode::RefutablePattern, "reason"),
    (DiagCode::DeprecatedSyntax, "what"),
    (DiagCode::StartLabelNotStartable, "reason"),
    (DiagCode::InvalidCommandUse, "kind"),
    (DiagCode::InvalidCommandUse, "reason"),
    (DiagCode::InvalidConstFn, "reason"),
    (DiagCode::ConstFnViolation, "what"),
    (DiagCode::MutRefConflict, "what"),
    (DiagCode::ContractSideEffect, "what"),
    (DiagCode::InvalidTestFn, "reason"),
    (DiagCode::InvalidTypeArg, "reason"),
    (DiagCode::InvalidBreakValue, "reason"),
    (DiagCode::BraceKindMismatch, "expected"),
    (DiagCode::InvalidDyn, "reason"),
    (DiagCode::CannotDelegate, "reason"),
    (DiagCode::DialectFailed, "reason"),
    (DiagCode::DialectFailed, "detail"),
    (DiagCode::UnboundSugar, "kind"),
    (DiagCode::InvalidPackageSource, "what"),
    (DiagCode::ScriptSyntaxInCore, "what"),
    (DiagCode::RustOnlySyntax, "what"),
    (DiagCode::ForeignSyntax, "what"),
    (DiagCode::InvalidMutRef, "what"),
    (DiagCode::FnNotSaveable, "what"),
    (DiagCode::MissingTextId, "kind"),
    (DiagCode::StableIdNotAllowed, "reason"),
    (DiagCode::QuestionReturnType, "reason"),
    (DiagCode::InvalidImplTarget, "reason"),
    (DiagCode::PrivateItem, "vis"),
    (DiagCode::PrivateField, "vis"),
    (DiagCode::ConstraintNotMet, "form"),
];

/// The values of selector arguments that each have their own wording: every value gives a different text.
const SELECTOR_VALUES: &[(DiagCode, &str, &[&str])] = &[
    (
        DiagCode::RefutablePattern,
        "reason",
        &["nested", "no_match"],
    ),
    (
        DiagCode::DeprecatedSyntax,
        "what",
        &[
            "pub_super",
            "pub_self",
            "pub_in",
            "scope",
            "spawn_block",
            "broadcast",
            "subscribe",
            "lagged",
            "select_send",
            "select_guard",
        ],
    ),
    (
        DiagCode::UnboundSugar,
        "kind",
        &["plain", "quote", "choice"],
    ),
    (DiagCode::MutRefConflict, "what", &["head", "alternatives"]),
    (
        DiagCode::InvalidPackageSource,
        "what",
        &["variable", "identity"],
    ),
    (
        DiagCode::ScriptSyntaxInCore,
        "what",
        &["plain", "quote", "id", "choice_text"],
    ),
    (
        DiagCode::RustOnlySyntax,
        "what",
        &[
            "mod",
            "static",
            "extern_crate",
            "attribute",
            "assert",
            "macro",
            "unsafe",
            "lifetime",
            "box",
        ],
    ),
    (
        DiagCode::ForeignSyntax,
        "what",
        &[
            "choice_title",
            "nullable_type",
            "bracket_type",
            "array_type",
            "union_type",
            "function_type",
        ],
    ),
    (DiagCode::InvalidMutRef, "what", &["label", "default"]),
    (
        DiagCode::FnNotSaveable,
        "what",
        &["var", "persistent", "lambda", "repl"],
    ),
    (
        DiagCode::MissingTextId,
        "kind",
        &["plain", "quote", "choice", "command"],
    ),
    (
        DiagCode::MigrateImpureExpr,
        "what",
        &[
            "fn",
            "variable",
            "host_variable",
            "command",
            "random",
            "seen",
            "visited",
        ],
    ),
    (
        DiagCode::NotAllowedInFn,
        "what",
        &["plain", "quote", "choice", "jump"],
    ),
    (
        DiagCode::NotAllowedInDefer,
        "what",
        &["plain", "quote", "choice", "jump"],
    ),
    (
        DiagCode::NotAllowedInValueBlock,
        "what",
        &["plain", "quote", "choice", "jump"],
    ),
    (
        DiagCode::NotAllowedInLabelBlock,
        "what",
        &["plain", "quote", "choice", "jump"],
    ),
    (
        DiagCode::StopInBlockArgument,
        "what",
        &["plain", "quote", "choice", "jump"],
    ),
    (DiagCode::ReplNotAllowed, "what", &["stable_id", "label"]),
    (
        DiagCode::DeclarationNotAllowed,
        "what",
        &["impl_const", "struct"],
    ),
    (DiagCode::StableIdNotAllowed, "reason", &["effect", "fn"]),
    (
        DiagCode::QuestionReturnType,
        "reason",
        &["fn", "lambda", "label"],
    ),
    (
        DiagCode::InvalidImplTarget,
        "reason",
        &["type", "type_args", "inherent"],
    ),
    (
        DiagCode::InvalidDyn,
        "reason",
        &[
            "self_type",
            "associated_fn",
            "generic_method",
            "associated_type",
            "operator",
            "structural",
        ],
    ),
    (DiagCode::PrivateItem, "vis", &["private", "restricted"]),
    (DiagCode::PrivateField, "vis", &["private", "restricted"]),
    (DiagCode::ConstraintNotMet, "form", &["param", "type"]),
    (
        DiagCode::BraceKindMismatch,
        "expected",
        &[
            "struct",
            "block",
            "variant_fields",
            "variant_args",
            "not_struct",
        ],
    ),
];

/// One case: the language, the diagnostic's arguments and a part of the text.
type ConstCase<'a> = (Lang, &'a [(&'static str, DiagArg)], &'a str);

/// `const_eval_failed` shows the runtime error's own text, with its arguments.
// @spec: messages.const-eval-failed
#[test]
fn const_eval_failed_shows_the_runtime_error_text() {
    let cases: &[ConstCase] = &[
        (
            Lang::Ja,
            &[("error", DiagArg::from("division_by_zero"))],
            "0 で割りました",
        ),
        (
            Lang::En,
            &[
                ("error", DiagArg::from("invalid_shift")),
                ("amount", DiagArg::Int(99)),
            ],
            "the shift amount 99",
        ),
        (
            Lang::Ja,
            &[("error", DiagArg::from("too_deep"))],
            "const fn の呼び出しが深すぎます",
        ),
    ];
    for (lang, args, want) in cases {
        let text = Messages::new(*lang).diagnostic_code(DiagCode::ConstEvalFailed, args);
        assert!(text.contains(want), "{text}");
        assert!(
            !text.contains("division_by_zero") && !text.contains("too_deep"),
            "{text}"
        );
    }
}

#[test]
fn numbers_are_shown_with_every_digit() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for n in [
            64,
            -1,
            1 << 53,
            (1 << 53) + 1,
            -(1 << 53) - 1,
            i64::MAX,
            i64::MAX - 1,
            i64::MIN,
        ] {
            let text = m.vm_error_kind(&VmErrorKind::InvalidShift { amount: n });
            assert!(text.contains(&format!(" {n}")), "{text}");
            let args = [
                ("error", DiagArg::from("invalid_shift")),
                ("amount", DiagArg::Int(n)),
            ];
            let text = m.diagnostic_code(DiagCode::ConstEvalFailed, &args);
            assert!(text.contains(&format!(" {n}")), "{text}");
        }
    }
}

#[test]
fn selector_values_choose_their_own_wording() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for (code, arg, values) in SELECTOR_VALUES {
            let mut seen = Vec::new();
            for v in *values {
                let mut args = sample_args(*code);
                for a in &mut args {
                    if a.0 == *arg {
                        a.1 = s(v);
                    }
                }
                let text = m.diagnostic_code(*code, &args);
                assert!(
                    !seen.contains(&text),
                    "{lang:?} {code:?} {arg}={v}: 同じ文面: {text}"
                );
                seen.push(text);
            }
        }
    }
}

#[test]
fn diagnostic_args_appear_in_message() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for &code in DiagCode::ALL {
            let args = sample_args(code);
            let text = m.diagnostic_code(code, &args);
            assert!(!text.starts_with("diag-"), "{lang:?} {code:?}: 文面がない");
            assert!(
                !text.contains("{$"),
                "{lang:?} {code:?}: 引数が残っている: {text}"
            );
            for (name, value) in &args {
                if SELECTOR_ARGS.contains(&(code, *name)) || TOOL_ARGS.contains(&(code, *name)) {
                    continue;
                }
                let shown = match value {
                    DiagArg::Str(v) => v.clone(),
                    DiagArg::Int(n) => n.to_string(),
                    DiagArg::List(v) => v.join(", "),
                };
                assert!(
                    text.contains(&shown),
                    "{lang:?} {code:?}: 引数 {name} ({shown}) が文面にない: {text}"
                );
            }
        }
    }
}

fn breach() -> crate::ContractBreach {
    crate::ContractBreach {
        name: "@@".to_string(),
        condition: "@c".to_string(),
        line: 3,
        col: 1,
        values: vec![("@v".to_string(), "1".to_string())],
    }
}

fn vm_kinds() -> Vec<VmErrorKind> {
    vec![
        VmErrorKind::CostLimitExceeded,
        VmErrorKind::Interrupted,
        VmErrorKind::CallDepthExceeded,
        VmErrorKind::ValueTooLarge,
        VmErrorKind::MemoryLimitExceeded,
        VmErrorKind::IndexOutOfRange { index: 9, len: 3 },
        VmErrorKind::KeyNotFound {
            key: "@k".to_string(),
        },
        VmErrorKind::IntegerOverflow,
        VmErrorKind::DivisionByZero,
        VmErrorKind::NonFiniteFloat,
        VmErrorKind::FloatOutOfRange,
        VmErrorKind::NotStopped,
        VmErrorKind::AlreadyStopped,
        VmErrorKind::Ended,
        VmErrorKind::Poisoned,
        VmErrorKind::BadInput {
            expected: Box::new(Ty::Int),
            found: Box::new(Ty::Str),
        },
        VmErrorKind::NoChoiceAvailable,
        VmErrorKind::ChoiceOutOfRange { index: 9, count: 3 },
        VmErrorKind::StartLabelNotFound("@@".to_string()),
        VmErrorKind::CommandMissing("@@".to_string()),
        VmErrorKind::InvalidRandomRange { min: 6, max: 1 },
        VmErrorKind::SnapshotMismatch,
        VmErrorKind::PersistentData(LoadErrorKind::Corrupt),
        VmErrorKind::CommandFailed {
            code: "@@".to_string(),
            args: Vec::new(),
        },
        VmErrorKind::UnknownVariable("@@".to_string()),
        VmErrorKind::SliceSerialize("@@".to_string()),
        VmErrorKind::DeclOnlyRegistry,
        VmErrorKind::ValueTooDeep { limit: 64 },
        VmErrorKind::FixedOverflow,
        VmErrorKind::FixedOutOfRange,
        VmErrorKind::NotIdle,
        VmErrorKind::EntryNotFound("@@".to_string()),
        VmErrorKind::EntryNotCallable {
            name: "@@".to_string(),
            reason: "yields",
        },
        VmErrorKind::ArgMismatch(Box::new(crate::ArgMismatch::new(
            "@@",
            1,
            "int".into(),
            "str".into(),
        ))),
        VmErrorKind::ArgCount(Box::new(crate::ArgCount::new("@@", 1, 2))),
        VmErrorKind::RequiresFailed(Box::new(breach())),
        VmErrorKind::EnsuresFailed(Box::new(breach())),
        VmErrorKind::InvariantFailed(Box::new(breach())),
        VmErrorKind::NotImplemented { message: None },
        VmErrorKind::NotImplemented {
            message: Some("@m".to_string()),
        },
        VmErrorKind::InvalidRandomStream {
            name: "@@".to_string(),
        },
        VmErrorKind::TooManyRandomStreams { limit: 64 },
        VmErrorKind::InvalidClampRange {
            lo: "@lo".to_string(),
            hi: "@hi".to_string(),
        },
        VmErrorKind::NegativeExponent { exp: -1 },
        VmErrorKind::NegativeSqrt {
            x: "@x".to_string(),
        },
        VmErrorKind::EmptyRemapRange {
            from: "@f".to_string(),
        },
        VmErrorKind::InvalidShift { amount: 64 },
        VmErrorKind::NegativeDivisor { n: -1 },
        VmErrorKind::NoSources,
        VmErrorKind::InvalidCount {
            method: "take",
            value: -1,
        },
        VmErrorKind::EmptyPattern { method: "split" },
        VmErrorKind::TooManyFibers { limit: 256 },
        VmErrorKind::Deadlock {
            receiving: vec![1, 2],
            reason: "recv",
        },
        VmErrorKind::FiberNotStopped { fiber: 1 },
        VmErrorKind::ChannelClosed,
        VmErrorKind::ChannelFull,
        VmErrorKind::NotBroadcastChannel,
        VmErrorKind::InvalidRadix { radix: 37 },
        VmErrorKind::StrIndex { index: 1, len: 3 },
        VmErrorKind::UnknownFrame { frame: 3 },
        VmErrorKind::SaveTooLarge,
        VmErrorKind::CorruptProgram,
        VmErrorKind::AssertionFailed(Box::new(crate::vm::AssertionFailure {
            condition: "a == b".to_string(),
            values: Some(("1".to_string(), "2".to_string())),
            message: Some("m".to_string()),
        })),
        VmErrorKind::LambdaNotSaveable {
            name: "main::on_end".to_string(),
        },
        VmErrorKind::AnswerOutOfRange {
            place: "judge::Triage.confidence".to_string(),
            value: 150,
            range: "0..=100".to_string(),
        },
    ]
}

#[test]
fn runtime_error_samples_cover_every_code() {
    let codes: Vec<&str> = vm_kinds().iter().map(VmErrorKind::code).collect();
    for (code, _) in crate::diag::codes::VM_CODES {
        assert!(codes.contains(code), "vm_kinds() に {code} がない");
    }
}

#[test]
fn runtime_error_selectors_choose_their_own_wording() {
    let groups: [Vec<VmErrorKind>; 3] = [
        ["self_join", "waiting", "recv", "recv_main"]
            .into_iter()
            .map(|reason| VmErrorKind::Deadlock {
                receiving: vec![0, 2],
                reason,
            })
            .collect(),
        ["take", "chunks", "rotate_left"]
            .into_iter()
            .map(|method| VmErrorKind::InvalidCount { method, value: -1 })
            .collect(),
        ["yields", "generic", "mut_ref"]
            .into_iter()
            .map(|reason| VmErrorKind::EntryNotCallable {
                name: "@@".to_string(),
                reason,
            })
            .collect(),
    ];
    for lang in LANGS {
        let m = Messages::new(lang);
        for kinds in &groups {
            let mut seen = Vec::new();
            for k in kinds {
                let text = m.vm_error_kind(k);
                assert!(!seen.contains(&text), "{lang:?}: 同じ文面: {text}");
                seen.push(text);
            }
        }
    }
}

// @spec: messages.covers-all-codes
#[test]
fn all_runtime_errors_have_text_in_en_and_ja() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for kind in vm_kinds() {
            let id = format!("vm-{}", kind.code());
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
            let text = m.vm_error_at(&kind, Some("main"), Some("start"), Some(7));
            assert!(!text.contains("{$"), "{lang:?}: 引数が残っている: {text}");
            assert!(text.contains("main::start") && text.contains('7'), "{text}");
        }
    }
}

// @spec: messages.covers-all-codes
#[test]
fn all_load_errors_have_text_in_en_and_ja() {
    let kinds = vec![
        LoadErrorKind::BadMagic,
        LoadErrorKind::UnsupportedVersion(9),
        LoadErrorKind::ChecksumMismatch,
        LoadErrorKind::Corrupt,
        LoadErrorKind::LabelNotFound("@@".to_string()),
        LoadErrorKind::ModuleMismatch("@@".to_string()),
        LoadErrorKind::CommandMissing("@@".to_string()),
        LoadErrorKind::StopArgsFailed,
        LoadErrorKind::PackageSlice("@@".to_string()),
        LoadErrorKind::DeclOnlyRegistry,
        LoadErrorKind::SaveFromNewerVersion {
            saved: 3,
            current: 2,
            package: None,
        },
        LoadErrorKind::SaveVersionUnsupported {
            saved: 1,
            min: 2,
            package: None,
        },
        LoadErrorKind::SchemaMismatch(vec![crate::vm::save::SchemaDiff {
            name: "@n".to_string(),
            saved: "int".to_string(),
            current: "str".to_string(),
        }]),
        LoadErrorKind::MigrateFailed(vec!["@@".to_string()]),
        LoadErrorKind::VersionMismatch("@@".to_string()),
        LoadErrorKind::RegistryMismatch,
        LoadErrorKind::HeaderChecksumMismatch,
        LoadErrorKind::UnsupportedFlags(1),
        LoadErrorKind::UnsupportedRevision(1),
        LoadErrorKind::LengthMismatch,
        LoadErrorKind::PositionLost("main::shop".into()),
    ];
    let codes: Vec<&str> = kinds.iter().map(LoadErrorKind::code).collect();
    for (code, _) in crate::diag::codes::LOAD_CODES {
        assert!(codes.contains(code), "kinds に {code} がない");
    }
    for lang in LANGS {
        let m = Messages::new(lang);
        for kind in &kinds {
            let id = format!("load-{}", kind.code());
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
            let text = m.load_error_kind(kind);
            assert!(!text.contains("{$"), "{lang:?}: 引数が残っている: {text}");
        }
        assert!(m.has_own("load-position_lost-locals"));
        let mut e = crate::LoadError::new(LoadErrorKind::PositionLost("main::shop".into()));
        assert_eq!(m.load_error(&e), m.load_error_kind(&e.kind));
        e.locals = vec!["main::shop::a".into(), "main::shop::b".into()];
        let text = m.load_error(&e);
        assert!(text.contains("main::shop::a, main::shop::b"), "{text}");
    }
}

#[test]
fn runtime_errors_without_location_show_only_text_and_omit_line_with_only_label() {
    let en = Messages::new(Lang::En);
    let ended = VmErrorKind::Ended;
    assert_eq!(
        en.vm_error_at(&ended, None, None, None),
        "the script has already ended"
    );
    assert_eq!(
        en.vm_error_at(&ended, None, Some("start"), None),
        "the script has already ended (in start)"
    );
    let ja = Messages::new(Lang::Ja);
    assert_eq!(
        ja.vm_error_at(&VmErrorKind::DivisionByZero, None, Some("start"), Some(4)),
        "0 で割りました（start の 4 行目）"
    );
    assert_eq!(en.error_line("a.yomi", "boom"), "a.yomi: error: boom");
}

#[test]
fn runtime_errors_with_known_module_show_module_label() {
    let ja = Messages::new(Lang::Ja);
    assert_eq!(
        ja.vm_error_at(
            &VmErrorKind::DivisionByZero,
            Some("main"),
            Some("start"),
            Some(4)
        ),
        "0 で割りました（main::start の 4 行目）"
    );
    let en = Messages::new(Lang::En);
    assert_eq!(
        en.vm_error_at(
            &VmErrorKind::DivisionByZero,
            Some("main"),
            Some("start"),
            Some(4)
        ),
        "division by zero (in main::start, line 4)"
    );
}

#[test]
fn adds_did_you_mean_when_close_candidates_exist() {
    let args = vec![
        ("name", s("gld")),
        (
            "suggestions",
            DiagArg::List(vec!["gold".into(), "gald".into()]),
        ),
    ];
    let ja = Messages::new(Lang::Ja);
    assert_eq!(
        ja.diagnostic_code(DiagCode::UnknownName, &args),
        "宣言されていない名前です: 'gld'（もしかして: gold, gald）"
    );
    let en = Messages::new(Lang::En);
    assert_eq!(
        en.diagnostic_code(DiagCode::UnknownName, &args),
        "unknown name 'gld' (did you mean: gold, gald?)"
    );
    // Without candidates, nothing is attached
    let none = vec![("name", s("gld"))];
    assert_eq!(
        en.diagnostic_code(DiagCode::UnknownName, &none),
        "unknown name 'gld'"
    );
}

// @spec: messages.covers-all-codes
#[test]
fn all_text_table_errors_and_check_results_have_text_in_en_and_ja() {
    use crate::{CompileOptions, Source, TextTable, compile};
    // Table files for each kind of error
    let files = [
        "k\tbad \\q\n",
        "k\t${x}\n",
        "no tab\n",
        "\tvalue\n",
        "k\ta\nk\tb\n",
        "@nope\n",
    ];
    let errors: Vec<_> = files
        .iter()
        .map(|f| TextTable::from_file(f).expect_err(f))
        .collect();
    let codes: Vec<&str> = errors.iter().map(|e| e.kind.code()).collect();
    assert_eq!(
        codes,
        [
            "invalid_escape",
            "invalid_placeholder",
            "missing_tab",
            "empty_key",
            "duplicate_key",
            "unknown_directive"
        ]
    );
    // For each kind of check result (missing translation, extra translation, number error)
    let (program, _) = compile(
        &[Source::script(
            "main",
            "label start {\n  あ ${1} #a\n  い #b\n}\n",
        )],
        &text_registry(),
        &CompileOptions::default(),
    )
    .expect("コンパイルできる");
    let mut table = TextTable::new("en");
    table.insert("main::start#a", "x ${2}").unwrap();
    table.insert("main::start#zz", "y").unwrap();
    let issues = table.check(&program);
    let codes: Vec<&str> = issues.iter().map(|i| i.kind.code()).collect();
    assert_eq!(codes, ["bad_number", "missing", "unused"]);
    for lang in LANGS {
        let m = Messages::new(lang);
        for e in &errors {
            let id = format!("text-error-{}", e.kind.code());
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
            let text = m.text_error(e);
            assert!(
                !text.contains("{$") && !text.starts_with("text-"),
                "{lang:?}: {text}"
            );
            if let Some(key) = &e.key {
                assert!(
                    text.contains(key.as_str()) || e.kind.code() != "duplicate_key",
                    "{text}"
                );
            }
        }
        for i in &issues {
            let id = format!("text-issue-{}", i.kind.code());
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
            let text = m.text_issue(i);
            assert!(
                !text.contains("{$") && text.contains(i.key.as_str()),
                "{lang:?}: {text}"
            );
        }
        // A number error includes the number and the count
        let text = m.text_issue(&issues[0]);
        assert!(
            text.contains("${2}") && text.contains('1'),
            "{lang:?}: {text}"
        );
    }
}

#[cfg(feature = "json")]
// @spec: messages.covers-all-codes
#[test]
fn all_declaration_file_errors_have_text_in_en_and_ja() {
    use crate::{DeclError, DeclErrorKind, RegistryError};
    let kinds = vec![
        DeclErrorKind::Syntax { line: 3, col: 9 },
        DeclErrorKind::TooLarge,
        DeclErrorKind::TooDeep,
        DeclErrorKind::NotDecls,
        DeclErrorKind::UnsupportedVersion(7),
        DeclErrorKind::MissingField,
        DeclErrorKind::WrongType,
        DeclErrorKind::InvalidType("@ty".to_string()),
        DeclErrorKind::InvalidValue,
        DeclErrorKind::Registry(RegistryError::DuplicateCommand("@dup".to_string())),
        DeclErrorKind::OutOfRange {
            value: 150,
            range: "0..=100".to_string(),
        },
    ];
    for lang in LANGS {
        let m = Messages::new(lang);
        for kind in &kinds {
            let id = format!("decl-error-{}", kind.code());
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
            let e = DeclError {
                kind: kind.clone(),
                path: "commands[0]".to_string(),
            };
            let text = m.decl_error(&e);
            assert!(
                !text.contains("{$") && !text.starts_with("decl-"),
                "{lang:?}: {text}"
            );
            assert!(text.contains("commands[0]"), "{text}");
            match kind {
                DeclErrorKind::Syntax { .. } => assert!(text.contains('3') && text.contains('9')),
                DeclErrorKind::UnsupportedVersion(_) => assert!(text.contains('7')),
                DeclErrorKind::InvalidType(_) => assert!(text.contains("@ty")),
                DeclErrorKind::Registry(_) => assert!(text.contains("@dup")),
                DeclErrorKind::OutOfRange { .. } => {
                    assert!(text.contains("150") && text.contains("0..=100"))
                }
                _ => {}
            }
        }
    }
}

#[test]
fn all_code_list_entries_have_text_in_en_and_ja() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for c in crate::all_codes() {
            let id = format!("{}{}", c.group.ftl_prefix(), c.code);
            assert!(m.has_own(&id), "{lang:?} に {id} がない");
            // The description with arguments filled in is not empty and has no arguments left over
            let line = m.describe_code(&c);
            assert!(!line.contains("{$"), "{lang:?} {id}: {line}");
            assert_ne!(line, id, "{lang:?} {id}: 文面がない");
        }
    }
}

// @spec: messages.command-errors
#[test]
fn every_core_command_error_has_text_in_en_and_ja() {
    for lang in LANGS {
        let m = Messages::new(lang);
        for c in crate::core_command_error_codes() {
            let key = format!("std-error-{}", c.code.replace('.', "-"));
            assert!(m.has_own(&key), "{lang:?} に {key} がない");
            let args: Vec<(&'static str, DiagArg)> =
                c.args.iter().map(|n| (*n, DiagArg::Int(7))).collect();
            let text = m.command_error(c.code, &args).expect(c.code);
            assert!(!text.contains("{$"), "{lang:?} {}: {text}", c.code);
        }
    }
}

#[cfg(feature = "unstable-dialect")]
#[test]
fn dialect_mapping_errors_have_text_with_their_numbers_in_en_and_ja() {
    use crate::dialect::DialectMappingError as M;
    let cases = [
        (
            M::LineCount {
                lines: 7,
                core_lines: 9,
            },
            &["7", "9"][..],
        ),
        (M::LineOutOfRange { index: 3, line: 42 }, &["3", "42"][..]),
        (M::SpanOutOfRange { index: 5 }, &["5"][..]),
        (
            M::SpansOverlap {
                first: 2,
                second: 6,
            },
            &["2", "6"][..],
        ),
    ];
    for lang in LANGS {
        let m = Messages::new(lang);
        for (e, numbers) in &cases {
            let text = m.dialect_mapping_error(e);
            assert!(!text.contains("dialect-mapping"), "{lang:?} {e:?}: {text}");
            for n in *numbers {
                assert!(text.contains(n), "{lang:?} {e:?}: {text}");
            }
        }
    }
    let ja = Messages::new(Lang::Ja).dialect_mapping_error(&M::SpanOutOfRange { index: 5 });
    assert_eq!(ja, "変換の 5 番目の範囲が行の外です");
}

#[test]
fn severity_names_are_stable() {
    assert_eq!(Severity::Error.as_str(), "error");
    assert_eq!(Severity::Warning.as_str(), "warning");
}
