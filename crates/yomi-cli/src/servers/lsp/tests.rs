//! Unit tests of the LSP main loop: bursts of changes are published once, and requests see the latest text.

use std::path::Path;
use std::time::{Duration, Instant};

use lingokit::Localizer;
use lsp_server::{Connection, Message, Notification, Request, RequestId};
use serde_json::{Value, json};

use super::projects::Projects;
use super::serve;
use super::uri::path_to_uri;

const FINE: &str = "label start {\n  end\n}\n";
const BROKEN: &str = "label start {\n  call nowhere()\n}\n";

fn uri_of(path: &Path) -> String {
    path_to_uri(path).expect("a file URI").as_str().to_string()
}

fn open(uri: &str, text: &str) -> Message {
    Message::Notification(Notification::new(
        "textDocument/didOpen".into(),
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    ))
}

fn change(uri: &str, version: i32, text: &str) -> Message {
    Message::Notification(Notification::new(
        "textDocument/didChange".into(),
        json!({
            "textDocument": { "uri": uri, "version": version },
            "contentChanges": [{ "text": text }],
        }),
    ))
}

/// Starts the server loop on a thread, rooted at `root`; the messages already sent are queued before it starts.
fn start(root: &Path, server: Connection) -> std::thread::JoinHandle<()> {
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        let loc = Localizer::only(&crate::LOCALES, "en");
        let mut projects = Projects::new(Some(root), None, loc);
        serve(&server, &mut projects);
    })
}

fn is_diagnostics_of(m: &Message, uri: &str) -> Option<Value> {
    match m {
        Message::Notification(n)
            if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == uri =>
        {
            Some(n.params["diagnostics"].clone())
        }
        _ => None,
    }
}

fn next(client: &Connection) -> Message {
    client
        .receiver
        .recv_timeout(Duration::from_secs(30))
        .expect("the server answers")
}

#[test]
fn burst_of_changes_is_published_once_with_the_last_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let uri = uri_of(&root.join("main.yomi"));
    let (server, client) = Connection::memory();
    client.sender.send(open(&uri, FINE)).unwrap();
    for v in 2..=20 {
        let text = if v % 2 == 0 { FINE } else { BROKEN };
        client.sender.send(change(&uri, v, text)).unwrap();
    }
    client.sender.send(change(&uri, 21, BROKEN)).unwrap();
    let handle = start(&root, server);

    let diags = loop {
        if let Some(d) = is_diagnostics_of(&next(&client), &uri) {
            break d;
        }
    };
    assert_eq!(diags[0]["range"]["start"]["line"], 1, "{diags}");

    let Connection { sender, receiver } = client;
    drop(sender);
    handle.join().unwrap();
    let more = receiver
        .try_iter()
        .filter(|m| is_diagnostics_of(m, &uri).is_some())
        .count();
    assert_eq!(more, 0, "the burst is published once");
}

#[test]
fn request_after_changes_sees_the_latest_text_without_waiting_for_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let uri = uri_of(&root.join("main.yomi"));
    let (server, client) = Connection::memory();
    client.sender.send(open(&uri, FINE)).unwrap();
    client
        .sender
        .send(change(
            &uri,
            2,
            "label start {\n  end\n}\n\nlabel later {\n  end\n}\n",
        ))
        .unwrap();
    client
        .sender
        .send(Message::Request(Request::new(
            RequestId::from(1),
            "textDocument/documentSymbol".into(),
            json!({ "textDocument": { "uri": uri } }),
        )))
        .unwrap();
    let handle = start(&root, server);

    let response = loop {
        match next(&client) {
            Message::Response(r) => break r,
            m => assert!(
                is_diagnostics_of(&m, &uri).is_none(),
                "the request is answered before the queued edits are published"
            ),
        }
    };
    let symbols = response.response_result.expect("symbols").to_string();
    assert!(symbols.contains("later"), "{symbols}");

    // The diagnostics still come afterwards
    loop {
        if is_diagnostics_of(&next(&client), &uri).is_some() {
            break;
        }
    }
    drop(client);
    handle.join().unwrap();
}

#[test]
fn diagnostics_are_published_while_changes_keep_coming() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let uri = uri_of(&root.join("main.yomi"));
    let (server, client) = Connection::memory();
    client.sender.send(open(&uri, FINE)).unwrap();
    let handle = start(&root, server);

    let started = Instant::now();
    let mut published = false;
    let mut v = 2;
    while started.elapsed() < super::MAX_WAIT * 3 && !published {
        client.sender.send(change(&uri, v, FINE)).unwrap();
        v += 1;
        std::thread::sleep(super::QUIET / 4);
        published = client
            .receiver
            .try_iter()
            .any(|m| is_diagnostics_of(&m, &uri).is_some());
    }
    assert!(published, "a stream of edits still gets diagnostics");
    drop(client);
    handle.join().unwrap();
}

// @spec: lsp.internal-error
#[test]
fn a_panic_in_a_handler_is_caught_and_the_loop_goes_on() {
    assert_eq!(super::guarded(|| 1), Some(1));
    let caught: Option<i32> = super::guarded(|| panic!("a bug for the test"));
    assert_eq!(caught, None);
    // The next call runs as usual
    assert_eq!(super::guarded(|| 2), Some(2));
}
