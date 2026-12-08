//! Writing a registry out as a declaration file (`yomi decls`).

use super::*;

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
        // Packages
        let mut packages: Vec<&PackageEntry> = self.packages.iter().collect();
        packages.sort_by(|a, b| a.name.cmp(&b.name));
        root.push((
            "packages".into(),
            Json::Array(
                packages
                    .iter()
                    .map(|p| {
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
                        obj(fields)
                    })
                    .collect(),
            ),
        ));
        // Commands
        root.push((
            "commands".into(),
            Json::Array(
                self.commands()
                    .iter()
                    .map(|c| {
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
                                    .map(|(i, ((t, n), d))| {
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
                                                .map(|(v, ks)| {
                                                    (
                                                        v.clone(),
                                                        Json::Array(
                                                            ks.keys().map(|k| s(k)).collect(),
                                                        ),
                                                    )
                                                })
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
                                    })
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
                        o.push((
                            "aliases".into(),
                            Json::Array(c.aliases.iter().map(|a| s(a)).collect()),
                        ));
                        if let Some(d) = &c.doc {
                            o.push(("doc".into(), s(d)));
                        }
                        if c.infix {
                            o.push(("infix".into(), Json::Bool(true)));
                        }
                        if c.internal {
                            o.push(("internal".into(), Json::Bool(true)));
                        }
                        obj(o)
                    })
                    .collect(),
            ),
        ));
        // Variables
        let mut vars: Vec<&crate::host::registry::VarDecl> = self.vars.iter().collect();
        vars.sort_by(|a, b| a.name.cmp(&b.name));
        root.push((
            "variables".into(),
            Json::Array(
                vars.iter()
                    .map(|v| {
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
                        if let Some(d) = &v.doc {
                            o.push(("doc".into(), s(d)));
                        }
                        obj(o)
                    })
                    .collect(),
            ),
        ));
        // Types
        let mut types: Vec<usize> = (0..self.types.len()).collect();
        types.sort_by(|&a, &b| self.types[a].name.cmp(&self.types[b].name));
        root.push((
            "types".into(),
            Json::Array(
                types
                    .iter()
                    .map(|&i| {
                        let t = &self.types[i];
                        let mut o: Vec<(String, Json)> = vec![("name".into(), s(&t.name))];
                        match &t.kind {
                            TypeKind::Struct { fields } => {
                                o.push(("kind".into(), s("struct")));
                                o.push((
                                    "fields".into(),
                                    Json::Array(
                                        fields
                                            .iter()
                                            .map(|(n, ty)| {
                                                obj(vec![
                                                    ("name".into(), s(n)),
                                                    ("type".into(), s(&ty.name())),
                                                ])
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
                                                obj(vec![
                                                    ("name".into(), s(&v.name)),
                                                    (
                                                        "fields".into(),
                                                        Json::Array(
                                                            v.args
                                                                .iter()
                                                                .map(|a| {
                                                                    obj(vec![(
                                                                        "type".into(),
                                                                        s(&a.name()),
                                                                    )])
                                                                })
                                                                .collect(),
                                                        ),
                                                    ),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ));
                            }
                        }
                        if let Some(d) = &self.type_docs[i] {
                            o.push(("doc".into(), s(d)));
                        }
                        obj(o)
                    })
                    .collect(),
            ),
        ));
        // Operators of host types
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
            root.push((
                "operators".into(),
                Json::Array(
                    ops.iter()
                        .map(|o| {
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
                            let doc = self
                                .natives
                                .iter()
                                .find(|d| d.name == o.native)
                                .and_then(|d| d.doc.as_ref());
                            if let Some(d) = doc {
                                f.push(("doc".into(), s(d)));
                            }
                            obj(f)
                        })
                        .collect(),
                ),
            ));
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
}

/// The descriptions of allowed values as `{ value: doc }` (`None` when none has one).
fn docs_json(values: &crate::host::registry::AllowedValues) -> Option<Json> {
    let docs: Vec<(String, Json)> = values
        .iter()
        .filter_map(|(v, d)| Some((v.clone(), s(d.as_deref()?))))
        .collect();
    (!docs.is_empty()).then(|| obj(docs))
}
