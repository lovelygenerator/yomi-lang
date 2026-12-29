//! Writing a registry out as a declaration file (`yomi decls`).

use super::*;
use crate::host::registry::CommandDecl;

impl Registry {
    /// Writes the registry as a declaration file (JSON) (section 2.8 of `spec/host/02-registry.md`).
    ///
    /// Arrays are sorted by name in ascending order, so the same registry gives the same string. Tools (checking, the LSP,
    /// `assign-ids`) read this with [`Registry::from_decls`] and can check scripts without the host's Rust code.
    pub fn export_decls(&self) -> String {
        let mut root: Vec<(String, Json)> = vec![
            ("format".into(), s(FORMAT)),
            ("version".into(), Json::from(VERSION)),
        ];
        let mut packages: Vec<&PackageEntry> = self.packages.iter().collect();
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        let packages = packages.iter().map(|p| Self::package_json(p)).collect();
        root.push(("packages".into(), Json::Array(packages)));
        let commands = self.commands().iter().map(Self::command_json).collect();
        root.push(("commands".into(), Json::Array(commands)));
        let mut vars: Vec<&crate::host::registry::VarDecl> = self.vars.iter().collect();
        vars.sort_by(|a, b| a.name.cmp(&b.name));
        let vars = vars.iter().map(|v| self.var_json(v)).collect();
        root.push(("variables".into(), Json::Array(vars)));
        let mut types: Vec<&TypeDecl> = self.types.iter().collect();
        types.sort_by(|a, b| a.name.cmp(&b.name));
        let types = types.iter().map(|t| self.type_json(t)).collect();
        root.push(("types".into(), Json::Array(types)));
        if !self.operators.is_empty() {
            let mut ops: Vec<&crate::host::registry::OperatorEntry> =
                self.operators.iter().collect();
            let key = |o: &crate::host::registry::OperatorEntry| {
                (
                    o.op,
                    o.lhs.name(),
                    o.rhs.as_ref().map(Ty::name).unwrap_or_default(),
                )
            };
            ops.sort_by_key(|o| key(o));
            let ops = ops.iter().map(|o| self.operator_json(o)).collect();
            root.push(("operators".into(), Json::Array(ops)));
        }
        // Sugar
        let mut sugar: Vec<(String, Json)> = Vec::new();
        for kind in [Sugar::Plain, Sugar::Quote, Sugar::Choice] {
            match self.sugar_binding(kind) {
                Some(Some(name)) => sugar.push((kind.name().into(), s(name))),
                Some(None) => sugar.push((kind.name().into(), Json::Null)),
                None => {}
            }
        }
        root.push(("sugar".into(), obj(sugar)));
        write_json(&obj(root))
    }

    /// A package in the declaration file.
    fn package_json(p: &PackageEntry) -> Json {
        let mut deps = p.depends.clone();
        deps.sort();
        let mut fields = vec![
            ("name".into(), s(&p.name)),
            ("version".into(), Json::from(p.version)),
            (
                "depends".into(),
                Json::Array(deps.iter().map(|d| s(d)).collect()),
            ),
        ];
        // Standard packages are marked `std`; other namespaces are written out (packages without one keep the
        // same shape as before)
        match p.namespace.as_deref() {
            Some("std") => fields.push(("std".into(), Json::Bool(true))),
            Some(ns) => fields.push(("namespace".into(), s(ns))),
            None => {}
        }
        if let Some(src) = &p.source {
            fields.push(("source".into(), s(src)));
        }
        if !p.modules.is_empty() {
            let modules = p
                .modules
                .iter()
                .map(|(m, src)| (m.clone(), s(src)))
                .collect();
            fields.push(("modules".into(), obj(modules)));
        }
        obj(fields)
    }

