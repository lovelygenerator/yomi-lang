//! Queries of the registry (looking up commands, variables, types and sugar bindings).

use super::*;

impl Registry {
    /// Finds the ID of a stop command by name (effect and query commands have no IDs).
    pub fn command_id(&self, name: &str) -> Option<CommandId> {
        self.stops
            .iter()
            .position(|d| d.name == name)
            .map(|i| CommandId(i as u32))
    }

    /// The declaration of a stop command.
    ///
    /// # Panics
    /// If the ID was not made by this registry.
    pub fn command(&self, id: CommandId) -> &StopDecl {
        &self.stops[id.0 as usize]
    }

    /// Finds the kind of a command by name (stop, effect, query).
    pub fn command_kind(&self, name: &str) -> Option<CommandKind> {
        self.find_command(name).map(|c| c.kind)
    }

    /// The registered packages (in registration order).
    pub fn packages(&self) -> impl Iterator<Item = PackageDecl> + '_ {
        self.packages.iter().map(|e| PackageDecl {
            name: e.name.to_string(),
            version: e.version,
            persistent_version: e.persistent_version,
            depends: e.depends.iter().map(|d| (*d).to_string()).collect(),
            namespace: e.namespace.clone(),
            source: e.source.clone(),
            modules: e.modules.clone(),
        })
    }

    /// Variables declared by the host (in registration order).
    pub fn vars(&self) -> &[VarDecl] {
        &self.vars
    }

    /// The names of the registered commands (stop commands, then effect and query commands; each in registration order).
    pub(crate) fn command_names(&self) -> impl Iterator<Item = &str> {
        self.stops.iter().map(|d| d.name.as_str()).chain(
            self.natives
                .iter()
                .map(|d| d.name.as_str())
                .filter(|n| !is_operator_native(n)),
        )
    }

    /// Whether a registered command is written with `name::` in front (`agent::request`).
    pub(crate) fn has_command_namespace(&self, name: &str) -> bool {
        self.command_names()
            .filter_map(crate::base::ident::split_first)
            .any(|(ns, _)| ns == name)
    }

    /// The operators of host types (in registration order).
    pub(crate) fn operators(&self) -> &[OperatorEntry] {
        &self.operators
    }

    /// Looks up a command by name. For an old name (alias), returns the information of the official command (`via_alias`).
    pub(crate) fn find_command(&self, name: &str) -> Option<CommandInfo> {
        if let Some((_, target)) = self.aliases.iter().find(|(old, _)| old == name) {
            let mut info = self.find_canonical(target)?;
            info.via_alias = true;
            if info.package.is_some() {
                // When using an old name, `use` the old name's namespace
                info.package = crate::base::ident::split_first(name).map(|(ns, _)| ns.to_string());
            }
            return Some(info);
        }
        let mut info = self.find_canonical(name)?;
        info.deprecated = self.deprecated.get(name).cloned();
        Some(info)
    }

    /// Looks up only commands with official names, without resolving aliases.
    pub(super) fn find_canonical(&self, name: &str) -> Option<CommandInfo> {
        if let Some(i) = self.stops.iter().position(|d| d.name == name) {
            let d = &self.stops[i];
            return Some(CommandInfo {
                name: d.name.clone(),
                via_alias: false,
                deprecated: None,
                kind: CommandKind::Stop,
                args: d.args.clone(),
                ret: d.ret.clone(),
                package: d.package.clone(),
                params: d.params.clone(),
                defaults: d.defaults.clone(),
                muts: Vec::new(),
                type_param: d.type_param.clone(),
                constant: false,
                ranges: d.ranges.clone(),
            });
        }
        let i = self.natives.iter().position(|d| d.name == name)?;
        let d = &self.natives[i];
        Some(CommandInfo {
            name: d.name.clone(),
            via_alias: false,
            deprecated: None,
            kind: match d.kind {
                NativeKind::Effect => CommandKind::Effect,
                NativeKind::Query => CommandKind::Query,
            },
            args: d.args.clone(),
            ret: d.ret.clone(),
            package: Some(self.packages[d.package].name.to_string()),
            params: d.params.clone(),
            defaults: d.defaults.clone(),
            muts: d.muts.clone(),
            type_param: d.type_param.clone(),
            constant: d.pure.is_some(),
            ranges: d.ranges.clone(),
        })
    }

    /// The old names of registered commands and their official names (in registration order).
    pub fn aliases(&self) -> impl Iterator<Item = (&str, &str)> {
        self.aliases.iter().map(|(a, b)| (a.as_str(), b.as_str()))
    }

    /// The registered `struct`s and `enum`s (in registration order).
    pub fn types(&self) -> &[TypeDecl] {
        &self.types
    }

    /// The description of a type (in the display language when reference texts are set; [`Registry::set_reference`]).
    pub fn type_doc(&self, name: &str) -> Option<&str> {
        let i = crate::value::type_index(&self.types, name)?;
        self.doc_of(super::DocTable::Types, name, self.type_docs[i].as_deref())
    }

    /// The description of a variable declared by the host (in the display language when reference texts are set).
    pub fn var_doc(&self, name: &str) -> Option<&str> {
        let v = self.vars.iter().find(|v| v.name == name)?;
        self.doc_of(super::DocTable::Vars, name, v.doc.as_deref())
    }

    /// Whether the registry was made from a declaration file. If so, it can only be used for compiling (checking) scripts
    /// and cannot run in a VM (`Vm::new` and `Vm::load` return errors).
    pub fn is_decl_only(&self) -> bool {
        self.decl_only
    }

    /// Runs the converters of dialects with `registry` in place of this one. For a registry made from a declaration file,
    /// which cannot run anything ([`Registry::is_decl_only`]): `registry` has the functions that the converters call, such
    /// as the standard packages (`spec/host/20-dialects.md`, 20.3). The constant queries that both have with the same types
    /// are computed with the functions of `registry` too. Scripts, converters included, are still checked with this
    /// registry. Unstable, like the other parts of the feature `unstable-dialect`.
    #[cfg(feature = "unstable-dialect")]
    pub fn set_dialect_registry(&mut self, registry: Registry) {
        for d in self.natives.iter_mut().filter(|d| d.no_value) {
            let found = registry
                .natives
                .iter()
                .find(|n| n.name == d.name && !n.no_value && n.args == d.args && n.ret == d.ret);
            if let Some(n) = found.filter(|n| n.pure.is_some()) {
                let d = alloc::sync::Arc::make_mut(d);
                (d.func, d.pure, d.no_value) = (n.func.clone(), n.pure.clone(), false);
            }
        }
        self.dialect_registry = Some(alloc::sync::Arc::new(registry));
        self.touch();
    }

    /// The registry that runs the converters of dialects.
    #[cfg(feature = "unstable-dialect")]
    pub(crate) fn for_dialects(&self) -> &Registry {
        self.dialect_registry.as_deref().unwrap_or(self)
    }

    /// The sugar binding. `Some(Some(command name))` if bound, `Some(None)` if ignored, `None` if neither.
    pub fn sugar_binding(&self, sugar: Sugar) -> Option<Option<&str>> {
        match self.slot(sugar)? {
            Binding::Command(id) => Some(Some(self.command(id).name.as_str())),
            Binding::Ignored => Some(None),
        }
    }

    /// The declarations of all commands (in name order; stop, effect and query). Descriptions are in the display language
    /// when reference texts are set ([`Registry::set_reference`]).
    pub fn commands(&self) -> Vec<CommandDecl> {
        let aliases_of = |name: &str| -> Vec<String> {
            let mut v: Vec<String> = self
                .aliases
                .iter()
                .filter(|(_, t)| t == name)
                .map(|(a, _)| a.clone())
                .collect();
            v.sort();
            v
        };
        let mut out: Vec<CommandDecl> = Vec::new();
        for d in &self.stops {
            out.push(CommandDecl {
                name: d.name.clone(),
                kind: CommandKind::Stop,
                args: d.args.clone(),
                ret: d.ret.clone(),
                params: d.params.clone(),
                aliases: aliases_of(&d.name),
                doc: self
                    .doc_of(super::DocTable::Commands, &d.name, d.doc.as_deref())
                    .map(str::to_string),
                package: d.package.clone(),
                defaults: d.defaults.clone(),
                infix: false,
                muts: Vec::new(),
                internal: false,
                constant: false,
                type_params: d.type_param.iter().cloned().collect(),
                allowed: self.allowed_of(&d.name, d.args.len()),
                allowed_keys: self.allowed_keys_of(&d.name, d.args.len()),
                deprecated: self.deprecated.get(&d.name).cloned(),
                ranges: d.ranges.clone(),
                returns_range: d.returns_range,
            });
        }
        for d in self.natives.iter().filter(|d| !is_operator_native(&d.name)) {
            out.push(CommandDecl {
                name: d.name.clone(),
                kind: match d.kind {
                    NativeKind::Effect => CommandKind::Effect,
                    NativeKind::Query => CommandKind::Query,
                },
                args: d.args.clone(),
                ret: d.ret.clone(),
                params: d.params.clone(),
                aliases: aliases_of(&d.name),
                doc: self
                    .doc_of(super::DocTable::Commands, &d.name, d.doc.as_deref())
                    .map(str::to_string),
                package: Some(self.packages[d.package].name.to_string()),
                defaults: d.defaults.clone(),
                infix: d.infix,
                muts: d.muts.clone(),
                internal: d.internal,
                constant: d.pure.is_some(),
                type_params: d.type_param.iter().cloned().collect(),
                allowed: self.allowed_of(&d.name, d.args.len()),
                allowed_keys: self.allowed_keys_of(&d.name, d.args.len()),
                deprecated: self.deprecated.get(&d.name).cloned(),
                ranges: d.ranges.clone(),
                returns_range: d.returns_range,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// The allowed values of each parameter of a command (empty when no parameter is marked).
    fn allowed_of(&self, command: &str, params: usize) -> Vec<Option<AllowedValues>> {
        let out: Vec<Option<AllowedValues>> = (0..params)
            .map(|i| self.allowed.get(&(command.to_string(), i)).cloned())
            .collect();
        if out.iter().all(Option::is_none) {
            Vec::new()
        } else {
            out
        }
    }

    /// The allowed keys of each parameter of a command (empty when no parameter is marked).
    fn allowed_keys_of(&self, command: &str, params: usize) -> Vec<Option<AllowedKeys>> {
        let out: Vec<Option<AllowedKeys>> = (0..params)
            .map(|i| self.allowed_keys.get(&(command.to_string(), i)).cloned())
            .collect();
        if out.iter().all(Option::is_none) {
            Vec::new()
        } else {
            out
        }
    }

    /// The list of declarations of effect and query commands (in registration order).
    pub(crate) fn natives(&self) -> &[alloc::sync::Arc<NativeDecl>] {
        &self.natives
    }

    /// Finds the position of the declaration of an effect or query command by name.
    pub(crate) fn native_index(&self, name: &str) -> Option<usize> {
        self.natives.iter().position(|d| d.name == name)
    }

    /// Whether the command is a random query ([`crate::PackageReg::query_random`]). A command that is not registered
    /// may be one.
    pub(crate) fn is_random(&self, name: &str) -> bool {
        self.native_index(name)
            .is_none_or(|i| self.natives[i].random)
    }

    /// Whether the command can read persistent data other than its arguments (its package has a persistent slice). A
    /// command that is not registered may.
    pub(crate) fn reads_persistent(&self, name: &str) -> bool {
        self.native_index(name)
            .is_none_or(|i| !self.packages[self.natives[i].package].unit_persistent)
    }

    /// The list of registration information of packages (in registration order; the same order as the state slices).
    pub(crate) fn package_entries(&self) -> &[PackageEntry] {
        &self.packages
    }

    /// The argument check of stop command `id` (`None` if none).
    pub(crate) fn stop_check(&self, id: CommandId) -> Option<&StopCheck> {
        self.stop_checks.get(id.0 as usize).and_then(Option::as_ref)
    }

    /// The return value check of stop command `id` (`None` if none).
    pub(crate) fn stop_ret_check(&self, id: CommandId) -> Option<&RetCheck> {
        self.stop_ret_checks
            .get(id.0 as usize)
            .and_then(Option::as_ref)
    }

    /// Finds the position of a host-declared variable by name.
    pub(crate) fn var_index(&self, name: &str) -> Option<usize> {
        self.vars.iter().position(|v| v.name == name)
    }

    /// The namespace of a package in `use` (`std` for standard packages). `None` for a package without one, or if there
    /// is no such package.
    pub(crate) fn package_namespace(&self, name: &str) -> Option<&str> {
        self.packages
            .iter()
            .find(|e| e.name == name)
            .and_then(|e| e.namespace.as_deref())
    }

    /// Whether a module named `name` collides with the registry: a package without a namespace or a standard package
    /// (`ui`, `audio`), or a namespace in which the host declared variables or types. A package in another namespace
    /// (`sketch::gfx`) does not collide with the module `gfx`, since their `use` paths differ.
    pub(crate) fn module_collides(&self, name: &str) -> bool {
        if !self.has_namespace(name) {
            return false;
        }
        match self.packages.iter().find(|e| e.name == name) {
            Some(e) => !matches!(e.namespace.as_deref(), Some(ns) if ns != "std"),
            None => true,
        }
    }

    /// Whether `path` is the `use` path of a package with a namespace (`sketch::gfx`).
    pub(crate) fn is_package_path(&self, path: &str) -> bool {
        path.split_once("::").is_some_and(|(ns, name)| {
            self.packages
                .iter()
                .any(|e| e.name == name && e.namespace.as_deref() == Some(ns))
        })
    }

    /// The `use` paths of the packages whose names modules can have: those with a namespace other than `std`.
    #[cfg(feature = "editor")]
    pub(crate) fn shared_package_paths(&self) -> Vec<String> {
        let paths = self.packages.iter().filter_map(|e| {
            let ns = e.namespace.as_deref().filter(|ns| *ns != "std")?;
            Some(crate::base::ident::join(ns, &e.name))
        });
        paths.collect()
    }

    /// Whether the name can be `use`d (a package, a namespace in which the host declared variables or types, or the
    /// namespace of an old command name).
    pub(crate) fn has_namespace(&self, name: &str) -> bool {
        self.packages.iter().any(|e| e.name == name) || self.namespace_names().any(|n| n == name)
    }

    /// The namespaces of variables, types and old command names (the first name of each path, with repeats).
    fn namespace_names(&self) -> impl Iterator<Item = &str> {
        self.vars
            .iter()
            .map(|v| v.name.as_str())
            .chain(self.types.iter().map(|t| t.name.as_ref()))
            .chain(self.aliases.iter().map(|(old, _)| old.as_str()))
            .filter_map(|name| crate::base::ident::split_first(name).map(|(ns, _)| ns))
    }

    /// The list of names that can be `use`d (no duplicates; packages, then namespaces of variables).
    pub(crate) fn namespaces(&self) -> Vec<String> {
        let mut out: Vec<String> = self.packages.iter().map(|e| e.name.to_string()).collect();
        let mut seen: crate::base::hash::HashSet<&str> =
            self.packages.iter().map(|e| e.name.as_str()).collect();
        // Namespaces of variables, types and old command names can also be `use`d
        for ns in self.namespace_names() {
            if seen.insert(ns) {
                out.push(ns.to_string());
            }
        }
        out
    }

    /// The names of the variables in namespace `ns` (`ns.variable`).
    pub(crate) fn vars_in(&self, ns: &str) -> impl Iterator<Item = &VarDecl> {
        let prefix = format!("{ns}::");
        self.vars
            .iter()
            .filter(move |v| v.name.starts_with(&prefix))
    }

    /// What plain lines are bound to (`None` if not bound).
    pub(crate) fn plain_binding(&self) -> Option<Binding> {
        self.plain
    }

    /// What quote lines are bound to (`None` if not bound).
    pub(crate) fn quote_binding(&self) -> Option<Binding> {
        self.quote
    }

    /// What choices are bound to (`None` if not bound).
    pub(crate) fn choice_binding(&self) -> Option<Binding> {
        self.choice
    }
}
