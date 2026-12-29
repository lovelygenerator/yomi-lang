//! File kinds (`name.yomi` is the core language, `name.script.yomi` is a script): `module_from_path`, `Source`, the
//! error `script_syntax_in_core`, options written as expressions, and the REPL's input kind.

#[cfg(feature = "repl")]
use yomi_core::VmConfig;
#[cfg(feature = "repl")]
use yomi_core::tools::repl::Repl;
use yomi_core::{
    BodyKind, CompileOptions, DiagCode, Diagnostic, Registry, Severity, Source, SourceKind, Sugar,
    module_from_path,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

fn compile(
    src: &str,
    kind: SourceKind,
) -> Result<(yomi_core::Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::new(kind, "main", src)],
        &registry(),
        &CompileOptions::default(),
    )
}

fn codes(diags: &[Diagnostic]) -> Vec<&'static str> {
    diags.iter().map(|d| d.code.as_str()).collect()
}

// @spec: file-kind.dsl-name
#[test]
fn module_from_path_reads_names_and_kinds() {
    let ok = |p: &str| module_from_path(p).unwrap().unwrap();
    assert_eq!(ok("main.yomi"), ("main".to_string(), SourceKind::Core));
    assert_eq!(
        ok("story/ch1.yomi"),
        ("story::ch1".to_string(), SourceKind::Core)
    );
    assert_eq!(
        ok("story/ch1.script.yomi"),
        ("story::ch1".to_string(), SourceKind::Script)
    );
    assert_eq!(
        ok("migrations.yomi"),
        ("migrations".to_string(), SourceKind::Core)
    );
    assert_eq!(
        ok("schema/v2.yomi"),
        ("schema::v2".to_string(), SourceKind::Core)
    );
    assert_eq!(
        ok("save.migrations.yomi"),
        ("save".to_string(), SourceKind::Migrations)
    );
    assert_eq!(
        ok("schema/v2.schema.yomi"),
        ("schema::v2".to_string(), SourceKind::Schema)
    );
    assert!(module_from_path("main.txt").is_none());
    let err = module_from_path("intro.scirpt.yomi").unwrap().unwrap_err();
    assert_eq!(
        (err.code, err.arg_str("name")),
        (DiagCode::UnknownDsl, Some("scirpt"))
    );
    let err = module_from_path("1st.yomi").unwrap().unwrap_err();
    assert_eq!(err.code, DiagCode::InvalidModuleName);
}

#[test]
fn dsl_names_round_trip() {
    assert_eq!(SourceKind::Script.dsl_name(), Some("script"));
    assert_eq!(SourceKind::Core.dsl_name(), None);
    assert_eq!(
        SourceKind::from_dsl_name("script"),
        Some(SourceKind::Script)
    );
    assert_eq!(SourceKind::from_dsl_name("core"), None);
    for kind in [SourceKind::Migrations, SourceKind::Schema] {
        assert_eq!(
            SourceKind::from_dsl_name(kind.dsl_name().unwrap()),
            Some(kind)
        );
        assert!(!kind.is_module());
    }
    assert!(SourceKind::Core.is_module() && SourceKind::Script.is_module());
}

// @spec: file-kind.migration-files compile.migration-sources
#[test]
fn migration_kinds_are_inputs_of_save_migration_not_modules() {
    let err = yomi_core::compile(
        &[
            Source::core("main", "label start {\n}\n"),
            Source::new(
                SourceKind::Migrations,
                "save.migrations.yomi",
                "label start {\n}\n",
            ),
        ],
        &registry(),
        &CompileOptions::default(),
    )
    .unwrap_err();
    assert!(!err.is_empty());
    assert!(err.iter().all(|d| d.module == "migrations"), "{err:?}");
}

// @spec: line.script-syntax-in-core file-kind.core-only-syntax
#[test]
fn script_syntax_is_an_error_only_in_core_files() {
    let src = "label start {\n  素の行\n  choice {\n    「甲」 #a => end\n  }\n}\n";
    let errors = compile(src, SourceKind::Core).unwrap_err();
    let whats: Vec<&str> = errors
        .iter()
        .filter(|d| d.code == DiagCode::ScriptSyntaxInCore)
        .map(|d| d.arg_str("what").unwrap())
        .collect();
    assert_eq!(whats, vec!["plain", "choice_text"]);
    assert!(errors.iter().all(|d| d.severity == Severity::Error));
    let (_, warnings) = compile(src, SourceKind::Script).unwrap();
    assert!(!codes(&warnings).contains(&"script_syntax_in_core"));
}

