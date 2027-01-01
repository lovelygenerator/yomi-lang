//! Registering command aliases, descriptions, parameter names and default values.

use super::*;

impl Registry {
    /// The effect or query command `command`, to change it. The error is [`Registry::not_of_kind`] if it is not one.
    fn native_mut(&mut self, command: &str) -> Result<&mut NativeDecl, RegistryError> {
        match self.natives.iter().position(|d| d.name == command) {
            Some(i) => Ok(alloc::sync::Arc::make_mut(&mut self.natives[i])),
            None => Err(self.not_of_kind(command)),
        }
    }

    /// The error for `command` when it is not of the kind asked for: `InvalidParams` if a command has the name, otherwise
    /// `UnknownCommand` (an old name given by [`Registry::alias`] is not the name of a command).
    fn not_of_kind(&self, command: &str) -> RegistryError {
        if self.find_canonical(command).is_some() {
            RegistryError::InvalidParams(command.to_string())
        } else {
            RegistryError::UnknownCommand(command.to_string())
        }
    }

    /// Registers an old name (alias) of a command (section 2.2 of `spec/host/02-registry.md`). Scripts can call it by the
    /// old name (the warning `deprecated_command_name` is emitted).
    ///
    /// `old` is `namespace.name` (identifiers; it may be the name of another package). `command` is the official name of a
    /// registered command. If the old name collides with another command, variable, type or alias, `DuplicateCommand`; if
    /// `command` does not exist, `UnknownCommand`.
    pub fn alias(&mut self, old: &str, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let valid = is_qualified_name(old);
        if !valid {
            return Err(RegistryError::InvalidName(old.to_string()));
        }
        if self.stops.iter().all(|d| d.name != command)
            && self.natives.iter().all(|d| d.name != command)
        {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        }
        if self.name_taken(old) {
            return Err(RegistryError::DuplicateCommand(old.to_string()));
        }
        self.aliases.push((old.to_string(), command.to_string()));
        Ok(())
    }

    /// Marks a command as deprecated: scripts can still call it, with the warning `deprecated_command_name` that names
    /// `instead` (what to write instead, such as `s.len()`). `UnknownCommand` if the command does not exist.
    pub fn deprecate(&mut self, command: &str, instead: &str) -> Result<(), RegistryError> {
        self.touch();
        if self.stops.iter().all(|d| d.name != command)
            && self.natives.iter().all(|d| d.name != command)
        {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        }
        self.deprecated
            .insert(command.to_string(), instead.to_string());
        Ok(())
    }

    /// Adds a description to a command, variable or type (`doc` in declaration files). `UnknownCommand` if the name does not
    /// exist.
    pub fn doc(&mut self, name: &str, text: &str) -> Result<(), RegistryError> {
        self.touch();
        let text = Some(text.to_string());
        if let Some(d) = self.stops.iter_mut().find(|d| d.name == name) {
            d.doc = text;
        } else if let Some(d) = self
            .natives
            .iter_mut()
            .find(|d| d.name == name)
            .map(alloc::sync::Arc::make_mut)
        {
            d.doc = text;
        } else if let Some(d) = self.vars.iter_mut().find(|d| d.name == name) {
            d.doc = text;
        } else if let Some(i) = crate::value::type_index(&self.types, name) {
            self.type_docs[i] = text;
        } else {
            return Err(RegistryError::UnknownCommand(name.to_string()));
        }
        Ok(())
    }

    /// Names the parameters of a command (`params[].name` in declaration files; used for completion in tools). The count must
    /// be the same as the parameters (`InvalidParams`).
    pub fn param_names(&mut self, command: &str, names: &[&str]) -> Result<(), RegistryError> {
        self.touch();
        let slot = if let Some(d) = self.stops.iter_mut().find(|d| d.name == command) {
            &mut d.params
        } else if let Some(d) = self
            .natives
            .iter_mut()
            .find(|d| d.name == command)
            .map(alloc::sync::Arc::make_mut)
        {
            &mut d.params
        } else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        if slot.len() != names.len() {
            return Err(RegistryError::InvalidParams(command.to_string()));
        }
        *slot = names.iter().map(|n| Some((*n).to_string())).collect();
        Ok(())
    }

