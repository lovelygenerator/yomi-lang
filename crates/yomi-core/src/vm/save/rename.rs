//! `rename fn` and `rename label` of the `migrate` blocks: the names of `fn`s and labels in a save or persistent data are
//! changed to the current ones before anything else is read (`spec/host/04-save/`, 4.6; `spec/language/14-migrate.md`).

use alloc::collections::BTreeMap;

use super::migrate::Scope;
use super::replay::ReplayBody;
use super::*;
use crate::base::ident::{join, split_last};
use crate::program::{CodeRenames, MigrateBlock, written_fn};
use crate::value::saved::SavedNode;

/// The names in the save that change, with the names they end up with.
pub(super) struct Renames {
    /// By the name as written in a `migrate` block (`game::Pen::hit`), to the name in saves (`game::Pen.hit`).
    fns: BTreeMap<String, String>,
    labels: BTreeMap<String, String>,
}

/// The names each old name of the blocks passes to, in the order of the versions.
fn follow(
    blocks: &[&MigrateBlock],
    of: impl Fn(&CodeRenames) -> &Vec<(String, String)>,
    out: &mut BTreeMap<String, String>,
) {
    for (i, b) in blocks.iter().enumerate() {
        for (old, new) in of(&b.codes) {
            // A name that an earlier block gives is reached from the name before it
            if blocks[..i]
                .iter()
                .any(|b| of(&b.codes).iter().any(|(_, n)| n == old))
            {
                continue;
            }
            let last = blocks[i + 1..].iter().fold(new, |now, b| {
                of(&b.codes)
                    .iter()
                    .find(|(o, _)| o == now)
                    .map_or(now, |(_, n)| n)
            });
            out.entry(old.clone()).or_insert_with(|| last.clone());
        }
    }
}

impl Renames {
    /// The renames from the versions data was saved with to the current ones. `None` when there are none.
    pub(super) fn new(program: &Program, versions: &SavedVersions<'_>) -> Option<Self> {
        let mut out = Renames {
            fns: BTreeMap::new(),
            labels: BTreeMap::new(),
        };
        let packages = program.package_migrate.iter().filter_map(|p| {
            let (_, from) = versions.packages.iter().find(|(n, _)| *n == p.name)?;
            Some((
                Scope {
                    code: &p.code,
                    to: p.schema_version,
                },
                *from,
            ))
        });
        for (scope, from) in packages.chain([(Scope::root(program), versions.root)]) {
            let mut blocks: Vec<&MigrateBlock> = scope
                .code
                .blocks
                .iter()
                .filter(|b| b.version > from && b.version <= scope.to)
                .collect();
            blocks.sort_by_key(|b| b.version);
            follow(&blocks, |c| &c.fns, &mut out.fns);
            follow(&blocks, |c| &c.labels, &mut out.labels);
        }
        if out.fns.is_empty() && out.labels.is_empty() {
            return None;
        }
        for new in out.fns.values_mut() {
            let site = program
                .fns
                .iter()
                .filter_map(|f| f.site.as_deref())
                .find(|s| !s.contains('#') && written_fn(s) == *new);
            if let Some(s) = site {
                *new = s.to_string();
            }
        }
        Some(out)
    }

    /// `game::hit`, or `game::hit#…` for a lambda written in that `fn` or label.
    fn code(&self, key: &mut String) {
        let (base, rest) = key.split_at(key.find('#').unwrap_or(key.len()));
        let new = self.fns.get(&written_fn(base)).or_else(|| {
            // Only a lambda is named by a label
            (!rest.is_empty()).then(|| self.labels.get(base)).flatten()
        });
        if let Some(new) = new {
            *key = format!("{new}{rest}");
        }
    }

    fn value(&self, v: &mut SavedValue) {
        for node in &mut v.0 {
            match node {
                SavedNode::FnRef { key, .. } => self.code(key),
                SavedNode::LabelRef(name) => {
                    if let Some(new) = self.labels.get(name) {
                        name.clone_from(new);
                    }
                }
                _ => {}
            }
        }
    }

    fn label(&self, module: &mut String, label: &mut String) {
        let written = crate::program::written_label(label);
        if let Some((m, l)) = self
            .labels
            .get(&join(module, written))
            .and_then(|n| split_last(n))
        {
            let arm = &label[written.len()..];
            (*module, *label) = (m.to_string(), format!("{l}{arm}"));
        }
    }

    /// `module::label`, or `module::label#id`.
    fn key(&self, key: &str) -> Option<String> {
        let (name, id) = key.split_at(key.find('#').unwrap_or(key.len()));
        self.labels.get(name).map(|new| format!("{new}{id}"))
    }

    pub(super) fn save(&self, body: &mut SaveBody) {
        body.each_value(&mut |v| {
            self.value(v);
            true
        });
        self.places(body);
    }

    /// The names of labels outside the values.
    fn places(&self, body: &mut SaveBody) {
        let position = |p: &mut Position| self.label(&mut p.module, &mut p.label);
        let root = |r: &mut Option<RootBody>| {
            if let Some(r) = r {
                self.label(&mut r.module, &mut r.label);
            }
        };
        let prints = |ps: &mut Vec<LabelPrint>| {
            for p in ps {
                self.label(&mut p.module, &mut p.label);
            }
        };
        position(&mut body.position);
        prints(&mut body.prints);
        body.frames
            .iter_mut()
            .for_each(|f| position(&mut f.position));
        root(&mut body.fibers.cur_root);
        for f in &mut body.fibers.flows {
            root(&mut f.root);
            position(&mut f.position);
            prints(&mut f.prints);
            f.frames.iter_mut().for_each(|f| position(&mut f.position));
        }
        for (m, l) in &mut body.visited {
            self.label(m, l);
        }
        for (m, l, _) in &mut body.once_done {
            self.label(m, l);
        }
        for r in &mut body.history {
            if let Some(new) = self.key(&r.label) {
                r.label = new.into();
            }
            if let Some(new) = r.key.as_ref().and_then(|k| self.key(k)) {
                r.key = Some(new.into());
            }
        }
        if let Some(r) = &mut body.replay {
            let ReplayBody {
                checkpoint, entry, ..
            } = &mut **r;
            self.places(checkpoint);
            if let Some(e) = entry {
                self.label(&mut e.module, &mut e.label);
            }
        }
    }

    pub(super) fn persistent(&self, body: &mut persistent::PersistentBody) {
        for (_, v) in body.vars.iter_mut().chain(&mut body.host_vars) {
            self.value(v);
        }
        for k in &mut body.seen {
            if let Some(new) = self.key(k) {
                *k = new;
            }
        }
        for r in &mut body.read {
            self.label(&mut r.module, &mut r.label);
        }
    }
}
