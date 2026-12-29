//! A type-erased container for state slices.

use alloc::sync::Arc;

use super::*;

/// A type-erased state slice.
pub(crate) trait SliceObj: Send + Sync {
    /// Clones the slice.
    fn clone_box(&self) -> Box<dyn SliceObj>;
    /// Turns the slice into `postcard` bytes (`Err` if it cannot be serialized).
    fn to_bytes(&self) -> Result<Vec<u8>, ()>;
    /// Borrows it as `Any` (for converting to the concrete type).
    fn as_any(&self) -> &dyn Any;
    /// Borrows it as `Any` in a mutable form.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// An implementation of `SliceObj` that holds a value of type `T`.
pub(super) struct Typed<T>(T);

impl<T: Clone + Serialize + Send + Sync + 'static> SliceObj for Typed<T> {
    fn clone_box(&self) -> Box<dyn SliceObj> {
        Box::new(Typed(self.0.clone()))
    }
    fn to_bytes(&self) -> Result<Vec<u8>, ()> {
        postcard::to_allocvec(&self.0).map_err(|_| ())
    }
    fn as_any(&self) -> &dyn Any {
        &self.0
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        &mut self.0
    }
}

/// One state slice (a type-erased container that can be cloned and serialized).
///
/// Clones share the slice (snapshots hold the VM's slices without copying them); changing one through
/// [`SliceBox::downcast_mut`] copies it first if it is shared.
pub(crate) struct SliceBox {
    pub(super) inner: Arc<dyn SliceObj>,
}

impl SliceBox {
    /// Makes a type-erased slice from a value.
    pub(crate) fn new<T: Clone + Serialize + Send + Sync + 'static>(value: T) -> Self {
        Self {
            inner: Arc::new(Typed(value)),
        }
    }

    /// Turns the slice into `postcard` bytes (`Err` if it cannot be serialized).
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, ()> {
        self.inner.to_bytes()
    }

    /// Borrows it as type `T`. `None` if the type differs.
    pub(crate) fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.inner.as_any().downcast_ref::<T>()
    }

    /// Borrows it as type `T` in a mutable form. `None` if the type differs.
    pub(crate) fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> {
        if !self.inner.as_any().is::<T>() {
            return None;
        }
        if Arc::get_mut(&mut self.inner).is_none() {
            self.inner = Arc::from(self.inner.clone_box());
        }
        Arc::get_mut(&mut self.inner)?
            .as_any_mut()
            .downcast_mut::<T>()
    }
}

impl Clone for SliceBox {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl core::fmt::Debug for SliceBox {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SliceBox(..)")
    }
}

/// The cues of one package, type-erased (never serialized).
pub(crate) trait CueObj: Send + Sync {
    fn clone_box(&self) -> Box<dyn CueObj>;
    fn len(&self) -> usize;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<C: Cues> CueObj for C {
    fn clone_box(&self) -> Box<dyn CueObj> {
        Box::new(self.clone())
    }
    fn len(&self) -> usize {
        Cues::len(self)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The cues of one package.
pub(crate) struct CueBox(Box<dyn CueObj>);

impl CueBox {
    pub(crate) fn new<C: Cues>(cues: C) -> Self {
        Self(Box::new(cues))
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.0.as_any().downcast_ref::<T>()
    }

    pub(crate) fn downcast_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.0.as_any_mut().downcast_mut::<T>()
    }
}

impl Clone for CueBox {
    fn clone(&self) -> Self {
        Self(self.0.clone_box())
    }
}

impl core::fmt::Debug for CueBox {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "CueBox(..)")
    }
}

/// A function that returns, from `(saved version, bytes)`, the slice and whether `migrate` was used.
pub(crate) type LoadSliceFn = fn(u32, &[u8]) -> Result<(SliceBox, bool), MigrateError>;

