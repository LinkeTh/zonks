//! Typed indices and the vectors indexed by them, in the spirit of rustc's
//! `IndexVec`: a layering's vertices, layers and open groups each have
//! their own index type, and the dense per-vertex, per-layer and
//! per-cluster vectors are indexed only by theirs. Indexing compiles to
//! the plain slice access, bounds-checked.
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

/// A typed index: a `usize` position in its vectors.
pub(crate) trait Idx: Copy + Eq + Ord + std::hash::Hash + std::fmt::Debug {
    fn new(index: usize) -> Self;
    fn index(self) -> usize;
}

/// Defines a typed index over `usize` (ordered as its position).
macro_rules! index_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        pub(crate) struct $name(usize);
        impl $name {
            #[inline]
            pub(crate) const fn new(index: usize) -> Self {
                Self(index)
            }
            /// The position in this index's vectors.
            #[inline]
            pub(crate) const fn index(self) -> usize {
                self.0
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
        impl $crate::ix::Idx for $name {
            #[inline]
            fn new(index: usize) -> Self {
                Self(index)
            }
            #[inline]
            fn index(self) -> usize {
                self.0
            }
        }
    };
}
pub(crate) use index_type;

index_type!(
    /// A vertex of a layering (`order::Layered::nodes`).
    VertexIx
);
index_type!(
    /// A layer of a layering (`order::Layered::layers`), first to last.
    LayerIx
);

/// A vector indexed by `I`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct IxVec<I, T> {
    raw: Vec<T>,
    _index: PhantomData<fn(&I)>,
}

impl<I: Idx, T: std::fmt::Debug> std::fmt::Debug for IxVec<I, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.raw.fmt(f)
    }
}

impl<I, T> Default for IxVec<I, T> {
    fn default() -> Self {
        Self::from_raw(Vec::new())
    }
}

impl<I, T> IxVec<I, T> {
    #[inline]
    pub(crate) fn from_raw(raw: Vec<T>) -> Self {
        Self { raw, _index: PhantomData }
    }
    #[inline]
    pub(crate) const fn new() -> Self {
        Self {
            raw: Vec::new(),
            _index: PhantomData,
        }
    }
    /// `n` copies of `value`.
    #[inline]
    pub(crate) fn filled(n: usize, value: T) -> Self
    where
        T: Clone,
    {
        Self::from_raw(vec![value; n])
    }
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.raw.len()
    }
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }
    #[inline]
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> {
        self.raw.iter()
    }
    #[inline]
    pub(crate) fn resize(&mut self, n: usize, value: T)
    where
        T: Clone,
    {
        self.raw.resize(n, value);
    }
    #[inline]
    pub(crate) fn fill(&mut self, value: T)
    where
        T: Clone,
    {
        self.raw.fill(value);
    }
    /// The elements as a plain slice (position order), for tests.
    #[cfg(test)]
    #[inline]
    pub(crate) fn as_raw(&self) -> &[T] {
        &self.raw
    }
    #[cfg(test)]
    pub(crate) fn as_raw_mut(&mut self) -> &mut [T] {
        &mut self.raw
    }
}

impl<I: Idx, T> IxVec<I, T> {
    /// Appends `value`; its index.
    #[inline]
    pub(crate) fn push(&mut self, value: T) -> I {
        let index = I::new(self.raw.len());
        self.raw.push(value);
        index
    }
    /// The index the next `push` returns.
    #[inline]
    pub(crate) fn next_index(&self) -> I {
        I::new(self.raw.len())
    }
    #[inline]
    pub(crate) fn get(&self, index: I) -> Option<&T> {
        self.raw.get(index.index())
    }
    #[inline]
    pub(crate) fn get_mut(&mut self, index: I) -> Option<&mut T> {
        self.raw.get_mut(index.index())
    }
    #[inline]
    pub(crate) fn swap(&mut self, a: I, b: I) {
        self.raw.swap(a.index(), b.index());
    }
    /// Every index, in order.
    #[inline]
    pub(crate) fn indices(&self) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + Clone + use<I, T> {
        (0..self.raw.len()).map(I::new)
    }
    /// Each element with its index, in order.
    #[inline]
    pub(crate) fn iter_enumerated(&self) -> impl DoubleEndedIterator<Item = (I, &T)> + ExactSizeIterator {
        self.raw.iter().enumerate().map(|(i, v)| (I::new(i), v))
    }
}

impl<I: Idx, T> Index<I> for IxVec<I, T> {
    type Output = T;
    #[inline]
    fn index(&self, index: I) -> &T {
        &self.raw[index.index()]
    }
}

impl<I: Idx, T> IndexMut<I> for IxVec<I, T> {
    #[inline]
    fn index_mut(&mut self, index: I) -> &mut T {
        &mut self.raw[index.index()]
    }
}

impl<I, T> From<Vec<T>> for IxVec<I, T> {
    fn from(raw: Vec<T>) -> Self {
        Self::from_raw(raw)
    }
}

impl<I, T> FromIterator<T> for IxVec<I, T> {
    fn from_iter<It: IntoIterator<Item = T>>(iter: It) -> Self {
        Self::from_raw(iter.into_iter().collect())
    }
}

impl<I, T> Extend<T> for IxVec<I, T> {
    fn extend<It: IntoIterator<Item = T>>(&mut self, iter: It) {
        self.raw.extend(iter);
    }
}

impl<'a, I, T> IntoIterator for &'a IxVec<I, T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.raw.iter()
    }
}

impl<'a, I, T> IntoIterator for &'a mut IxVec<I, T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.raw.iter_mut()
    }
}

impl<I, T> IntoIterator for IxVec<I, T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.raw.into_iter()
    }
}

#[cfg(test)]
mod tests;
