//! A store in a directory. It may be in a project that others wrote, so nothing is written through a symbolic link.

#![expect(
    clippy::disallowed_methods,
    reason = "the place of this crate that writes"
)]

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use yomi_core::FiberId;

use crate::{FiberWait, Group, RunId, RunKey, RunMeta, RunState, Store, Wait};

const VERSION: u32 = 2;

/// A store in a directory (section 12.8.2 of `spec/host/12-runs.md`): `group`, `runs/<group>/<seq>.save`,
/// `runs/<group>/<seq>.json`, `runs/<group>/<seq>.journal`, `runs/<group>/next_seq` and `persistent.bin`. File names never contain the run's name.
#[derive(Debug)]
pub struct DirStore {
    root: PathBuf,
    group: Group,
}

impl DirStore {
    /// Opens the directory (creating it if missing). A new store gets a default group with a random name.
    pub fn open(dir: impl AsRef<Path>) -> io::Result<Self> {
        Self::open_inner(dir.as_ref(), None)
    }

    /// Opens the directory. A new store gets `group` as its default group; an existing store with another default group is
    /// `io::ErrorKind::InvalidInput`.
    pub fn open_with_group(dir: impl AsRef<Path>, group: Group) -> io::Result<Self> {
        Self::open_inner(dir.as_ref(), Some(group))
    }

    fn open_inner(dir: &Path, wanted: Option<Group>) -> io::Result<Self> {
        fs::create_dir_all(dir.join("runs"))?;
        let file = dir.join("group");
        let group = match fs::read_to_string(&file) {
            Ok(text) => {
                let group = Group::new(text.trim_end_matches('\n'))
                    .map_err(|e| io::Error::new(ErrorKind::InvalidData, e.to_string()))?;
                if let Some(w) = wanted
                    && w != group
                {
                    return Err(io::Error::new(
                        ErrorKind::InvalidInput,
                        format!("the store's default group is {group}, not {w}"),
                    ));
                }
                group
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let group = match wanted {
                    Some(g) => g,
                    None => Group::random()?,
                };
                write_atomic(&file, group.as_str().as_bytes())?;
                group
            }
            Err(e) => return Err(e),
        };
        Ok(Self {
            root: dir.to_path_buf(),
            group,
        })
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.root
    }

    fn group_dir(&self, group: &Group) -> PathBuf {
        self.root.join("runs").join(group.as_str())
    }

    fn file(&self, key: &RunKey, ext: &str) -> PathBuf {
        self.group_dir(&key.group)
            .join(format!("{}.{ext}", key.seq))
    }
}

impl Store for DirStore {
    fn default_group(&self) -> &Group {
        &self.group
    }

    fn next_seq(&mut self, group: &Group) -> io::Result<u64> {
        let dir = self.group_dir(group);
        fs::create_dir_all(&dir)?;
        let file = dir.join("next_seq");
        let seq = match fs::read_to_string(&file) {
            Ok(text) => text.trim().parse::<u64>().map_err(|e| {
                io::Error::new(ErrorKind::InvalidData, format!("{}: {e}", file.display()))
            })?,
            Err(e) if e.kind() == ErrorKind::NotFound => 1,
            Err(e) => return Err(e),
        };
        write_atomic(&file, (seq + 1).to_string().as_bytes())?;
        Ok(seq)
    }

    fn list(&self) -> io::Result<Vec<RunMeta>> {
        let mut out = Vec::new();
        let mut groups: Vec<_> = fs::read_dir(self.root.join("runs"))?.collect::<Result<_, _>>()?;
        groups.sort_by_key(fs::DirEntry::file_name);
        for g in groups {
            if !g.file_type()?.is_dir() {
                continue;
            }
            let Some(group) = g.file_name().to_str().and_then(|n| Group::new(n).ok()) else {
                continue;
            };
            let mut files: Vec<_> = fs::read_dir(g.path())?.collect::<Result<_, _>>()?;
            files.sort_by_key(fs::DirEntry::file_name);
            for f in files {
                let name = f.file_name();
                let Some(seq) = name
                    .to_str()
                    .and_then(|n| n.strip_suffix(".json"))
                    .and_then(|n| n.parse::<u64>().ok())
                else {
                    continue;
                };
                let path = f.path();
                let bad = |msg: String| {
                    io::Error::new(ErrorKind::InvalidData, format!("{}: {msg}", path.display()))
                };
                let entry: Entry =
                    serde_json::from_slice(&fs::read(&path)?).map_err(|e| bad(e.to_string()))?;
                let meta = entry.into_meta().map_err(bad)?;
                if meta.key.group != group || meta.key.seq != seq {
                    return Err(bad(format!("the entry is for {}", meta.key)));
                }
                out.push(meta);
            }
        }
        Ok(out)
    }

