//! A value made once and shared after (`OnceLock` with `std`; without it, a spin lock that is only tried).

/// Holds a value that is made on first use and shared after (shapes and names of types).
///
/// Without the feature `std`, the cell is a spin lock that is only tried, never waited on: if the lock is busy (another core
/// or an interrupt handler is using the cell), the value is made again for that use. Values built from it stay equal; only
/// the sharing is lost for that use, and no use can deadlock.
#[doc(hidden)]
pub struct OnceShared<T> {
    #[cfg(feature = "std")]
    cell: std::sync::OnceLock<T>,
    #[cfg(not(feature = "std"))]
    cell: spin::mutex::SpinMutex<Option<T>>,
}

impl<T: Clone> OnceShared<T> {
    /// An empty cell.
    #[expect(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            #[cfg(feature = "std")]
            cell: std::sync::OnceLock::new(),
            #[cfg(not(feature = "std"))]
            cell: spin::mutex::SpinMutex::new(None),
        }
    }

    /// The value, made with `make` the first time.
    pub fn get(&self, make: impl FnOnce() -> T) -> T {
        #[cfg(feature = "std")]
        return self.cell.get_or_init(make).clone();
        #[cfg(not(feature = "std"))]
        match self.cell.try_lock() {
            Some(mut slot) => slot.get_or_insert_with(make).clone(),
            None => make(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_made_once() {
        let cell = OnceShared::new();
        let mut made = 0;
        let a = cell.get(|| {
            made += 1;
            alloc::sync::Arc::new(1)
        });
        let b = cell.get(|| {
            made += 1;
            alloc::sync::Arc::new(2)
        });
        assert_eq!(made, 1);
        assert!(alloc::sync::Arc::ptr_eq(&a, &b));
    }
}
