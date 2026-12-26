//! Set of physical slots, or of stable part IDs where a stage can compact.
//! Keep the first word inline for the common small vehicle. Iteration is
//! always in ascending order, including when a component spans many words.
use std::ops::{BitAndAssign, BitOrAssign, SubAssign};

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Slots {
    first: u64,
    // Canonical representation: no trailing zero words.
    rest: Vec<u64>,
}

impl Slots {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn all(len: usize) -> Self {
        if len == 0 {
            return Self::new();
        }
        let last = (len - 1) / 64;
        let mut result = Self {
            first: u64::MAX,
            rest: vec![u64::MAX; last],
        };
        *result.word_mut(last) = u64::MAX >> (63 - (len - 1) % 64);
        result
    }
    pub fn one(slot: usize) -> Self {
        let mut s = Self::new();
        s.insert(slot);
        s
    }
    pub(crate) fn word(&self, i: usize) -> u64 {
        if i == 0 {
            self.first
        } else {
            self.rest.get(i - 1).copied().unwrap_or(0)
        }
    }
    fn word_mut(&mut self, i: usize) -> &mut u64 {
        if i == 0 {
            return &mut self.first;
        }
        if i > self.rest.len() {
            self.rest.resize(i, 0);
        }
        &mut self.rest[i - 1]
    }
    fn trim(&mut self) {
        while self.rest.last() == Some(&0) {
            self.rest.pop();
        }
    }
    pub fn contains(&self, slot: usize) -> bool {
        self.word(slot / 64) & (1 << (slot % 64)) != 0
    }
    pub fn insert(&mut self, slot: usize) -> bool {
        let word = self.word_mut(slot / 64);
        let bit = 1 << (slot % 64);
        let new = *word & bit == 0;
        *word |= bit;
        new
    }
    pub fn remove(&mut self, slot: usize) -> bool {
        if !self.contains(slot) {
            return false;
        }
        *self.word_mut(slot / 64) &= !(1 << (slot % 64));
        self.trim();
        true
    }
    pub fn toggle(&mut self, slot: usize) {
        *self.word_mut(slot / 64) ^= 1 << (slot % 64);
        self.trim();
    }
    pub fn clear(&mut self) {
        self.first = 0;
        self.rest.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.first == 0 && self.rest.is_empty()
    }
    pub fn len(&self) -> usize {
        self.first.count_ones() as usize
            + self
                .rest
                .iter()
                .map(|x| x.count_ones() as usize)
                .sum::<usize>()
    }
    pub fn intersects(&self, other: &Self) -> bool {
        self.first & other.first != 0 || self.rest.iter().zip(&other.rest).any(|(a, b)| a & b != 0)
    }
    pub fn first(&self) -> Option<usize> {
        self.iter().next()
    }
    fn bits(
        mut word: u64,
        mut rest: impl Iterator<Item = u64> + Clone,
    ) -> impl Iterator<Item = usize> + Clone {
        let mut base = 0;
        std::iter::from_fn(move || {
            while word == 0 {
                word = rest.next()?;
                base += 64;
            }
            let slot = base + word.trailing_zeros() as usize;
            word &= word - 1;
            Some(slot)
        })
    }

    /// Visit one packed word in the same order as a full slot set.
    pub(crate) fn in_word(mask: u64) -> impl Iterator<Item = usize> + Clone {
        Self::bits(mask, std::iter::empty())
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> + Clone + '_ {
        Self::bits(self.first, self.rest.iter().copied())
    }

    /// Visit the members also present in either filter. Only the words
    /// needed to advance past the inline word touch the backing arrays.
    pub(crate) fn in_either<'a>(
        &'a self,
        a: &'a Self,
        b: &'a Self,
    ) -> impl Iterator<Item = usize> + 'a {
        let first = self.first & (a.first | b.first);
        let rest = self
            .rest
            .iter()
            .enumerate()
            .map(move |(i, &word)| word & (a.word(i + 1) | b.word(i + 1)));
        Self::bits(first, rest)
    }
}
impl FromIterator<usize> for Slots {
    fn from_iter<I: IntoIterator<Item = usize>>(iter: I) -> Self {
        let mut result = Self::new();
        for slot in iter {
            result.insert(slot);
        }
        result
    }
}
impl From<u64> for Slots {
    fn from(first: u64) -> Self {
        Self {
            first,
            rest: Vec::new(),
        }
    }
}
impl PartialEq<u64> for Slots {
    fn eq(&self, other: &u64) -> bool {
        self.rest.is_empty() && self.first == *other
    }
}
impl BitOrAssign<&Slots> for Slots {
    fn bitor_assign(&mut self, other: &Slots) {
        self.first |= other.first;
        if self.rest.len() < other.rest.len() {
            self.rest.resize(other.rest.len(), 0);
        }
        for (a, b) in self.rest.iter_mut().zip(&other.rest) {
            *a |= b;
        }
    }
}
impl BitAndAssign<&Slots> for Slots {
    fn bitand_assign(&mut self, other: &Slots) {
        self.first &= other.first;
        self.rest.truncate(other.rest.len());
        for (a, b) in self.rest.iter_mut().zip(&other.rest) {
            *a &= b;
        }
        self.trim();
    }
}
impl SubAssign<&Slots> for Slots {
    fn sub_assign(&mut self, other: &Slots) {
        self.first &= !other.first;
        for (a, b) in self.rest.iter_mut().zip(&other.rest) {
            *a &= !b;
        }
        self.trim();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partition_across_word_boundaries() {
        for n in [0, 1, 63, 64, 65, 128, 257, 1024] {
            let full = Slots::all(n);
            let mut odd: Slots = (1..n).step_by(2).collect();
            let mut even = full.clone();
            even -= &odd;
            assert!(!even.intersects(&odd));
            // The filters can overlap and end in different words.
            let tail = Slots::one(n.saturating_sub(1));
            assert!(
                full.in_either(&odd, &tail)
                    .eq((0..n).filter(|&i| i % 2 == 1 || i + 1 == n))
            );
            assert!(even.iter().eq((0..n).step_by(2)));
            odd |= &even;
            assert_eq!(full, odd);
            assert_eq!(full.len(), n);
            odd &= &Slots::one(255);
            assert_eq!(odd.first(), (n > 255).then_some(255));
            odd.remove(255);
            assert_eq!(odd, Slots::new());
        }
    }
}
