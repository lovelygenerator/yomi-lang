//! `yomi lsp` (a Language Server that talks over standard input and output).
//!
//! Diagnostics, completion, definition, references, hover, signature help, inlay hints, formatting. Scripts are analyzed as one unit: all `.yomi` under the
//! workspace root (module names follow the same rules as `yomi run`). Synchronization is full text.

mod contracts;
mod projects;
mod text;
mod uri;
mod workspace;

use std::str::FromStr;
use std::time::{Duration, Instant};

use lingokit::{FluentArgs, Localizer};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    CompletionOptions, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, DidSaveTextDocumentParams, DocumentHighlightParams,
    DocumentSymbolParams, GotoDefinitionParams, HoverProviderCapability, OneOf,
    PublishDiagnosticsParams, ReferenceParams, RenameOptions, RenameParams, ServerCapabilities,
    TextDocumentPositionParams, TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
    WorkspaceSymbolParams,
};
use serde_json::Value;
use yomi_core::Registry;

use projects::Projects;
use uri::{path_to_uri, uri_to_path};

/// Why a request failed: the JSON-RPC error code and the message.
type Failure = (ErrorCode, String);

/// Handles a request and returns the result (JSON).
fn handle_request(projects: &mut Projects, method: &str, params: Value) -> Result<Value, Failure> {
    use lsp_types::{CompletionParams, HoverParams};
    let loc = projects.loc();
    let bad = |e: serde_json::Error| (ErrorCode::InvalidParams, invalid_params(&loc, &e));
    let path_of = |uri: &Uri| {
        uri_to_path(uri).ok_or_else(|| {
            let mut args = FluentArgs::new();
            args.set("uri", uri.as_str().to_string());
            (
                ErrorCode::InvalidParams,
                loc.fmt("lsp-error-not-file-uri", Some(&args)),
            )
        })
    };
    match method {
        "textDocument/completion" => {
            let p: CompletionParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.completion(&path, at.position)).map_err(|e| internal(&loc, &e))
        }
        "textDocument/hover" => {
            let p: HoverParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position_params;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.hover(&path, at.position)).map_err(|e| internal(&loc, &e))
        }
        "textDocument/definition" => {
            let p: GotoDefinitionParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position_params;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.definition(&path, at.position)).map_err(|e| internal(&loc, &e))
        }
        "textDocument/references" => {
            let p: ReferenceParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.references(&path, at.position, p.context.include_declaration))
                .map_err(|e| internal(&loc, &e))
        }
        "textDocument/prepareRename" => {
            let p: TextDocumentPositionParams = serde_json::from_value(params).map_err(bad)?;
            let path = path_of(&p.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.prepare_rename(&path, p.position))
                .map_err(|e| internal(&loc, &e))
        }
        "textDocument/rename" => {
            let p: RenameParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(
                ws.rename(&path, at.position, &p.new_name)
                    .map_err(|m| (ErrorCode::RequestFailed, m))?,
            )
            .map_err(|e| internal(&loc, &e))
        }
        "textDocument/documentHighlight" => {
            let p: DocumentHighlightParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position_params;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.highlights(&path, at.position)).map_err(|e| internal(&loc, &e))
        }
        "textDocument/documentSymbol" => {
            let p: DocumentSymbolParams = serde_json::from_value(params).map_err(bad)?;
            let path = path_of(&p.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.document_symbols(&path)).map_err(|e| internal(&loc, &e))
        }
        "textDocument/codeAction" => {
            let p: lsp_types::CodeActionParams = serde_json::from_value(params).map_err(bad)?;
            let path = path_of(&p.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.code_actions_in(&path, p.range, &p.context.diagnostics))
                .map_err(|e| internal(&loc, &e))
        }
        "textDocument/signatureHelp" => {
            let p: lsp_types::SignatureHelpParams = serde_json::from_value(params).map_err(bad)?;
            let at = p.text_document_position_params;
            let path = path_of(&at.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.signature_help(&path, at.position))
                .map_err(|e| internal(&loc, &e))
        }
        "textDocument/inlayHint" => {
            let p: lsp_types::InlayHintParams = serde_json::from_value(params).map_err(bad)?;
            let path = path_of(&p.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.inlay_hints(&path, p.range.start.line, p.range.end.line))
                .map_err(|e| internal(&loc, &e))
        }
        "textDocument/formatting" => {
            let p: lsp_types::DocumentFormattingParams =
                serde_json::from_value(params).map_err(bad)?;
            let path = path_of(&p.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.formatting(&path)).map_err(|e| internal(&loc, &e))
        }
        "textDocument/semanticTokens/full" => {
            let p: lsp_types::SemanticTokensParams = serde_json::from_value(params).map_err(bad)?;
            let path = path_of(&p.text_document.uri)?;
            let ws = projects.for_path(&path);
            serde_json::to_value(ws.semantic_tokens(&path)).map_err(|e| internal(&loc, &e))
        }
        "workspace/symbol" => {
            let p: WorkspaceSymbolParams = serde_json::from_value(params).map_err(bad)?;
            serde_json::to_value(projects.workspace_symbols(&p.query))
                .map_err(|e| internal(&loc, &e))
        }
        _ => {
            let mut args = FluentArgs::new();
            args.set("method", method.to_string());
            Err((
                ErrorCode::MethodNotFound,
                loc.fmt("lsp-error-unknown-method", Some(&args)),
            ))
        }
    }
}

