//! The text table tools (`texts_check`, `texts_template`, `texts_update`, `texts_entries`). Their doc comments are the tool descriptions.

use super::*;

#[tool_router(router = texts_router, vis = "pub")]
impl Server {
    /// Check a text table (localization) against a yomi script: missing, unused and stale translations, and numbers in
    /// translations that exceed the `${expr}` of the original
    #[tool(name = "texts_check")]
    async fn texts_check(
        &self,
        Parameters(p): Parameters<TextsTableParams>,
    ) -> Result<Json<TextsCheckResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let (table, _) = self.table_of(&p.table, &p.table_path)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsCheckResult {
                    issues: Vec::new(),
                    errors: 0,
                    warnings: 0,
                    diagnostics,
                }));
            }
        };
        let issues: Vec<TextIssueItem> = table
            .check(&program)
            .iter()
            .map(|i| TextIssueItem {
                severity: severity_name(i.severity).into(),
                code: i.kind.code().into(),
                key: i.key.clone(),
                message: crate::diag::text_issue_message(&self.loc, i),
            })
            .collect();
        let errors = issues.iter().filter(|i| i.severity == "error").count() as u32;
        Ok(Json(TextsCheckResult {
            warnings: issues.len() as u32 - errors,
            errors,
            issues,
            diagnostics: Vec::new(),
        }))
    }

    /// Make a template text table (localization) from a yomi script: every body with its original as the value
    #[tool(name = "texts_template")]
    async fn texts_template(
        &self,
        Parameters(p): Parameters<TextsTemplateParams>,
    ) -> Result<Json<TextsTemplateResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsTemplateResult {
                    table: String::new(),
                    diagnostics,
                }));
            }
        };
        let language = p.language.unwrap_or_default();
        let mut table = yomi_core::TextTable::template(&program, language.clone());
        if p.keys_only.unwrap_or(false) {
            let mut keys = yomi_core::TextTable::new(language);
            for (key, _) in table.iter() {
                let added = match table.source(key) {
                    Some(source) => keys.insert_with_source(key, "", source),
                    None => keys.insert(key, ""),
                };
                added.map_err(|e| {
                    let reason = crate::diag::text_error_message(&self.loc, &e);
                    self.invalid("mcp-error-table", &[("reason", reason)])
                })?;
            }
            table = keys;
        }
        Ok(Json(TextsTemplateResult {
            table: table.to_file(),
            diagnostics: Vec::new(),
        }))
    }

    /// Rewrite a text table (localization) to match a yomi script: move the translations of edited bodies to their new
    /// keys and add the missing bodies with their originals. Returns the new table; nothing is written
    #[tool(name = "texts_update")]
    async fn texts_update(
        &self,
        Parameters(p): Parameters<TextsTableParams>,
    ) -> Result<Json<TextsUpdateResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let (table, text) = self.table_of(&p.table, &p.table_path)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsUpdateResult {
                    table: String::new(),
                    moved: Vec::new(),
                    added: Vec::new(),
                    kept: 0,
                    changed: false,
                    diagnostics,
                }));
            }
        };
        let (updated, report) = table.update(&program);
        let new_text = updated.to_file();
        Ok(Json(TextsUpdateResult {
            changed: new_text != text,
            table: new_text,
            moved: report
                .moved
                .into_iter()
                .map(|(old, new)| MovedKey { old, new })
                .collect(),
            added: report.added,
            kept: report.kept.len() as u32,
            diagnostics: Vec::new(),
        }))
    }

    /// List the bodies of a yomi script with their keys, originals, translations in a text table and states (missing,
    /// stale, ok), to ask for translations
    #[tool(name = "texts_entries")]
    async fn texts_entries(
        &self,
        Parameters(p): Parameters<TextsTableParams>,
    ) -> Result<Json<TextsEntriesResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let (table, _) = self.table_of(&p.table, &p.table_path)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsEntriesResult {
                    language: table.language().to_string(),
                    entries: Vec::new(),
                    unused: Vec::new(),
                    diagnostics,
                }));
            }
        };
        let issues = table.check(&program);
        let with = |code: &str| -> std::collections::HashSet<&str> {
            issues
                .iter()
                .filter(|i| i.kind.code() == code)
                .map(|i| i.key.as_str())
                .collect()
        };
        let (missing, stale) = (with("missing"), with("stale"));
        let template = yomi_core::TextTable::template(&program, "");
        let entries = template
            .iter()
            .map(|(key, source)| TextEntry {
                key: key.to_string(),
                source: source.to_string(),
                translation: if missing.contains(key) {
                    None
                } else {
                    table.get(key).map(str::to_string)
                },
                status: if missing.contains(key) {
                    "missing"
                } else if stale.contains(key) {
                    "stale"
                } else {
                    "ok"
                }
                .into(),
            })
            .collect();
        Ok(Json(TextsEntriesResult {
            language: table.language().to_string(),
            entries,
            unused: issues
                .iter()
                .filter(|i| i.kind.code() == "unused")
                .map(|i| i.key.clone())
                .collect(),
            diagnostics: Vec::new(),
        }))
    }
}
