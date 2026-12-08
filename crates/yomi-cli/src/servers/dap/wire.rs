//! The DAP wire format: reading messages with `Content-Length` headers and writing responses and events.

use super::*;

/// A message read from standard input, or why it could not be read.
pub(super) type Incoming = Result<Json, String>;

/// Reads one `Content-Length` framed message. `Ok(None)` at the end of the input.
pub(super) fn read_message<R: BufRead>(r: &mut R) -> Result<Option<Json>, String> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("bad Content-Length: {value}"))?,
            );
        }
    }
    let length = length.ok_or("missing Content-Length")?;
    let mut body = vec![0; length];
    r.read_exact(&mut body).map_err(|e| e.to_string())?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|e| e.to_string())
}

pub(super) fn spawn_reader<R: Read + Send + 'static>(input: R) -> Receiver<Incoming> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = io::BufReader::new(input);
        loop {
            match read_message(&mut reader) {
                Ok(Some(m)) => {
                    if tx.send(Ok(m)).is_err() {
                        return;
                    }
                }
                Ok(None) => return,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            }
        }
    });
    rx
}

/// Writes framed messages and numbers them.
pub(super) struct Io<O> {
    pub(super) out: O,
    pub(super) seq: i64,
}

impl<O: Write> Io<O> {
    pub(super) fn send(&mut self, mut message: Json) -> io::Result<()> {
        self.seq += 1;
        message["seq"] = json!(self.seq);
        let body = serde_json::to_vec(&message)?;
        write!(self.out, "Content-Length: {}\r\n\r\n", body.len())?;
        self.out.write_all(&body)?;
        self.out.flush()
    }

    pub(super) fn respond(
        &mut self,
        request: &Json,
        result: Result<Json, String>,
    ) -> io::Result<()> {
        let mut m = json!({
            "type": "response",
            "request_seq": request["seq"],
            "command": request["command"],
        });
        match result {
            Ok(body) => {
                m["success"] = json!(true);
                m["body"] = body;
            }
            Err(message) => {
                m["success"] = json!(false);
                m["message"] = json!(message);
            }
        }
        self.send(m)
    }

    pub(super) fn event(&mut self, name: &str, body: Json) -> io::Result<()> {
        self.send(json!({ "type": "event", "event": name, "body": body }))
    }

    pub(super) fn output(&mut self, category: &str, text: &str) -> io::Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        self.event("output", json!({ "category": category, "output": text }))
    }
}