fn invalid_params(loc: &Localizer, e: &serde_json::Error) -> String {
    let mut args = FluentArgs::new();
    args.set("reason", e.to_string());
    loc.fmt("lsp-error-invalid-params", Some(&args))
}

fn internal(loc: &Localizer, e: &dyn std::fmt::Display) -> Failure {
    let mut args = FluentArgs::new();
    args.set("reason", e.to_string());
    (
        ErrorCode::InternalError,
        loc.fmt("lsp-error-internal", Some(&args)),
    )
}

/// Runs `f`, turning a panic (a bug) into `None` so that one request does not end the session. The panic's message is
/// written to standard error by the default hook.
fn guarded<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// Handles a notification. `true` if diagnostics should be sent again.
fn handle_notification(projects: &mut Projects, method: &str, params: Value) -> bool {
    match method {
        "textDocument/didOpen" => {
            let Ok(p) = serde_json::from_value::<DidOpenTextDocumentParams>(params) else {
                return false;
            };
            let Some(path) = uri_to_path(&p.text_document.uri) else {
                return false;
            };
            projects.set_document(path, p.text_document.text);
            true
        }
        "textDocument/didChange" => {
            let Ok(p) = serde_json::from_value::<DidChangeTextDocumentParams>(params) else {
                return false;
            };
            let Some(path) = uri_to_path(&p.text_document.uri) else {
                return false;
            };
            // Synchronization is full text, so the last change is the whole content
            match p.content_changes.into_iter().last() {
                Some(change) => {
                    projects.set_document(path, change.text);
                    true
                }
                None => false,
            }
        }
        "textDocument/didClose" => {
            let Ok(p) = serde_json::from_value::<DidCloseTextDocumentParams>(params) else {
                return false;
            };
            if let Some(path) = uri_to_path(&p.text_document.uri) {
                projects.close_document(&path);
            }
            true
        }
        "textDocument/didSave" => {
            let saved = serde_json::from_value::<DidSaveTextDocumentParams>(params)
                .ok()
                .and_then(|p| uri_to_path(&p.text_document.uri));
            projects.changed_on_disk(saved.as_deref());
            true
        }
        "workspace/didChangeWatchedFiles" => {
            let changes = serde_json::from_value::<lsp_types::DidChangeWatchedFilesParams>(params)
                .map(|p| p.changes)
                .unwrap_or_default();
            if changes.is_empty() {
                projects.changed_on_disk(None);
            }
            for c in changes {
                projects.changed_on_disk(uri_to_path(&c.uri).as_deref());
            }
            true
        }
        _ => false,
    }
}

/// Sends the diagnostics of all files to the client.
fn publish(connection: &Connection, projects: &mut Projects) {
    for (path, diagnostics) in projects.diagnostics() {
        let Some(uri) = path_to_uri(&path) else {
            continue;
        };
        let params = PublishDiagnosticsParams {
            uri,
            diagnostics,
            version: None,
        };
        let note = Notification::new(
            "textDocument/publishDiagnostics".to_string(),
            serde_json::to_value(params).expect("書き出せる"),
        );
        let _ = connection.sender.send(Message::Notification(note));
    }
}

