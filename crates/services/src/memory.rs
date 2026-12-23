//! Bytes a service's state owns, for `ManagedService::memory_bytes`.

use std::path::PathBuf;
use std::sync::Arc;

/// Heap bytes a value keeps alive (capacity, not length), beyond its own
/// `size_of`. Types with nothing on the heap use the default.
pub(crate) trait HeapSize {
    fn heap_size(&self) -> usize {
        0
    }
}

/// `heap_size!(Type { field, .. })` sums the listed fields (the ones that own
/// heap memory); `heap_size!(A, B)` marks types that own none.
macro_rules! heap_size {
    ($ty:ty { $($field:tt),* $(,)? }) => {
        impl $crate::memory::HeapSize for $ty {
            fn heap_size(&self) -> usize {
                0 $(+ $crate::memory::HeapSize::heap_size(&self.$field))*
            }
        }
    };
    ($($ty:ty),* $(,)?) => {
        $(impl $crate::memory::HeapSize for $ty {})*
    };
}
pub(crate) use heap_size;

/// `size_of` plus the heap of what `data` holds now.
pub(crate) fn memory_bytes<T: HeapSize>(data: &futures_signals::signal::Mutable<T>) -> usize {
    size_of::<T>() + data.lock_ref().heap_size()
}

heap_size!(u8, u32);

impl HeapSize for String {
    fn heap_size(&self) -> usize {
        self.capacity()
    }
}

impl HeapSize for PathBuf {
    fn heap_size(&self) -> usize {
        self.capacity()
    }
}

impl HeapSize for zbus::zvariant::OwnedObjectPath {
    fn heap_size(&self) -> usize {
        self.as_str().len()
    }
}

impl<T: HeapSize> HeapSize for Option<T> {
    fn heap_size(&self) -> usize {
        self.as_ref().map_or(0, T::heap_size)
    }
}

impl<T: HeapSize> HeapSize for Vec<T> {
    fn heap_size(&self) -> usize {
        self.capacity() * size_of::<T>() + self.iter().map(T::heap_size).sum::<usize>()
    }
}

impl<A: HeapSize, B: HeapSize> HeapSize for (A, B) {
    fn heap_size(&self) -> usize {
        self.0.heap_size() + self.1.heap_size()
    }
}

impl<T: HeapSize> HeapSize for Box<T> {
    fn heap_size(&self) -> usize {
        size_of::<T>() + T::heap_size(self)
    }
}

/// Counted in full: the service is what keeps it alive.
impl<T: HeapSize> HeapSize for Arc<T> {
    fn heap_size(&self) -> usize {
        size_of::<T>() + T::heap_size(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Track {
        title: String,
        artists: Vec<String>,
        art: Option<PathBuf>,
    }
    heap_size!(Track {
        title,
        artists,
        art
    });

    #[test]
    fn heap_size_sums_the_listed_fields() {
        let track = Track {
            title: String::with_capacity(8),
            artists: vec![String::with_capacity(4)],
            art: None,
        };
        assert_eq!(track.heap_size(), 8 + size_of::<String>() + 4);
    }
}
