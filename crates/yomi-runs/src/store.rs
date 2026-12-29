use std::collections::{BTreeMap, HashMap};
use std::io;

use crate::{Group, RunKey, RunMeta};

/// Where [`crate::Runs`] keeps the saves, the index and the persistent data.
pub trait Store: Send {
    /// The group `Runs::start` numbers runs in.
    fn default_group(&self) -> &Group;
    /// Returns the next number in `group` and records that it was used before returning (it never returns a number twice).
    fn next_seq(&mut self, group: &Group) -> io::Result<u64>;
    /// Every entry of the index. `io::ErrorKind::InvalidData` if the index cannot be read.
    fn list(&self) -> io::Result<Vec<RunMeta>>;
    /// The save of a run (`None` if there is none).
    fn load(&self, key: &RunKey) -> io::Result<Option<Vec<u8>>>;
    /// Writes the entry, and the save if `save` is `Some`. With `None`, removes the save.
    fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> io::Result<()>;
    /// Removes the entry and the save.
    fn remove(&mut self, key: &RunKey) -> io::Result<()>;
    /// The persistent data shared by all runs (`None` if never written).
    fn load_persistent(&self) -> io::Result<Option<Vec<u8>>>;
    /// Writes the persistent data.
    fn save_persistent(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Adds lines (JSON, without line breaks) to the end of the journal of a run. The default keeps nothing.
    fn append_journal(&mut self, key: &RunKey, lines: &[String]) -> io::Result<()> {
        let _ = (key, lines);
        Ok(())
    }
    /// The whole journal of a run, one entry per line (`None` if there is none). [`Store::remove`] removes it too; a run
    /// that ended keeps it.
    fn load_journal(&self, key: &RunKey) -> io::Result<Option<String>> {
        let _ = key;
        Ok(None)
    }
}

/// A store in memory, for tests and for runs that live only as long as the process.
#[derive(Debug, Clone)]
pub struct MemoryStore {
    group: Group,
    next: HashMap<Group, u64>,
    runs: BTreeMap<RunKey, (RunMeta, Option<Vec<u8>>)>,
    persistent: Option<Vec<u8>>,
    journals: HashMap<RunKey, String>,
}

impl MemoryStore {
    /// A store whose default group has a random name.
    pub fn new() -> io::Result<Self> {
        Ok(Self::with_group(Group::random()?))
    }

    /// A store whose default group is `group`.
    pub fn with_group(group: Group) -> Self {
        Self {
            group,
            next: HashMap::new(),
            runs: BTreeMap::new(),
            persistent: None,
            journals: HashMap::new(),
        }
    }
}

impl Store for MemoryStore {
    fn default_group(&self) -> &Group {
        &self.group
    }

    fn next_seq(&mut self, group: &Group) -> io::Result<u64> {
        let next = self.next.entry(group.clone()).or_insert(1);
        let seq = *next;
        *next += 1;
        Ok(seq)
    }

    fn list(&self) -> io::Result<Vec<RunMeta>> {
        Ok(self.runs.values().map(|(m, _)| m.clone()).collect())
    }

    fn load(&self, key: &RunKey) -> io::Result<Option<Vec<u8>>> {
        Ok(self.runs.get(key).and_then(|(_, s)| s.clone()))
    }

    fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> io::Result<()> {
        self.runs
            .insert(meta.key.clone(), (meta.clone(), save.map(<[u8]>::to_vec)));
        Ok(())
    }

    fn remove(&mut self, key: &RunKey) -> io::Result<()> {
        self.runs.remove(key);
        self.journals.remove(key);
        Ok(())
    }

    fn load_persistent(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.persistent.clone())
    }

    fn save_persistent(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.persistent = Some(bytes.to_vec());
        Ok(())
    }

    fn append_journal(&mut self, key: &RunKey, lines: &[String]) -> io::Result<()> {
        let j = self.journals.entry(key.clone()).or_default();
        for l in lines {
            j.push_str(l);
            j.push('\n');
        }
        Ok(())
    }

    fn load_journal(&self, key: &RunKey) -> io::Result<Option<String>> {
        Ok(self.journals.get(key).cloned())
    }
}
