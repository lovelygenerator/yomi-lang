//! Registering command aliases, descriptions, parameter names and default values.

use super::*;

impl Registry {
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

    /// Adds a description to a command, variable or type (`doc` in declaration files). `UnknownCommand` if the name does not
    /// exist.
    pub fn doc(&mut self, name: &str, text: &str) -> Result<(), RegistryError> {
        self.touch();
        let text = Some(text.to_string());
        if let Some(d) = self.stops.iter_mut().find(|d| d.name == name) {
            d.doc = text;
        } else if let Some(d) = self.natives.iter_mut().find(|d| d.name == name) {
            d.doc = text;
        } else if let Some(d) = self.vars.iter_mut().find(|d| d.name == name) {
            d.doc = text;
        } else if let Some(i) = self.types.iter().position(|d| d.name == name) {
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
        } else if let Some(d) = self.natives.iter_mut().find(|d| d.name == command) {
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
    /// omit parameters with defaults (section 3.5 of `spec/language/03-statements/`).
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
            } else if let Some(d) = self.natives.iter_mut().find(|d| d.name == command) {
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
    /// it returns (`spec/host/01-execution.md`, 1.9). `UnknownCommand` if the command does not exist, `InvalidParams` if it
    /// is a stop command.
    pub fn charge_by_size(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.natives.iter_mut().find(|d| d.name == command) else {
            return Err(if self.find_command(command).is_some() {
                RegistryError::InvalidParams(command.to_string())
            } else {
                RegistryError::UnknownCommand(command.to_string())
            });
        };
        d.sized = true;
        Ok(())
    }

    /// Lets scripts call a query command of two parameters in the infix form `left name right` (section 3.2 of
    /// `spec/language/03-statements/`). `UnknownCommand` if the command does not exist, `InvalidParams` if it is not a
    /// query, does not have two parameters, has defaults, or its name is a contextual word.
    pub fn infix(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.natives.iter_mut().find(|d| d.name == command) else {
            return Err(if self.find_command(command).is_some() {
                RegistryError::InvalidParams(command.to_string())
            } else {
                RegistryError::UnknownCommand(command.to_string())
            });
        };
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

    /// Makes an effect or query command one that only the source of its package (`spec/host/03-packages.md` 3.1a) can
    /// call; calling it from elsewhere is the diagnostic `internal_command`. `UnknownCommand` if the command does not exist,
    /// `InvalidParams` if it is a stop command.
    pub(crate) fn internal(&mut self, command: &str) -> Result<(), RegistryError> {
        self.touch();
        let Some(d) = self.natives.iter_mut().find(|d| d.name == command) else {
            return Err(if self.find_command(command).is_some() {
                RegistryError::InvalidParams(command.to_string())
            } else {
                RegistryError::UnknownCommand(command.to_string())
            });
        };
        d.internal = true;
        Ok(())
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

    /// The packages with a source: the path written in `use` (`std::log`), the package name and the source.
    pub(crate) fn package_sources(&self) -> impl Iterator<Item = (String, &str, &str)> {
        self.packages.iter().filter_map(|e| {
            let src = e.source.as_deref()?;
            let path = match e.namespace.as_deref() {
                Some(ns) => format!("{ns}::{}", e.name),
                None => e.name.clone(),
            };
            Some((path, e.name.as_str(), src))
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
            return Err(if self.find_command(command).is_some() {
                RegistryError::InvalidParams(command.to_string())
            } else {
                RegistryError::UnknownCommand(command.to_string())
            });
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
