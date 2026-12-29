//! Read-only data that the host lends to commands.

use crate::base::hash::HashMap;
use alloc::sync::Arc;
use core::any::{Any, TypeId};

/// Read-only data that the host lends to commands, one value per type ([`crate::VmConfig::host_data`],
/// [`crate::Vm::set_host_data`]). Commands read it with [`crate::Ctx::host`]. It is not saved and not part of any
/// fingerprint. Cloning shares the values.
#[derive(Clone, Default)]
pub struct HostData(HashMap<TypeId, Arc<dyn Any + Send + Sync>>);

impl HostData {
    /// Puts `data`, replacing a value of the same type.
    pub fn insert<T: Any + Send + Sync>(&mut self, data: Arc<T>) {
        self.0.insert(TypeId::of::<T>(), data);
    }

    /// Removes the value of type `T` and returns it.
    pub fn remove<T: Any + Send + Sync>(&mut self) -> Option<Arc<T>> {
        self.0
            .remove(&TypeId::of::<T>())
            .and_then(|d| d.downcast().ok())
    }

    /// The value of type `T`, `None` if none was put.
    pub fn get<T: Any + Send + Sync>(&self) -> Option<&T> {
        self.0.get(&TypeId::of::<T>())?.downcast_ref()
    }
}

impl core::fmt::Debug for HostData {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "HostData({} values)", self.0.len())
    }
}