    /// A command in the declaration file.
    fn command_json(c: &CommandDecl) -> Json {
        let mut o: Vec<(String, Json)> = vec![
            ("name".into(), s(&c.name)),
            ("kind".into(), s(kind_name(c.kind))),
        ];
        if let Some(p) = &c.package {
            o.push(("package".into(), s(p)));
        }
        o.push((
            "params".into(),
            Json::Array(
                c.args
                    .iter()
                    .zip(&c.params)
                    .zip(&c.defaults)
                    .enumerate()
                    .map(|(i, ((t, n), d))| param_json(c, i, t, n.as_deref(), d.as_ref()))
                    .collect(),
            ),
        ));
        o.push((
            "returns".into(),
            if c.ret == Ty::Unit {
                Json::Null
            } else {
                s(&c.ret.name())
            },
        ));
        if let Some(r) = c.returns_range {
            o.push(("returns_range".into(), range_json(r)));
        }
        o.push((
            "aliases".into(),
            Json::Array(c.aliases.iter().map(|a| s(a)).collect()),
        ));
        if let Some(d) = &c.doc {
            o.push(("doc".into(), s(d)));
        }
        if let Some(d) = &c.deprecated {
            o.push(("deprecated".into(), s(d)));
        }
        if c.infix {
            o.push(("infix".into(), Json::Bool(true)));
        }
        if c.internal {
            o.push(("internal".into(), Json::Bool(true)));
        }
        if c.constant {
            o.push(("constant".into(), Json::Bool(true)));
        }
        if !c.type_params.is_empty() {
            let tps = c.type_params.iter().map(|tp| {
                let mut f = vec![("name".into(), s(&tp.name))];
                if let Some(b) = tp.constraints.first() {
                    f.push(("bound".into(), s(b.name())));
                }
                obj(f)
            });
            o.push(("type_params".into(), Json::Array(tps.collect())));
        }
        obj(o)
    }

    /// A variable in the declaration file.
    fn var_json(&self, v: &crate::host::registry::VarDecl) -> Json {
        let mut o: Vec<(String, Json)> = vec![
            ("name".into(), s(&v.name)),
            ("type".into(), s(&v.ty.name())),
            (
                "kind".into(),
                s(match v.kind {
                    Kind::Save => "save",
                    Kind::Persistent => "persistent",
                }),
            ),
            ("default".into(), value_json(&v.init)),
            ("read_only".into(), Json::Bool(v.read_only)),
        ];
        if let Some(d) = self.var_doc(&v.name) {
            o.push(("doc".into(), s(d)));
        }
        obj(o)
    }

    /// The type `t` in the declaration file.
    fn type_json(&self, t: &TypeDecl) -> Json {
        let mut o: Vec<(String, Json)> = vec![("name".into(), s(&t.name))];
        if !t.params.is_empty() {
            let names = t.params.iter().map(|p| s(&p.name)).collect();
            o.push(("params".into(), Json::Array(names)));
        }
        match &t.kind {
            TypeKind::Struct { fields } => {
                o.push(("kind".into(), s("struct")));
                o.push((
                    "fields".into(),
                    Json::Array(
                        fields
                            .iter()
                            .map(|(n, ty)| {
                                let mut f =
                                    vec![("name".into(), s(n)), ("type".into(), s(&ty.name()))];
                                if self
                                    .private_fields
                                    .get(&*t.name)
                                    .is_some_and(|p| p.iter().any(|x| **x == **n))
                                {
                                    f.push(("private".into(), Json::Bool(true)));
                                }
                                let mut aliases = t.field_aliases(n);
                                aliases.sort_unstable();
                                if !aliases.is_empty() {
                                    let list = aliases.iter().map(|a| s(a)).collect();
                                    f.push(("aliases".into(), Json::Array(list)));
                                }
                                if let Some(d) = t.field_default(n) {
                                    f.push(("default".into(), value_json(d)));
                                }
                                if let Some(r) = self.field_range_of(&t.name, n) {
                                    f.push(("range".into(), range_json(r)));
                                }
                                if let Some(values) = self.allowed_field(&t.name, n) {
                                    let list = values.keys().map(|v| s(v)).collect();
                                    f.push(("allowed".into(), Json::Array(list)));
                                    if let Some(d) = docs_json(values) {
                                        f.push(("allowed_docs".into(), d));
                                    }
                                }
                                obj(f)
                            })
                            .collect(),
                    ),
                ));
            }
            TypeKind::Enum { variants } => {
                o.push(("kind".into(), s("enum")));
                o.push((
                    "variants".into(),
                    Json::Array(
                        variants
                            .iter()
                            .map(|v| {
                                let mut o = vec![
                                    ("name".into(), s(&v.name)),
                                    (
                                        "fields".into(),
                                        Json::Array(
                                            v.args
                                                .iter()
                                                .map(|a| obj(vec![("type".into(), s(&a.name()))]))
                                                .collect(),
                                        ),
                                    ),
                                ];
                                let mut aliases = t.variant_aliases(&v.name);
                                aliases.sort_unstable();
                                if !aliases.is_empty() {
                                    let list = aliases.iter().map(|a| s(a)).collect();
                                    o.push(("aliases".into(), Json::Array(list)));
                                }
                                obj(o)
                            })
                            .collect(),
                    ),
                ));
            }
        }
        let mut aliases = t.aliases();
        aliases.sort_unstable();
        if !aliases.is_empty() {
            let list = aliases.iter().map(|a| s(a)).collect();
            o.push(("aliases".into(), Json::Array(list)));
        }
        if let Some(d) = self.type_doc(&t.name) {
            o.push(("doc".into(), s(d)));
        }
        obj(o)
    }

