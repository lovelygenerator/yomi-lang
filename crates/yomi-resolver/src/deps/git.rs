//! Taking git dependencies with the system `git` command.
//!
//! Each repository is fetched into a bare repository `git/db/<name>-<hash of the URL>`, and each commit is checked out
//! once into `git/checkouts/<name>-<hash>/<commit>`, which is never changed afterwards.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::project::GitRef;

/// Why a git dependency could not be taken.
#[derive(Debug)]
pub enum Error {
    /// The commit is not here and the network may not be used.
    Offline,
    /// `git` failed (the reason is its message).
    Failed(String),
}

/// The marker written into a finished checkout.
const DONE: &str = ".yomi-checkout";

/// Finds the commit of `reference` (or uses `pinned`, the commit in the lock file) and checks it out. Returns the
/// commit and the directory of the checkout.
pub fn checkout(
    home: &Path,
    name: &str,
    url: &str,
    reference: &GitRef,
    pinned: Option<&str>,
    offline: bool,
) -> Result<(String, PathBuf), Error> {
    let key = format!("{name}-{:016x}", fnv1a(url.as_bytes()));
    let db = home.join("git").join("db").join(&key);
    if let Some(commit) = pinned {
        let dir = checkout_dir(home, &key, commit);
        if dir.join(DONE).is_file() {
            return Ok((commit.to_string(), dir));
        }
    }
    if !db.join("HEAD").is_file() {
        if offline {
            return Err(Error::Offline);
        }
        std::fs::create_dir_all(&db).map_err(|e| Error::Failed(e.to_string()))?;
        git(&db, &["init", "--bare", "--quiet"])?;
    }
    let commit = match pinned {
        Some(c) => {
            if !has_commit(&db, c) {
                if offline {
                    return Err(Error::Offline);
                }
                fetch(&db, url, reference)?;
                if !has_commit(&db, c) {
                    let _ = git(&db, &["fetch", "--quiet", "--force", url, c]);
                }
            }
            if !has_commit(&db, c) {
                return Err(Error::Failed(format!("commit {c} is not in {url}")));
            }
            c.to_string()
        }
        None => {
            if !offline {
                fetch(&db, url, reference)?;
            }
            let spec = match reference {
                GitRef::Tag(t) => format!("refs/tags/{t}^{{commit}}"),
                GitRef::Rev(r) => format!("{r}^{{commit}}"),
            };
            match git(&db, &["rev-parse", "--verify", "--quiet", &spec]) {
                Ok(c) => c.trim().to_string(),
                Err(_) if offline => return Err(Error::Offline),
                Err(_) => {
                    return Err(Error::Failed(format!(
                        "{} is not in {url}",
                        reference.query()
                    )));
                }
            }
        }
    };
    let dir = checkout_dir(home, &key, &commit);
    if !dir.join(DONE).is_file() {
        let tmp = dir.with_extension(format!("tmp{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(|e| Error::Failed(e.to_string()))?;
        let tmp_text = tmp.to_string_lossy().into_owned();
        let db_text = db.to_string_lossy().into_owned();
        git(
            &tmp,
            &[
                &format!("--git-dir={db_text}"),
                &format!("--work-tree={tmp_text}"),
                "-c",
                "core.bare=false",
                "read-tree",
                &commit,
            ],
        )?;
        let index = db.join("index");
        git(
            &tmp,
            &[
                &format!("--git-dir={db_text}"),
                &format!("--work-tree={tmp_text}"),
                "-c",
                "core.bare=false",
                "checkout-index",
                "--all",
                "--force",
            ],
        )?;
        let _ = std::fs::remove_file(index);
        std::fs::write(tmp.join(DONE), &commit).map_err(|e| Error::Failed(e.to_string()))?;
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&tmp, &dir).map_err(|e| Error::Failed(e.to_string()))?;
    }
    Ok((commit, dir))
}

fn checkout_dir(home: &Path, key: &str, commit: &str) -> PathBuf {
    home.join("git")
        .join("checkouts")
        .join(key)
        .join(&commit[..commit.len().min(12)])
}

fn fetch(db: &Path, url: &str, reference: &GitRef) -> Result<(), Error> {
    let tag;
    let specs: Vec<&str> = match reference {
        GitRef::Tag(t) => {
            tag = format!("+refs/tags/{t}:refs/tags/{t}");
            vec![tag.as_str()]
        }
        GitRef::Rev(_) => vec!["+refs/heads/*:refs/heads/*", "+refs/tags/*:refs/tags/*"],
    };
    let mut args = vec!["fetch", "--quiet", "--force", url];
    args.extend(specs);
    git(db, &args).map(|_| ())
}

fn has_commit(db: &Path, commit: &str) -> bool {
    git(db, &["cat-file", "-e", &format!("{commit}^{{commit}}")]).is_ok()
}

/// Runs `git -C dir args…` and returns its standard output.
fn git(dir: &Path, args: &[&str]) -> Result<String, Error> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Failed(format!("cannot run git: {e}")))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let message = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(Error::Failed(if message.is_empty() {
            format!("git {} failed", args.join(" "))
        } else {
            message
        }))
    }
}

/// FNV-1a (64 bits): a hash that stays the same across versions of Rust, for directory names.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
