//! Waits and calls that stop written in the heads of statements, and how the formatter keeps them.

use super::*;

const WAIT_FORMS: &str = "\
struct Post { rx: Receiver<int> }

label feed(tx: Sender<int>) -> int {
  defer tx.close()
  for i in 1..=2 {
    out f${i}
    tx.send(i)
  }
  return 9
}

label sum(a: Fiber<int>, b: Fiber<int>) -> Result<int, JoinError> {
  let x = a.join()?
  b.join()?
  return Ok(x)
}

label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let post = Post { rx }
  let f = spawn feed(tx)
  while let Some(v) = {recv post.rx} {
    out v${v}
  }
  let fs = [f]
  match {join fs[0]} {
    Ok(n) => {
      out m${n}
    }
    Err(_) => {}
  }
  let g = spawn feed(tx)
  g.cancel()
  if let Ok(n) = {join g} {
    out never${n}
  } else if let Ok(n) = {join f} {
    out e${n}
  }
  let Ok(n) = {join f} else {
    end
  }
  let last = {join f}
  let none = call sum(f, g)
  out l${last.unwrap_or(0) + n} ${none.is_err()}
  select {
    let r = {join f} => out s${r.unwrap_or(0)}
  }
}
";

/// `WAIT_FORMS` with the waits written before their target, or as methods.
fn wait_forms(prefix: bool) -> String {
    let mut out = WAIT_FORMS.to_string();
    for (place, word) in [
        ("post.rx", "recv"),
        ("fs[0]", "join"),
        ("g", "join"),
        ("f", "join"),
    ] {
        let to = if prefix {
            format!("{word} {place}")
        } else {
            format!("{place}.{word}()")
        };
        out = out.replace(&format!("{{{word} {place}}}"), &to);
    }
    out
}

// @spec: wait.prefix-form
#[test]
fn waits_written_before_their_target_compile_to_the_same_code() {
    let (a, b) = (
        compile_ok(&wait_forms(true)),
        compile_ok(&wait_forms(false)),
    );
    assert_eq!(a.labels.len(), b.labels.len());
    for (x, y) in a.labels.iter().zip(&b.labels) {
        assert_eq!(format!("{:?}", x.reg), format!("{:?}", y.reg));
        assert_eq!(format!("{:?}", x.calls), format!("{:?}", y.calls));
    }
}