    /// An operator of a host type in the declaration file.
    fn operator_json(&self, o: &crate::host::registry::OperatorEntry) -> Json {
        let mut f: Vec<(String, Json)> = vec![
            ("op".into(), s(o.op)),
            ("lhs".into(), s(&o.lhs.name())),
            (
                "rhs".into(),
                o.rhs.as_ref().map_or(Json::Null, |t| s(&t.name())),
            ),
            ("returns".into(), s(&o.ret.name())),
            ("package".into(), s(&self.packages[o.package].name)),
        ];
        let registered = self
            .natives
            .iter()
            .find(|d| d.name == o.native)
            .and_then(|d| d.doc.as_deref());
        let doc = self.doc_of(
            crate::host::registry::DocTable::Operators,
            &crate::host::registry::operator_doc_key(o),
            registered,
        );
        if let Some(d) = doc {
            f.push(("doc".into(), s(d)));
        }
        obj(f)
    }
}

/// A parameter of a command in the declaration file.
fn param_json(c: &CommandDecl, i: usize, t: &Ty, n: Option<&str>, d: Option<&Value>) -> Json {
    let mut p: Vec<(String, Json)> = Vec::new();
    if c.muts.get(i) == Some(&true) {
        p.push(("mut".into(), Json::Bool(true)));
    }
    if let Some(n) = n {
        p.push(("name".into(), s(n)));
    }
    p.push(("type".into(), s(&t.name())));
    if let Some(d) = d {
        p.push(("default".into(), value_json(d)));
    }
    if let Some(Some(marked)) = c.allowed_keys.get(i) {
        let by = c.params.get(marked.by).cloned().flatten();
        let keys = marked
            .keys
            .iter()
            .map(|(v, ks)| (v.clone(), Json::Array(ks.keys().map(|k| s(k)).collect())))
            .collect();
        let mut fields = vec![
            ("by".into(), s(&by.unwrap_or_default())),
            ("keys".into(), obj(keys)),
        ];
        let docs: Vec<(String, Json)> = marked
            .keys
            .iter()
            .filter_map(|(v, ks)| {
                let d = docs_json(ks)?;
                Some((v.clone(), d))
            })
            .collect();
        if !docs.is_empty() {
            fields.push(("docs".into(), obj(docs)));
        }
        p.push(("allowed_keys".into(), obj(fields)));
    }
    if let Some(Some(r)) = c.ranges.get(i) {
        p.push(("range".into(), range_json(*r)));
    }
    if let Some(Some(values)) = c.allowed.get(i) {
        p.push((
            "allowed".into(),
            Json::Array(values.keys().map(|v| s(v)).collect()),
        ));
        if let Some(d) = docs_json(values) {
            p.push(("allowed_docs".into(), d));
        }
    }
    obj(p)
}

/// A range as `{ "min": .., "max": .. }` (a missing end is left out).
fn range_json(r: crate::IntRange) -> Json {
    let mut f = Vec::new();
    if let Some(v) = r.min {
        f.push(("min".into(), Json::from(v)));
    }
    if let Some(v) = r.max {
        f.push(("max".into(), Json::from(v)));
    }
    obj(f)
}

/// The descriptions of allowed values as `{ value: doc }` (`None` when none has one).
fn docs_json(values: &crate::host::registry::AllowedValues) -> Option<Json> {
    let docs: Vec<(String, Json)> = values
        .iter()
        .filter_map(|(v, d)| Some((v.clone(), s(d.as_deref()?))))
        .collect();
    (!docs.is_empty()).then(|| obj(docs))
}