    /// Adds default values to the parameters of a command (the names are those given with [`Registry::param_names`]). Default
    /// values must match the parameter types. Parameters with defaults must come last (otherwise `InvalidParams`). Scripts can
    /// omit parameters with defaults (section 3.1 of `spec/language/03-items/01-functions.md`).
    pub fn param_defaults(
        &mut self,
        command: &str,
        defaults: &[(&str, Value)],
    ) -> Result<(), RegistryError> {
        self.touch();
        let types = &self.types;
        let allowed = &self.allowed;
        let (args, params, slot) =
            if let Some(d) = self.stops.iter_mut().find(|d| d.name == command) {
                (&d.args, &d.params, &mut d.defaults)
            } else if let Some(d) = self
                .natives
                .iter_mut()
                .find(|d| d.name == command)
                .map(alloc::sync::Arc::make_mut)
            {
                (&d.args, &d.params, &mut d.defaults)
            } else {
                return Err(RegistryError::UnknownCommand(command.to_string()));
            };
        let bad = || RegistryError::InvalidParams(command.to_string());
        let mut next = slot.clone();
        for (name, value) in defaults {
            let i = params
                .iter()
                .position(|p| p.as_deref() == Some(*name))
                .ok_or_else(bad)?;
            if !value.matches_in(&args[i], types) || allowed.contains_key(&(command.to_string(), i))
            {
                return Err(bad());
            }
            next[i] = Some(value.clone());
        }
        // Parameters with defaults come last
        if next.windows(2).any(|w| w[0].is_some() && w[1].is_none()) {
            return Err(bad());
        }
        *slot = next;
        Ok(())
    }