#[test]
fn once_is_script_syntax_in_core_files() {
    let src = "label start {\n  choice {\n    \"甲\" once => end\n    \"乙\" => end\n  }\n}\n";
    let errors = compile(src, SourceKind::Core).unwrap_err();
    let whats: Vec<&str> = errors
        .iter()
        .filter(|d| d.code == DiagCode::ScriptSyntaxInCore)
        .map(|d| d.arg_str("what").unwrap())
        .collect();
    assert_eq!(whats, vec!["once"]);
    assert!(!errors.iter().any(|d| d.code == DiagCode::OnceWithoutId));
}

#[test]
fn options_written_as_expressions_must_be_str_and_are_not_bodies() {
    let src = "label start {\n  let n = 3\n  choice {\n    \"残り${n}\" => end\n    \"戻る\" => end\n  }\n}\n";
    let (program, warnings) = compile(src, SourceKind::Core).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        program
            .bodies()
            .iter()
            .all(|b| b.kind != BodyKind::ChoiceOption)
    );
    let bad = "label start {\n  choice {\n    1 => end\n  }\n}\n";
    let diags = compile(bad, SourceKind::Core).unwrap_err();
    assert_eq!(codes(&diags), vec!["type_mismatch"]);
}

#[cfg(feature = "repl")]
#[test]
fn repl_reads_input_with_the_kind_it_is_given() {
    let reg = registry();
    let mut repl = Repl::empty(&reg, VmConfig::default()).unwrap();
    assert_eq!(repl.source_kind(), SourceKind::Core);
    let errors = repl.submit("扉が開いた。").unwrap_err();
    assert_eq!(codes(&errors), vec!["script_syntax_in_core"]);
    repl.set_source_kind(SourceKind::Script);
    let submitted = repl.submit("扉が開いた。").unwrap();
    assert!(submitted.warnings.is_empty(), "{:?}", submitted.warnings);
}

#[cfg(feature = "fmt")]
#[test]
fn options_written_as_expressions_are_formatted() {
    let src = "label start {\n    choice {\n        \"行く\"+\"よ\" if true   => end\n        \"戻る\" => end\n    }\n}\n";
    let out =
        yomi_core::tools::format::format_source(&[Source::core("main", src)], "main").unwrap();
    assert_eq!(
        out,
        "label start {\n    choice {\n        \"行く\" + \"よ\" if true => end\n        \"戻る\"                => end\n    }\n}\n"
    );
}

// @spec: compile.from-path dialect-config.feature file-kind.legacy-migration-names
#[test]
fn sources_from_paths_have_the_name_and_kind_of_the_file() {
    let ok = |p: &'static str| Source::from_path(p, "").unwrap().unwrap();
    assert_eq!(ok("main.yomi"), Source::core("main", ""));
    assert_eq!(
        ok("story/ch1.script.yomi"),
        Source::script("story::ch1", "")
    );
    assert_eq!(
        ok("save.migrations.yomi"),
        Source::new(SourceKind::Migrations, "save.migrations.yomi", "")
    );
    assert_eq!(
        ok("schema/v2.schema.yomi"),
        Source::new(SourceKind::Schema, "schema/v2.schema.yomi", "")
    );
    assert!(Source::from_path("notes.txt", "").is_none());
    for old in ["migrations.yomi", "schema/v1.yomi"] {
        let d = Source::from_path(old, "").unwrap().unwrap_err();
        assert_eq!(d.code, DiagCode::LegacyMigrationFile, "{old}");
    }
    // A DSL name that is not built in: a dialect file with the dialect feature (unstable), else an error.
    #[cfg(feature = "unstable-dialect")]
    assert_eq!(
        ok("intro.other.yomi"),
        Source::dialect("intro", "other", "")
    );
    #[cfg(not(feature = "unstable-dialect"))]
    {
        let d = Source::from_path("intro.other.yomi", "")
            .unwrap()
            .unwrap_err();
        assert_eq!(d.code, DiagCode::UnknownDsl);
        // A dialect file made by the host cannot be compiled without the feature either
        let errs = yomi_core::compile(
            &[Source::new(SourceKind::Dialect, "intro", "")],
            &registry(),
            &CompileOptions::default(),
        )
        .unwrap_err();
        let codes: Vec<_> = errs.iter().map(|d| d.code).collect();
        assert_eq!(codes, [DiagCode::DialectFeatureDisabled]);
    }
}