/// The type-erased information of one registered package (held by `Registry`).
#[derive(Debug, Clone)]
pub(crate) struct PackageEntry {
    pub name: String,
    pub version: u32,
    pub persistent_version: u32,
    /// `Package::RULES_VERSION`.
    pub rules_version: u32,
    pub depends: Vec<String>,
    /// The namespace written in `use` (`std` for standard packages; `None` is `use name`).
    pub namespace: Option<String>,
    /// Whether `State` is `()` (not put into saves).
    pub unit_state: bool,
    /// Whether `Persistent` is `()` (not put into persistent data).
    pub unit_persistent: bool,
    pub new_state: fn() -> SliceBox,
    pub new_persistent: fn() -> SliceBox,
    /// From `(saved version, bytes)`, the slice and whether `migrate` was used.
    pub load_state: LoadSliceFn,
    pub load_persistent: LoadSliceFn,
    /// Makes empty cues (`Package::Cues::default()`).
    pub new_cues: fn() -> CueBox,
    /// The script source of the package (`PackageReg::source`).
    pub source: Option<String>,
    /// The sources of the modules under the package (`PackageReg::module`): the path from the package's module and the
    /// source, in registration order.
    pub modules: Vec<(String, String)>,
}

impl PackageEntry {
    /// The path written in `use` (`std::log`, or the package name without a namespace).
    pub(crate) fn use_path(&self) -> String {
        match self.namespace.as_deref() {
            Some(ns) => format!("{ns}::{}", self.name),
            None => self.name.clone(),
        }
    }

    #[cfg(feature = "json")]
    /// A package without state, made from a declaration file (only for checking; cannot run in a VM).
    pub(crate) fn decl_only(
        name: &str,
        version: u32,
        depends: Vec<String>,
        namespace: Option<String>,
    ) -> Self {
        Self {
            name: name.to_string(),
            version,
            persistent_version: 1,
            rules_version: 1,
            source: None,
            modules: Vec::new(),
            depends,
            namespace,
            unit_state: true,
            unit_persistent: true,
            new_state: || SliceBox::new(()),
            new_persistent: || SliceBox::new(()),
            load_state: |_, _| Ok((SliceBox::new(()), false)),
            load_persistent: |_, _| Ok((SliceBox::new(()), false)),
            new_cues: || CueBox::new(()),
        }
    }

    /// Makes the registration information of package `P`.
    pub(crate) fn of<P: Package>() -> Self {
        Self {
            name: P::NAME.to_string(),
            version: P::VERSION,
            persistent_version: P::PERSISTENT_VERSION,
            rules_version: P::RULES_VERSION,
            source: None,
            modules: Vec::new(),
            depends: P::DEPENDS.iter().map(|d| (*d).to_string()).collect(),
            namespace: package_namespace::<P>().map(str::to_string),
            unit_state: core::any::TypeId::of::<P::State>() == core::any::TypeId::of::<()>(),
            unit_persistent: core::any::TypeId::of::<P::Persistent>()
                == core::any::TypeId::of::<()>(),
            new_state: || SliceBox::new(P::State::default()),
            new_persistent: || SliceBox::new(P::Persistent::default()),
            load_state: |version, raw| {
                if version == P::VERSION {
                    let v: P::State = decode_slice(raw)?;
                    Ok((SliceBox::new(v), false))
                } else {
                    Ok((SliceBox::new(P::migrate(version, raw)?), true))
                }
            },
            new_cues: || CueBox::new(P::Cues::default()),
            load_persistent: |version, raw| {
                if version == P::PERSISTENT_VERSION {
                    let v: P::Persistent = decode_slice(raw)?;
                    Ok((SliceBox::new(v), false))
                } else {
                    Ok((SliceBox::new(P::migrate_persistent(version, raw)?), true))
                }
            },
        }
    }
}

/// The namespace of package `P` in `use` (`STD` is `std`).
pub(crate) fn package_namespace<P: Package>() -> Option<&'static str> {
    if P::STD { Some("std") } else { P::NAMESPACE }
}
