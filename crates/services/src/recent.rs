//! A bounded history, newest first.

use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};

/// At most `CAP` items, newest first. Reads go through the slice it derefs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Recent<T, const CAP: usize>(Vec<T>);

impl<T, const CAP: usize> Recent<T, CAP> {
    /// Put `item` first; returns what fell off the end.
    pub fn push(&mut self, item: T) -> Vec<T> {
        self.0.insert(0, item);
        self.0.split_off(self.0.len().min(CAP))
    }

    /// [`Self::push`] after dropping any item `same` as `item`.
    pub fn push_by(&mut self, item: T, same: impl Fn(&T, &T) -> bool) -> Vec<T> {
        self.0.retain(|old| !same(old, &item));
        self.push(item)
    }

    pub fn remove(&mut self, pred: impl FnMut(&mut T) -> bool) -> Vec<T> {
        self.0.extract_if(.., pred).collect()
    }

    /// One past the highest id, or 1 when empty.
    pub fn next_id(&self, id: impl Fn(&T) -> u64) -> u64 {
        self.0.iter().map(id).max().map_or(1, |max| max + 1)
    }
}

impl<T, const CAP: usize> Default for Recent<T, CAP> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// Truncates to CAP.
impl<T, const CAP: usize> From<Vec<T>> for Recent<T, CAP> {
    fn from(mut items: Vec<T>) -> Self {
        items.truncate(CAP);
        Self(items)
    }
}

impl<T, const CAP: usize> Deref for Recent<T, CAP> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.0
    }
}

impl<T, const CAP: usize> DerefMut for Recent<T, CAP> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.0
    }
}

impl<T: crate::memory::HeapSize, const CAP: usize> crate::memory::HeapSize for Recent<T, CAP> {
    fn heap_size(&self) -> usize {
        self.0.heap_size()
    }
}

#[cfg(test)]
mod tests {
    use super::Recent;

    #[test]
    fn a_repeat_moves_to_the_front_once() {
        let mut recent = Recent::<(&str, u32), 3>::default();
        for item in [("a", 1), ("b", 2), ("a", 3)] {
            recent.push_by(item, |old, new| old.0 == new.0);
        }
        assert_eq!(*recent, [("a", 3), ("b", 2)]);
    }

    #[test]
    fn the_oldest_falls_off_past_the_cap() {
        let mut recent = Recent::<u32, 2>::default();
        assert!(recent.push(1).is_empty());
        assert!(recent.push(2).is_empty());
        assert_eq!(recent.push(3), [1]);
        assert_eq!(*recent, [3, 2]);
        assert_eq!(*Recent::<u32, 2>::from(vec![9, 8, 7]), [9, 8]);
    }

    #[test]
    fn ids_continue_past_the_highest() {
        let mut recent = Recent::<u64, 5>::default();
        assert_eq!(recent.next_id(|id| *id), 1);
        recent.push(4);
        recent.push(2);
        assert_eq!(recent.next_id(|id| *id), 5);
        assert_eq!(recent.remove(|id| *id == 4), [4]);
        assert_eq!(recent.next_id(|id| *id), 3);
    }
}