fn capabilities() -> Value {
    let caps = ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(vec![".".into(), "@".into(), ":".into(), "\"".into()]),
            ..CompletionOptions::default()
        }),
        signature_help_provider: Some(lsp_types::SignatureHelpOptions {
            trigger_characters: Some(vec!["(".into(), ",".into()]),
            ..Default::default()
        }),
        inlay_hint_provider: Some(OneOf::Left(true)),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        references_provider: Some(OneOf::Left(true)),
        document_highlight_provider: Some(OneOf::Left(true)),
        document_symbol_provider: Some(OneOf::Left(true)),
        document_formatting_provider: Some(OneOf::Left(true)),
        semantic_tokens_provider: Some(
            lsp_types::SemanticTokensServerCapabilities::SemanticTokensOptions(
                lsp_types::SemanticTokensOptions {
                    legend: lsp_types::SemanticTokensLegend {
                        token_types: workspace::SEMANTIC_TOKEN_TYPES
                            .iter()
                            .map(|t| lsp_types::SemanticTokenType::new(t))
                            .collect(),
                        token_modifiers: Vec::new(),
                    },
                    full: Some(lsp_types::SemanticTokensFullOptions::Bool(true)),
                    ..Default::default()
                },
            ),
        ),
        code_action_provider: Some(lsp_types::CodeActionProviderCapability::Options(
            lsp_types::CodeActionOptions {
                code_action_kinds: Some(vec![
                    lsp_types::CodeActionKind::QUICKFIX,
                    lsp_types::CodeActionKind::REFACTOR_REWRITE,
                    lsp_types::CodeActionKind::new(workspace::ASSIGN_IDS_KIND),
                ]),
                ..Default::default()
            },
        )),
        workspace_symbol_provider: Some(OneOf::Left(true)),
        rename_provider: Some(OneOf::Right(RenameOptions {
            prepare_provider: Some(true),
            work_done_progress_options: Default::default(),
        })),
        ..ServerCapabilities::default()
    };
    serde_json::to_value(caps).expect("書き出せる")
}

/// The workspace root, from the client's initialization parameters.
fn root_of(init: &Value) -> Option<std::path::PathBuf> {
    let from = |v: &Value| {
        v.as_str()
            .and_then(|s| Uri::from_str(s).ok())
            .and_then(|u| uri_to_path(&u))
    };
    init["workspaceFolders"]
        .get(0)
        .and_then(|f| from(&f["uri"]))
        .or_else(|| from(&init["rootUri"]))
}

/// How long the diagnostics wait after a notification for the next one, so that a burst of edits is analyzed once.
const QUIET: Duration = Duration::from_millis(100);

/// The longest the diagnostics wait while notifications keep coming.
const MAX_WAIT: Duration = Duration::from_secs(1);

/// `yomi lsp`. Runs until the client asks to exit or the connection closes.
pub fn run(loc: Localizer, registry: Option<Registry>) -> i32 {
    let (connection, io_threads) = Connection::stdio();
    let init = match connection.initialize(capabilities()) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let mut projects = Projects::new(root_of(&init), registry, loc);
    serve(&connection, &mut projects);
    drop(connection);
    let _ = io_threads.join();
    0
}

/// Handles messages until the client asks to exit or the connection closes.
///
/// Requests are answered at once, from the text of every notification received before them. Diagnostics are sent
/// once the notifications stop for `QUIET` (or `MAX_WAIT` after the first one not yet published), so a burst of edits
/// is analyzed once.
fn serve(connection: &Connection, projects: &mut Projects) {
    let mut pending: Option<Instant> = None;
    loop {
        let msg = match pending {
            None => match connection.receiver.recv() {
                Ok(m) => m,
                Err(_) => break,
            },
            Some(since) => {
                let wait = QUIET.min(MAX_WAIT.saturating_sub(since.elapsed()));
                match connection.receiver.recv_timeout(wait) {
                    Ok(m) => m,
                    Err(e) if e.is_timeout() => {
                        publish_guarded(connection, projects);
                        pending = None;
                        continue;
                    }
                    Err(_) => break,
                }
            }
        };
        match msg {
            Message::Request(req) => {
                if connection.handle_shutdown(&req).unwrap_or(true) {
                    break;
                }
                let Request { id, method, params } = req;
                let resp = match guarded(|| handle_request(projects, &method, params)) {
                    Some(Ok(v)) => Response::new_ok(id, v),
                    Some(Err((code, message))) => Response::new_err(id, code as i32, message),
                    None => {
                        // The state may be half updated: analyze the files again from their text
                        projects.reset_analysis();
                        let message = projects.loc().fmt("lsp-error-panic", None);
                        Response::new_err(id, ErrorCode::InternalError as i32, message)
                    }
                };
                let _ = connection.sender.send(Message::Response(resp));
            }
            Message::Notification(note) => {
                match guarded(|| handle_notification(projects, &note.method, note.params)) {
                    Some(true) => {
                        pending.get_or_insert_with(Instant::now);
                    }
                    Some(false) => {}
                    None => projects.reset_analysis(),
                }
            }
            Message::Response(_) => {}
        }
        if pending.is_some_and(|since| since.elapsed() >= MAX_WAIT) {
            publish_guarded(connection, projects);
            pending = None;
        }
    }
}

fn publish_guarded(connection: &Connection, projects: &mut Projects) {
    if guarded(|| publish(connection, projects)).is_none() {
        projects.reset_analysis();
    }
}

#[cfg(test)]
mod tests;