    fn load(&self, key: &RunKey) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.file(key, "save")) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> io::Result<()> {
        fs::create_dir_all(self.group_dir(&meta.key.group))?;
        if let Some(bytes) = save {
            write_atomic(&self.file(&meta.key, "save"), bytes)?;
        }
        let json = serde_json::to_vec(&Entry::from_meta(meta)).map_err(io::Error::other)?;
        write_atomic(&self.file(&meta.key, "json"), &json)?;
        if save.is_none() {
            remove_if_exists(&self.file(&meta.key, "save"))?;
        }
        Ok(())
    }

    fn remove(&mut self, key: &RunKey) -> io::Result<()> {
        remove_if_exists(&self.file(key, "json"))?;
        remove_if_exists(&self.file(key, "save"))?;
        remove_if_exists(&self.file(key, "journal"))
    }

    fn append_journal(&mut self, key: &RunKey, lines: &[String]) -> io::Result<()> {
        fs::create_dir_all(self.group_dir(&key.group))?;
        let mut text = String::new();
        for l in lines {
            text.push_str(l);
            text.push('\n');
        }
        let file = self.file(key, "journal");
        if fs::symlink_metadata(&file).is_ok_and(|m| m.is_symlink()) {
            let message = format!("{}: a symbolic link is not written to", file.display());
            return Err(io::Error::new(ErrorKind::InvalidInput, message));
        }
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?;
        f.write_all(text.as_bytes())
    }

    fn load_journal(&self, key: &RunKey) -> io::Result<Option<String>> {
        match fs::read_to_string(self.file(key, "journal")) {
            // A last line cut off by a crash while writing is dropped
            Ok(mut text) => {
                let whole = text.rfind('\n').map_or(0, |i| i + 1);
                text.truncate(whole);
                Ok(Some(text))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn load_persistent(&self) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.root.join("persistent.bin")) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn save_persistent(&mut self, bytes: &[u8]) -> io::Result<()> {
        write_atomic(&self.root.join("persistent.bin"), bytes)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    // What a crash left, or a link that others put there
    remove_if_exists(Path::new(&tmp))?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?
        .write_all(bytes)?;
    fs::rename(&tmp, path)
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// An entry of the index as JSON (section 12.8.3 of `spec/host/12-runs.md`).
#[derive(Serialize, Deserialize)]
struct Entry {
    version: u32,
    id: String,
    group: String,
    seq: u64,
    saved_at: u64,
    state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait: Option<WaitsJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trace: Option<String>,
}

/// The waits of a run: a list of the flows' waits (an entry written before fibers holds one wait of the main flow).
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum WaitsJson {
    Flows(Vec<FiberWaitJson>),
    Main(WaitJson),
}

#[derive(Serialize, Deserialize)]
struct FiberWaitJson {
    #[serde(default)]
    fiber: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(flatten)]
    wait: WaitJson,
}

impl WaitsJson {
    fn from_waits(ws: &[FiberWait]) -> Self {
        WaitsJson::Flows(
            ws.iter()
                .map(|w| FiberWaitJson {
                    fiber: w.fiber.get(),
                    key: w.key.clone(),
                    wait: WaitJson::from_wait(&w.wait),
                })
                .collect(),
        )
    }

    fn into_waits(self) -> Vec<FiberWait> {
        match self {
            WaitsJson::Flows(ws) => ws
                .into_iter()
                .map(|w| FiberWait::new(FiberId::new(w.fiber), w.wait.into_wait()).with_key(w.key))
                .collect(),
            WaitsJson::Main(w) => vec![FiberWait::new(FiberId::MAIN, w.into_wait())],
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum WaitJson {
    Event {
        names: Vec<String>,
        deadline: Option<u64>,
    },
    Timer {
        deadline: u64,
    },
    Host {
        command: String,
        #[serde(default = "no_args")]
        args: serde_json::Value,
    },
}

/// The arguments of a host wait in an index written before they were kept.
fn no_args() -> serde_json::Value {
    serde_json::Value::Array(Vec::new())
}

impl WaitJson {
    fn from_wait(w: &Wait) -> Self {
        match w {
            Wait::Event { names, deadline } => WaitJson::Event {
                names: names.clone(),
                deadline: *deadline,
            },
            Wait::Timer { deadline } => WaitJson::Timer {
                deadline: *deadline,
            },
            Wait::Host { command, args } => WaitJson::Host {
                command: command.clone(),
                args: serde_json::from_str(args).unwrap_or_else(|_| no_args()),
            },
        }
    }

    fn into_wait(self) -> Wait {
        match self {
            WaitJson::Event { names, deadline } => Wait::Event { names, deadline },
            WaitJson::Timer { deadline } => Wait::Timer { deadline },
            WaitJson::Host { command, args } => Wait::Host {
                command,
                args: args.to_string(),
            },
        }
    }
}

impl Entry {
    fn from_meta(m: &RunMeta) -> Self {
        let (state, wait, reason, error) = match &m.state {
            RunState::Waiting(w) => ("waiting", Some(WaitsJson::from_waits(w)), None, None),
            RunState::Ended => ("ended", None, None, None),
            RunState::Quarantined { reason } => ("quarantined", None, Some(reason.clone()), None),
            RunState::Failed { error, wait } => (
                "failed",
                wait.as_deref().map(WaitsJson::from_waits),
                None,
                Some(error.clone()),
            ),
        };
        Entry {
            version: VERSION,
            id: m.id.as_str().to_string(),
            group: m.key.group.as_str().to_string(),
            seq: m.key.seq,
            saved_at: m.saved_at,
            state: state.to_string(),
            wait,
            reason,
            error,
            trace: m.trace.clone(),
        }
    }

    fn into_meta(self) -> Result<RunMeta, String> {
        if self.version != 1 && self.version != VERSION {
            return Err(format!("unknown version {}", self.version));
        }
        let id = RunId::new(self.id).map_err(|e| e.to_string())?;
        let group = Group::new(self.group).map_err(|e| e.to_string())?;
        let missing = |key: &str| format!("missing {key:?} for state {:?}", self.state);
        let state = match self.state.as_str() {
            "waiting" => {
                let waits = self.wait.ok_or_else(|| missing("wait"))?.into_waits();
                if waits.is_empty() {
                    return Err(missing("wait"));
                }
                RunState::Waiting(waits)
            }
            "ended" => RunState::Ended,
            "quarantined" => RunState::Quarantined {
                reason: self.reason.ok_or_else(|| missing("reason"))?,
            },
            "failed" => RunState::Failed {
                error: self.error.ok_or_else(|| missing("error"))?,
                wait: self.wait.map(WaitsJson::into_waits),
            },
            other => return Err(format!("unknown state {other:?}")),
        };
        Ok(RunMeta::new(
            id,
            RunKey {
                group,
                seq: self.seq,
            },
            state,
            self.saved_at,
        )
        .with_trace(self.trace))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    // @spec: runs-dir-store.no-links
    #[test]
    fn nothing_is_written_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("kept");
        fs::write(&kept, "kept").unwrap();
        let mut store = DirStore::open(dir.path().join("store")).unwrap();
        let group = store.default_group().clone();
        let key = RunKey {
            group: group.clone(),
            seq: 1,
        };
        let root = dir.path().join("store");
        fs::create_dir_all(store.group_dir(&group)).unwrap();
        for file in [
            root.join("persistent.bin"),
            root.join("persistent.bin.tmp"),
            store.group_dir(&group).join("next_seq.tmp"),
            store.file(&key, "journal"),
        ] {
            std::os::unix::fs::symlink(&kept, file).unwrap();
        }
        store.save_persistent(b"new").unwrap();
        assert_eq!(store.next_seq(&group).unwrap(), 1);
        let refused = store.append_journal(&key, &["line".to_string()]);
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidInput);
        assert_eq!(fs::read_to_string(&kept).unwrap(), "kept");
        assert_eq!(store.load_persistent().unwrap().unwrap(), b"new");
    }
}