    /// Makes parameter `index` (`str`) of a stop command a body that text tables can translate (such as input prompts;
    /// section 5.2a of `spec/host/05-texts.md`). Only one per command. `UnknownCommand` if the command does not exist,
    /// `InvalidParams` if `index` is out of range or not `str`.
    pub fn text_param(&mut self, command: &str, index: usize) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.stops.iter_mut().find(|d| d.name == command) else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        if d.args.get(index) != Some(&Ty::Str) {
            return Err(RegistryError::InvalidParams(command.to_string()));
        }
        d.text_param = Some(index);
        Ok(())
    }

    /// Makes an effect or query command one whose cost grows with its input and output: the VM adds the bytes of the
    /// strings ÷ 16 and the elements of the lists and maps ÷ 16 of the arguments before calling it, and of the result after
    /// it returns (`spec/host/01-execution/`, 1.9). A command without this adds an eighth or less of that. `UnknownCommand` if the command does not exist, `InvalidParams` if it
    /// is a stop command.
    pub fn charge_by_size(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let d = self.native_mut(command)?;
        d.sized = true;
        Ok(())
    }

    /// Lets scripts call a query command of two parameters in the infix form `left name right` (section 6.3 of
    /// `spec/language/06-expressions/03-calls.md`). `UnknownCommand` if the command does not exist, `InvalidParams` if it is not a
    /// query, does not have two parameters, has defaults, or its name is a contextual word.
    pub fn infix(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let d = self.native_mut(command)?;
        let member = command.rsplit("::").next().unwrap_or(command);
        if d.kind != NativeKind::Query
            || d.args.len() != 2
            || d.defaults.iter().any(Option::is_some)
            || crate::syntax::keywords::is_contextual(member)
        {
            return Err(RegistryError::InvalidParams(command.to_string()));
        }
        d.infix = true;
        Ok(())
    }

    /// Makes an effect command one that the replay of a load does not call again (`spec/host/04-save/`, 4.6): a command
    /// that only works outside the state, such as writing a log or playing a sound once. The replay goes on as if it had
    /// been called, so it must not change the state slices. `UnknownCommand` if the command does not exist,
    /// `InvalidParams` if it is not an effect command, returns a value, or takes a `Mut` argument.
    pub fn skip_on_replay(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let d = self.native_mut(command)?;
        if d.kind != NativeKind::Effect || d.ret != Ty::Unit || !d.muts.is_empty() {
            return Err(RegistryError::InvalidParams(command.to_string()));
        }
        d.skip_on_replay = true;
        Ok(())
    }

    /// Makes an effect or query command one that only the source of its package (`spec/host/03-packages.md` 3.1a) can
    /// call; calling it from elsewhere is the diagnostic `internal_command`. `UnknownCommand` if the command does not exist,
    /// `InvalidParams` if it is a stop command.
    pub(crate) fn internal(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let d = self.native_mut(command)?;
        d.internal = true;
        Ok(())
    }

    /// Makes the query command `command` a constant query whose function is `pure` (it takes only the arguments). Constant
    /// expressions call it while compiling. `UnknownCommand` if the command does not exist, `InvalidParams` if it is not a
    /// query, rewrites an argument or has a type parameter.
    pub(crate) fn set_pure(&mut self, command: &str, pure: PureFn) -> Result<(), RegistryError> {
        self.touch();
        let d = self.native_mut(command)?;
        if d.kind != NativeKind::Query || d.muts.contains(&true) || d.type_param.is_some() {
            return Err(RegistryError::InvalidParams(command.to_string()));
        }
        d.pure = Some(pure);
        Ok(())
    }

    /// Whether the constant query `command` cannot be computed, because this registry only checks scripts and has just its
    /// declaration ([`Registry::is_decl_only`]).
    pub(crate) fn is_unknown_constant(&self, command: &str) -> bool {
        self.decl_only && self.natives.iter().any(|d| d.name == command && d.no_value)
    }

    /// The function of the constant query `command` (by its official name), if it is one.
    pub(crate) fn pure_fn(&self, command: &str) -> Option<PureFn> {
        self.natives
            .iter()
            .find(|d| d.name == command)
            .and_then(|d| d.pure.clone())
    }

    /// The package whose source alone can call the command, when it is internal ([`Registry::internal`]).
    pub(crate) fn internal_package(&self, command: &str) -> Option<&str> {
        self.natives
            .iter()
            .find(|d| d.name == command && d.internal)
            .map(|d| self.packages[d.package].name.as_str())
    }

    /// Gives the package `package` its script source (`spec/host/03-packages.md` 3.1a). `InvalidName` if it is not
    /// registered, `DuplicateSource` if it already has one.
    pub(crate) fn package_source(
        &mut self,
        package: &str,
        source: &str,
    ) -> Result<(), RegistryError> {
        self.touch();
        let Some(e) = self.packages.iter_mut().find(|e| e.name == package) else {
            return Err(RegistryError::InvalidName(package.to_string()));
        };
        if e.source.is_some() {
            return Err(RegistryError::DuplicateSource(package.to_string()));
        }
        e.source = Some(source.to_string());
        Ok(())
    }

    /// Gives the package `package` the source of the module `path` under it (`spec/host/03-packages.md` 3.1a).
    /// `InvalidName` if the package is not registered or a part of `path` is not an identifier, `DuplicateSource` if the
    /// package already has that module.
    pub(crate) fn package_module(
        &mut self,
        package: &str,
        path: &str,
        source: &str,
    ) -> Result<(), RegistryError> {
        self.touch();
        if !path.split("::").all(crate::host::registry::is_plain_ident) {
            return Err(RegistryError::InvalidName(path.to_string()));
        }
        let Some(e) = self.packages.iter_mut().find(|e| e.name == package) else {
            return Err(RegistryError::InvalidName(package.to_string()));
        };
        if e.modules.iter().any(|(p, _)| p == path) {
            return Err(RegistryError::DuplicateSource(format!("{package}::{path}")));
        }
        e.modules.push((path.to_string(), source.to_string()));
        Ok(())
    }

    #[cfg(feature = "compiler")]
    /// The public `struct`s and `enum`s declared by the sources of the packages whose name `wanted` accepts
    /// (`spec/host/02-registry.md` 2.5). A source with syntax errors declares none. Reading a source is a parse, so only the
    /// packages that can declare a type being looked for are read.
    pub(crate) fn source_types_of(&self, wanted: impl Fn(&str) -> bool) -> Vec<SourceType> {
        let mut out = Vec::new();
        for (e, (ast, diags)) in self.parse_sources(wanted) {
            push_source_types(&e.name, &ast, &diags, &mut out);
        }
        out
    }

    #[cfg(feature = "compiler")]
    /// Parses the sources of the packages whose name `wanted` accepts, as the compiler reads them (named by the path
    /// written in `use`).
    fn parse_sources(
        &self,
        wanted: impl Fn(&str) -> bool,
    ) -> Vec<(
        &PackageEntry,
        (crate::syntax::ast::Module, Vec<crate::diag::Diagnostic>),
    )> {
        self.packages
            .iter()
            .filter(|e| e.source.is_some() && wanted(&e.name))
            .map(|e| {
                let src = e.source.as_deref().unwrap_or_default();
                let parsed = crate::syntax::parser::parse_with_kind(
                    src,
                    &e.use_path(),
                    &crate::syntax::parser::IdentMap::default(),
                    true,
                );
                (e, parsed)
            })
            .collect()
    }

    #[cfg(feature = "compiler")]
    /// The packages whose source declares a type used by a registered command, variable or type (the program needs those
    /// sources even when no script `use`s the package): the package name with its source parsed as
    /// [`crate::syntax::parser::parse_with_kind`] reads it for the compiler (so that it is not read twice).
    pub(crate) fn source_type_users(
        &self,
    ) -> Vec<(
        String,
        crate::syntax::ast::Module,
        Vec<crate::diag::Diagnostic>,
    )> {
        if self.packages.iter().all(|e| e.source.is_none()) {
            return Vec::new();
        }
        let mut tys: Vec<&Ty> = Vec::new();
        for d in &self.stops {
            tys.extend(d.args.iter().chain(core::iter::once(&d.ret)));
        }
        for d in &self.natives {
            tys.extend(d.args.iter().chain(core::iter::once(&d.ret)));
        }
        for d in &self.vars {
            tys.push(&d.ty);
        }
        for d in &self.types {
            tys.extend(d.kind.field_types());
        }
        let mut names = Vec::new();
        for t in tys {
            t.collect_user(&mut names);
        }
        // A source type is named `package::Type` and is not a registered type, so only the packages named before the `::`
        // of the other names can declare one
        names.retain(|n| crate::value::find_type(&self.types, n).is_none());
        let parsed = self.parse_sources(|pkg| {
            names
                .iter()
                .any(|n| crate::base::ident::split_first(n).is_some_and(|(p, _)| p == pkg))
        });
        let mut out = Vec::new();
        for (e, (ast, diags)) in parsed {
            let mut declared = Vec::new();
            push_source_types(&e.name, &ast, &diags, &mut declared);
            if declared.iter().any(|s| names.contains(&s.name.as_str())) {
                out.push((e.name.clone(), ast, diags));
            }
        }
        out.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The modules of the packages' sources: the module's path (`std::log`, `gamekit::ui::widgets`), its name within the
    /// package (the package's name for the package's own source, `ui::widgets` for a module under it) and the source.
    /// The modules of a package are next to each other, its own source first.
    pub(crate) fn package_sources(&self) -> impl Iterator<Item = (String, String, &str)> {
        self.packages.iter().flat_map(|e| {
            let root = e.use_path();
            let own = e
                .source
                .as_deref()
                .map(|src| (root.clone(), e.name.clone(), src));
            let subs = e.modules.iter().map(move |(path, src)| {
                (
                    format!("{root}::{path}"),
                    format!("{}::{path}", e.name),
                    src.as_str(),
                )
            });
            own.into_iter().chain(subs)
        })
    }

    /// Whether the command can be called in the infix form ([`Registry::infix`]).
    pub(crate) fn is_infix(&self, command: &str) -> bool {
        self.natives.iter().any(|d| d.name == command && d.infix)
    }

    /// Makes a stop command one that is not kept in the history: while stopped, its record is the last entry of the history
    /// (saves, loads and `pending_stop` work as for other stop points), and resuming removes it (for stop points passed
    /// again and again, such as one per frame). `UnknownCommand` if the command does not exist, `InvalidParams` if it is not
    /// a stop command.
    pub fn no_history(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.stops.iter_mut().find(|d| d.name == command) else {
            return Err(self.not_of_kind(command));
        };
        d.no_history = true;
        Ok(())
    }

    /// Marks parameter `param` (`str`) of a command as one with allowed values: scripts can write only a string literal
    /// that is one of the values added with [`Registry::allow_values`] (none at first). Otherwise compiling gives
    /// `value_not_allowed`, or `literal_required` when it is not a string literal (section 2.4 of
    /// `spec/host/02-registry.md`). `UnknownCommand` if the command does not exist; `InvalidParams` if no parameter has that
    /// name, it is not `str`, it has a default value or it rewrites the caller's place.
    pub fn allowed_values(&mut self, command: &str, param: &str) -> Result<(), RegistryError> {
        self.touch();
        let index = self.str_param(command, param)?;
        self.allowed
            .entry((command.to_string(), index))
            .or_default();
        Ok(())
    }

    /// Adds values to a parameter marked with [`Registry::allowed_values`] (a value added twice is kept once).
    /// `UnknownCommand` if the command does not exist; `InvalidParams` if the parameter is not marked or a value is empty.
    pub fn allow_values(
        &mut self,
        command: &str,
        param: &str,
        values: &[&str],
    ) -> Result<(), RegistryError> {
        self.touch();
        let index = self.str_param(command, param)?;
        let bad = || RegistryError::InvalidParams(command.to_string());
        if values.iter().any(|v| v.is_empty()) {
            return Err(bad());
        }
        let set = self
            .allowed
            .get_mut(&(command.to_string(), index))
            .ok_or_else(bad)?;
        for v in values {
            set.entry((*v).to_string()).or_insert(None);
        }
        Ok(())
    }

    /// Gives an allowed value of a parameter a description (Markdown), shown by tools such as completion and hover. A
    /// second one replaces the first. `UnknownCommand` if the command does not exist; `InvalidParams` if the value is not
    /// allowed for the parameter.
    pub fn value_doc(
        &mut self,
        command: &str,
        param: &str,
        value: &str,
        text: &str,
    ) -> Result<(), RegistryError> {
        self.touch();
        let index = self.str_param(command, param)?;
        let slot = self
            .allowed
            .get_mut(&(command.to_string(), index))
            .and_then(|set| set.get_mut(value))
            .ok_or_else(|| RegistryError::InvalidParams(command.to_string()))?;
        *slot = Some(text.to_string());
        Ok(())
    }

    /// Gives a key allowed in the `map` parameter `param` for `value` a description (Markdown; [`Registry::allow_keys`]).
    /// A second one replaces the first. `UnknownCommand` if the command does not exist; `InvalidParams` if the key is not
    /// allowed for that value.
    pub fn key_doc(
        &mut self,
        command: &str,
        param: &str,
        value: &str,
        key: &str,
        text: &str,
    ) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.find_canonical(command) else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        let bad = || RegistryError::InvalidParams(command.to_string());
        let i = d
            .params
            .iter()
            .position(|p| p.as_deref() == Some(param))
            .ok_or_else(bad)?;
        let slot = self
            .allowed_keys
            .get_mut(&(command.to_string(), i))
            .and_then(|m| m.keys.get_mut(value))
            .and_then(|keys| keys.get_mut(key))
            .ok_or_else(bad)?;
        *slot = Some(text.to_string());
        Ok(())
    }

    /// The values allowed for parameter `index` of a command, when it is marked ([`Registry::allowed_values`]).
    pub(crate) fn allowed(&self, command: &str, index: usize) -> Option<&AllowedValues> {
        if self.allowed.is_empty() {
            return None;
        }
        self.allowed.get(&(command.to_string(), index))
    }

    /// Marks the `str` field `field` of the registered `struct` `ty` (`store::Table`) with a set of allowed values (empty at
    /// first; add them with [`Registry::allow_field_values`]). Where a script writes the field in a literal of the type or
    /// assigns to it, it must write a string literal of the set (`value_not_allowed`, `literal_required`). `UnknownType` if
    /// the type is not registered; `InvalidTypeDecl` if it has no `str` field `field`.
    pub fn allowed_field_values(&mut self, ty: &str, field: &str) -> Result<(), RegistryError> {
        self.touch();
        self.str_field(ty, field)?;
        self.field_allowed
            .entry((ty.to_string(), field.to_string()))
            .or_default();
        Ok(())
    }

    /// Adds values to a field marked with [`Registry::allowed_field_values`] (a value added twice is kept once).
    /// `UnknownType` if the type is not registered; `InvalidTypeDecl` if the field is not marked or a value is empty.
    pub fn allow_field_values(
        &mut self,
        ty: &str,
        field: &str,
        values: &[&str],
    ) -> Result<(), RegistryError> {
        self.touch();
        self.str_field(ty, field)?;
        let bad = || RegistryError::InvalidTypeDecl(ty.to_string());
        if values.iter().any(|v| v.is_empty()) {
            return Err(bad());
        }
        let set = self
            .field_allowed
            .get_mut(&(ty.to_string(), field.to_string()))
            .ok_or_else(bad)?;
        for v in values {
            set.entry((*v).to_string()).or_insert(None);
        }
        Ok(())
    }

    /// Gives an allowed value of a field a description (Markdown), shown by completion and hover. A second one replaces the
    /// first. `UnknownType` if the type is not registered; `InvalidTypeDecl` if the value is not allowed for the field.
    pub fn field_value_doc(
        &mut self,
        ty: &str,
        field: &str,
        value: &str,
        text: &str,
    ) -> Result<(), RegistryError> {
        self.touch();
        self.str_field(ty, field)?;
        let slot = self
            .field_allowed
            .get_mut(&(ty.to_string(), field.to_string()))
            .and_then(|set| set.get_mut(value))
            .ok_or_else(|| RegistryError::InvalidTypeDecl(ty.to_string()))?;
        *slot = Some(text.to_string());
        Ok(())
    }

    /// The values allowed for the field `field` of the `struct` `ty`, when it is marked ([`Registry::allowed_field_values`]).
    pub fn allowed_field(&self, ty: &str, field: &str) -> Option<&AllowedValues> {
        if self.field_allowed.is_empty() {
            return None;
        }
        self.field_allowed.get(&(ty.to_string(), field.to_string()))
    }

    /// Gives the `int` field `field` of the registered `struct` `ty` a range. Values that come from the host into scripts
    /// (answers of stop commands, values read from JSON) must be in it, and integer constants that scripts write for the
    /// field must be in it (`value_out_of_range`). `UnknownType` if the type is not registered; `InvalidTypeDecl` if it has
    /// no `int` field `field`, the field already has a range or the ends are out of order.
    pub fn field_range(
        &mut self,
        ty: &str,
        field: &str,
        range: impl Into<IntRange>,
    ) -> Result<(), RegistryError> {
        self.touch();
        let range = range.into();
        let Some(d) = crate::value::find_type(&self.types, ty) else {
            return Err(RegistryError::UnknownType {
                name: ty.to_string(),
                used_by: ty.to_string(),
            });
        };
        let bad = || RegistryError::InvalidTypeDecl(ty.to_string());
        let is_int = matches!(&d.kind, crate::value::TypeKind::Struct { fields }
            if fields.iter().any(|(n, t)| **n == *field && *t == Ty::Int));
        let key = (ty.to_string(), field.to_string());
        if !is_int || !range.is_valid() || self.field_ranges.contains_key(&key) {
            return Err(bad());
        }
        self.field_ranges.insert(key, range);
        Ok(())
    }

    /// The range of the field `field` of the `struct` `ty` ([`Registry::field_range`]).
    pub fn field_range_of(&self, ty: &str, field: &str) -> Option<IntRange> {
        if self.field_ranges.is_empty() {
            return None;
        }
        self.field_ranges
            .get(&(ty.to_string(), field.to_string()))
            .copied()
    }

    /// Gives the `int` parameter `param` of a command a range. Integer constants that scripts write for it must be in it
    /// (`value_out_of_range`); other values are checked before the command is called (the runtime error
    /// `core.arg_out_of_range`), so the host's function only gets values in the range. `UnknownCommand` if the command
    /// does not exist; `InvalidParams` if no parameter has that name, it is not `int`, it rewrites the caller's place, it
    /// already has a range, its default value is out of the range or the ends are out of order.
    pub fn param_range(
        &mut self,
        command: &str,
        param: &str,
        range: impl Into<IntRange>,
    ) -> Result<(), RegistryError> {
        self.touch();
        let range = range.into();
        let Some(d) = self.find_canonical(command) else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        let bad = || RegistryError::InvalidParams(command.to_string());
        let i = d
            .params
            .iter()
            .position(|p| p.as_deref() == Some(param))
            .ok_or_else(bad)?;
        let default_ok = match &d.defaults[i] {
            Some(Value::Int(v)) => range.contains(*v),
            Some(_) => false,
            None => true,
        };
        if d.args[i] != Ty::Int
            || d.muts.get(i) == Some(&true)
            || !default_ok
            || !range.is_valid()
            || d.ranges.get(i).is_some_and(Option::is_some)
        {
            return Err(bad());
        }
        let n = d.args.len();
        let set = |ranges: &mut Vec<Option<IntRange>>| {
            ranges.resize(n, None);
            ranges[i] = Some(range);
        };
        if let Some(s) = self.stops.iter_mut().find(|s| s.name == command) {
            set(&mut s.ranges);
        } else if let Some(nd) = self.natives.iter_mut().find(|nd| nd.name == command) {
            set(&mut alloc::sync::Arc::make_mut(nd).ranges);
        }
        Ok(())
    }

    /// Gives the `int` return value of a command a range. An answer to a stop command out of the range is the error
    /// `answer_out_of_range` (the VM stays at the stop point); an effect or query command that returns a value out of the
    /// range is the runtime error `core.return_out_of_range`. `UnknownCommand` if the command does not exist;
    /// `InvalidParams` if it does not return `int` (commands with type parameters included), it already has a range or the
    /// ends are out of order.
    pub fn returns_range(
        &mut self,
        command: &str,
        range: impl Into<IntRange>,
    ) -> Result<(), RegistryError> {
        self.touch();
        let range = range.into();
        let bad = || RegistryError::InvalidParams(command.to_string());
        if !range.is_valid() {
            return Err(bad());
        }
        let slot = if let Some(s) = self.stops.iter_mut().find(|s| s.name == command) {
            (s.ret == Ty::Int && s.type_param.is_none()).then_some(&mut s.returns_range)
        } else if let Some(nd) = self.natives.iter_mut().find(|nd| nd.name == command) {
            let nd = alloc::sync::Arc::make_mut(nd);
            (nd.ret == Ty::Int && nd.type_param.is_none()).then_some(&mut nd.returns_range)
        } else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        match slot {
            Some(r) if r.is_none() => {
                *r = Some(range);
                Ok(())
            }
            _ => Err(bad()),
        }
    }

    /// The first `int` of a value out of its range: the value itself against `top` (with the name to show), then the
    /// fields of the `struct`s inside it ([`Registry::field_range`]).
    pub(crate) fn range_break(
        &self,
        top: Option<(&str, IntRange)>,
        value: &Value,
    ) -> Option<RangeBreak> {
        if let (Some((place, r)), Value::Int(v)) = (top, value)
            && !r.contains(*v)
        {
            return Some(RangeBreak {
                place: place.to_string(),
                value: *v,
                range: r,
            });
        }
        if self.field_ranges.is_empty() {
            return None;
        }
        self.field_break(value)
    }

    fn field_break(&self, value: &Value) -> Option<RangeBreak> {
        use crate::value::OptionValue;
        match value {
            Value::Struct(st) => {
                for (name, v) in st.fields() {
                    if let Value::Int(x) = v
                        && let Some(r) = self.field_range_of(st.ty(), name)
                        && !r.contains(*x)
                    {
                        return Some(RangeBreak {
                            place: format!("{}.{name}", st.ty()),
                            value: *x,
                            range: r,
                        });
                    }
                    if let Some(b) = self.field_break(v) {
                        return Some(b);
                    }
                }
                None
            }
            Value::Tuple(st) => st.values().iter().find_map(|v| self.field_break(v)),
            Value::List(items) => items.as_slice().iter().find_map(|v| self.field_break(v)),
            Value::Map(m) => m
                .entries()
                .find_map(|(k, v)| self.field_break(k).or_else(|| self.field_break(v))),
            Value::Option(OptionValue(Some(v))) => self.field_break(v),
            Value::Result(r) => self.field_break(r.get().unwrap_or_else(|e| e)),
            Value::Enum(e) => e.args().iter().find_map(|v| self.field_break(v)),
            _ => None,
        }
    }

    fn str_field(&self, ty: &str, field: &str) -> Result<(), RegistryError> {
        let Some(d) = crate::value::find_type(&self.types, ty) else {
            return Err(RegistryError::UnknownType {
                name: ty.to_string(),
                used_by: ty.to_string(),
            });
        };
        match &d.kind {
            crate::value::TypeKind::Struct { fields }
                if fields.iter().any(|(n, t)| **n == *field && *t == Ty::Str) =>
            {
                Ok(())
            }
            _ => Err(RegistryError::InvalidTypeDecl(ty.to_string())),
        }
    }

    /// The index of the parameter `param` of a command, which can have allowed values (`str`, no default value, not
    /// rewriting).
    fn str_param(&self, command: &str, param: &str) -> Result<usize, RegistryError> {
        let Some(d) = self.find_canonical(command) else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        let (args, params, defaults, muts) = (&d.args, &d.params, &d.defaults, &d.muts);
        let bad = || RegistryError::InvalidParams(command.to_string());
        let i = params
            .iter()
            .position(|p| p.as_deref() == Some(param))
            .ok_or_else(bad)?;
        if args[i] != Ty::Str || defaults[i].is_some() || muts.get(i) == Some(&true) {
            return Err(bad());
        }
        Ok(i)
    }

    /// Marks parameter `param` (`map<str, T>`) of a command as one whose keys are decided by the value of the parameter
    /// `by`, which must have allowed values ([`Registry::allowed_values`]). Scripts can write only a `map` literal there
    /// whose keys are string literals allowed for that value ([`Registry::allow_keys`]); otherwise compiling gives
    /// `key_not_allowed`, or `literal_required`. `UnknownCommand` if the command does not exist; `InvalidParams` if a
    /// parameter is missing, `param` is not `map<str, T>` or rewrites the caller's place, `by` has no allowed values, or
    /// `param` is already marked.
    pub fn allowed_keys(
        &mut self,
        command: &str,
        param: &str,
        by: &str,
    ) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.find_canonical(command) else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        let bad = || RegistryError::InvalidParams(command.to_string());
        let index = |name: &str| d.params.iter().position(|p| p.as_deref() == Some(name));
        let (Some(i), Some(b)) = (index(param), index(by)) else {
            return Err(bad());
        };
        let is_str_map = matches!(&d.args[i], Ty::Map(k, _) if **k == Ty::Str);
        let key = (command.to_string(), i);
        if !is_str_map
            || d.muts.get(i) == Some(&true)
            || !self.allowed.contains_key(&(command.to_string(), b))
            || self.allowed_keys.contains_key(&key)
        {
            return Err(bad());
        }
        self.allowed_keys.insert(
            key,
            AllowedKeys {
                by: b,
                keys: Default::default(),
            },
        );
        Ok(())
    }

    /// Adds keys that the `map` parameter `param` (marked with [`Registry::allowed_keys`]) allows when the deciding
    /// parameter is `value` (a key added twice is kept once). `UnknownCommand` if the command does not exist;
    /// `InvalidParams` if the parameter is not marked, `value` is not allowed for the deciding parameter, or a key is empty.
    pub fn allow_keys(
        &mut self,
        command: &str,
        param: &str,
        value: &str,
        keys: &[&str],
    ) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.find_canonical(command) else {
            return Err(RegistryError::UnknownCommand(command.to_string()));
        };
        let bad = || RegistryError::InvalidParams(command.to_string());
        let i = d
            .params
            .iter()
            .position(|p| p.as_deref() == Some(param))
            .ok_or_else(bad)?;
        let key = (command.to_string(), i);
        let Some(marked) = self.allowed_keys.get(&key) else {
            return Err(bad());
        };
        let value_ok = self
            .allowed
            .get(&(command.to_string(), marked.by))
            .is_some_and(|set| set.contains_key(value));
        if !value_ok || keys.iter().any(|k| k.is_empty()) {
            return Err(bad());
        }
        if !keys.is_empty()
            && let Some(marked) = self.allowed_keys.get_mut(&key)
        {
            let set = marked.keys.entry(value.to_string()).or_default();
            for k in keys {
                set.entry((*k).to_string()).or_insert(None);
            }
        }
        Ok(())
    }

    /// The keys allowed for parameter `index` of a command, when it is marked ([`Registry::allowed_keys`]).
    pub(crate) fn allowed_keys_for(&self, command: &str, index: usize) -> Option<&AllowedKeys> {
        if self.allowed_keys.is_empty() {
            return None;
        }
        self.allowed_keys.get(&(command.to_string(), index))
    }
}

#[cfg(feature = "compiler")]
/// Adds the public `struct`s and `enum`s that a parsed package source declares (none when it has syntax errors).
fn push_source_types(
    package: &str,
    ast: &crate::syntax::ast::Module,
    diags: &[crate::diag::Diagnostic],
    out: &mut Vec<SourceType>,
) {
    if diags
        .iter()
        .any(|d| d.severity == crate::diag::Severity::Error)
    {
        return;
    }
    for t in ast
        .types
        .iter()
        .filter(|t| !ast.privates.iter().any(|(n, _)| *n == t.name))
    {
        out.push(SourceType {
            name: format!("{package}{}{}", crate::base::ident::PATH_SEP, t.name),
            is_struct: matches!(t.kind, crate::syntax::ast::TypeDeclKind::Struct(_)),
            params: t.type_params.len(),
        });
    }
}
