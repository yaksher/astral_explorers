//! Temporary, per-step storage. Keep common small solves on the stack,
//! and spill larger ones without making a vehicle's size a stack limit.
use std::ops::{Deref, DerefMut};

const INLINE: usize = 32;

pub(crate) enum Scratch<T> {
    Local([T; INLINE], usize),
    Heap(Vec<T>),
}

impl<T: Copy> Scratch<T> {
    #[inline]
    pub(crate) fn new(len: usize, initial: T) -> Self {
        if len <= INLINE {
            Self::Local([initial; INLINE], len)
        } else {
            Self::Heap(vec![initial; len])
        }
    }
}

impl<T> Deref for Scratch<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        match self {
            Self::Local(data, len) => &data[..*len],
            Self::Heap(data) => data,
        }
    }
}

impl<T> DerefMut for Scratch<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        match self {
            Self::Local(data, len) => &mut data[..*len],
            Self::Heap(data) => data,
        }
    }
}

impl<'a, T> IntoIterator for &'a Scratch<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Scratch<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