// @spec: file-kind.use-each-other compile.source-kind compile.modules file-kind.host-passes-kind
#[test]
fn kinds_can_be_mixed_in_one_compilation() {
    let core = "pub fn twice(n: int) -> int {\n  return n * 2\n}\n";
    let script = "use util\nlabel start {\n  ${util::twice(2)}\n}\n";
    let (program, warnings) = yomi_core::compile(
        &[Source::script("main", script), Source::core("util", core)],
        &registry(),
        &CompileOptions::default(),
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(program.labels_of("main"), ["start"]);
}

// @spec: cli-fmt.format-source cli-fmt.format-source-with
#[cfg(feature = "fmt")]
#[test]
fn format_source_keeps_the_at_marks_and_format_source_with_sets_them() {
    use yomi_core::tools::format::{FormatError, format_source, format_source_with};
    let messy = "\u{feff}fn double(n: int) -> int {\r\n  n*2\r\n}\r\n\r\nlabel start {\r\n  ui::say(\"a\")\r\n  @double(1)\r\n  end\r\n}\r\n";
    let sources = [Source::core("main", messy)];
    assert_eq!(
        format_source(&sources, "main").unwrap(),
        "\u{feff}fn double(n: int) -> int {\r\n    n * 2\r\n}\r\n\r\nlabel start {\r\n    ui::say(\"a\")\r\n    @double(1)\r\n    end\r\n}\r\n"
    );
    assert_eq!(
        format_source_with(&sources, "main", &registry(), &CompileOptions::default()).unwrap(),
        "\u{feff}fn double(n: int) -> int {\r\n    n * 2\r\n}\r\n\r\nlabel start {\r\n    @ui::say(\"a\")\r\n    double(1)\r\n    end\r\n}\r\n"
    );
    // What does not compile is formatted as `format_source` does
    let unknown = [Source::core(
        "main",
        "label start {\n  @nothing(1)\n  end\n}\n",
    )];
    assert_eq!(
        format_source_with(&unknown, "main", &registry(), &CompileOptions::default()).unwrap(),
        "label start {\n    @nothing(1)\n    end\n}\n"
    );
    let broken = [Source::core("main", "label start {\n  let = \n}\n")];
    assert!(matches!(
        format_source(&broken, "main"),
        Err(FormatError::Syntax(_))
    ));
    let frozen = [Source::new(
        SourceKind::Schema,
        "schema/v1.schema.yomi",
        "schema 1\n",
    )];
    assert!(matches!(
        format_source(&frozen, "schema/v1.schema.yomi"),
        Err(FormatError::Unverified)
    ));
}

#[cfg(not(feature = "unstable-dialect"))]
// @spec: dialect-embed.feature
#[test]
fn a_named_embedding_needs_the_dialect_feature_and_one_without_a_name_does_not() {
    let errs = yomi_core::compile(
        &[Source::core("main", "script table {\n  tea 3\n}\n")],
        &registry(),
        &CompileOptions::default(),
    )
    .unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].code, DiagCode::DialectFeatureDisabled);
    assert_eq!((errs[0].line, errs[0].col), (1, 1));
    assert_eq!(format!("{:?}", errs[0].args[0].1), "Str(\"table\")");
    yomi_core::compile(
        &[Source::core(
            "main",
            "script {\n  label start {\n    @ui::say(\"やあ\")\n  }\n}\n",
        )],
        &registry(),
        &CompileOptions::default(),
    )
    .unwrap();
}
