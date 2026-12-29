// Offline template only. No serialization, formatting or raw memory comparison.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak, OnceLock};

type Id = (&'static str, *const ());
#[derive(Default)]
struct Graph {
    labels: HashMap<Id, usize>,
    owners: HashSet<Id>,
    live: HashSet<Id>,
    interior: HashSet<Id>,
}

impl Graph {
    fn edge<T: ?Sized>(&mut self, p: *const T, strong: bool, live: bool) -> usize {
        // Addresses are local keys only. Compare first-visit ordinals across graphs.
        let key = (std::any::type_name::<T>(), p.cast::<()>());
        if strong { self.owners.insert(key); }
        if live { self.live.insert(key); }
        let n = self.labels.len();
        *self.labels.entry(key).or_insert(n)
    }
}

#[derive(Default)]
pub(crate) struct Check {
    left: Graph,
    right: Graph,
    path: Vec<(&'static str, usize)>,
    pub(crate) leaves: usize,
    pub(crate) visits: usize,
}

pub(crate) trait Exact {
    fn same(&self, other: &Self, c: &mut Check);
}

impl Check {
    pub(crate) fn expect(&self, yes: bool) {
        if !yes {
            let mut message = String::from("restoration mismatch");
            for (name, i) in &self.path {
                message.push_str(&format!("/{name}[{i}]"));
            }
            panic!("{}", message);
        }
    }
    pub(crate) fn child<T: Exact + ?Sized>(&mut self, name: &'static str, i: usize, a: &T, b: &T) {
        self.visits += 1;
        self.path.push((name, i));
        a.same(b, self);
        self.path.pop();
    }
    pub(crate) fn interior<T>(&mut self, a: &T, b: &T) {
        let name = std::any::type_name::<T>();
        self.left.interior.insert((name, std::ptr::from_ref(a).cast()));
        self.right.interior.insert((name, std::ptr::from_ref(b).cast()));
    }
    // Always call once after BOTH source and trial, including other owning roots.
    pub(crate) fn finish(self) -> (usize, usize) {
        self.expect(self.path.is_empty() && self.visits != 0 && self.leaves != 0);
        self.expect(self.left.live.is_subset(&self.left.owners));
        self.expect(self.right.live.is_subset(&self.right.owners));
        self.expect(self.left.interior.is_disjoint(&self.right.interior));
        (self.visits, self.leaves)
    }
}

macro_rules! simple {
    ($($t:ty),+) => { $(
        impl Exact for $t {
            fn same(&self, b: &Self, c: &mut Check) {
                c.leaves += 1;
                c.expect(self == b);
            }
        }
    )+ };
}
simple!(bool, u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize,
        std::num::NonZeroU16, String, str);

impl Exact for f32 {
    fn same(&self, b: &Self, c: &mut Check) { self.to_bits().same(&b.to_bits(), c); }
}
impl Exact for f64 {
    fn same(&self, b: &Self, c: &mut Check) { self.to_bits().same(&b.to_bits(), c); }
}
impl<T: Exact + ?Sized> Exact for Box<T> {
    fn same(&self, b: &Self, c: &mut Check) { (**self).same(&**b, c); }
}
impl<T: Exact + ?Sized> Exact for &'static T {
    fn same(&self, b: &Self, c: &mut Check) {
        c.expect(std::ptr::eq(*self, *b)); // pinned catalog identity and contents
        (**self).same(&**b, c);
    }
}
impl<T: Exact + ?Sized> Exact for Arc<T> {
    fn same(&self, b: &Self, c: &mut Check) {
        let i = c.left.edge(Arc::as_ptr(self), true, true);
        let j = c.right.edge(Arc::as_ptr(b), true, true);
        c.expect(i == j);
        (**self).same(&**b, c);
    }
}
impl<T: Exact> Exact for Weak<T> {
    fn same(&self, b: &Self, c: &mut Check) {
        let a_live = self.strong_count() != 0;
        let b_live = b.strong_count() != 0;
        let i = c.left.edge(self.as_ptr(), false, a_live);
        let j = c.right.edge(b.as_ptr(), false, b_live);
        c.expect(a_live == b_live && i == j);
    }
}
impl<T: Exact> Exact for OnceLock<T> {
    fn same(&self, b: &Self, c: &mut Check) {
        c.interior(self, b);
        match (self.get(), b.get()) {
            (None, None) => c.leaves += 1,
            (Some(x), Some(y)) => c.child("latched", 0, x, y),
            (None, Some(_)) | (Some(_), None) => c.expect(false),
        }
    }
}
impl<T: Exact> Exact for [T] {
    fn same(&self, b: &Self, c: &mut Check) {
        self.len().same(&b.len(), c);
        for (i, x) in self.iter().enumerate() { c.child("element", i, x, &b[i]); }
    }
}
impl<T: Exact> Exact for Vec<T> {
    fn same(&self, b: &Self, c: &mut Check) { self.as_slice().same(b.as_slice(), c); }
}
impl<T: Exact, const N: usize> Exact for [T; N] {
    fn same(&self, b: &Self, c: &mut Check) { self[..].same(&b[..], c); }
}
impl<T: Exact> Exact for Option<T> {
    fn same(&self, b: &Self, c: &mut Check) {
        match (self, b) {
            (None, None) => c.leaves += 1,
            (Some(x), Some(y)) => c.child("Some", 0, x, y),
            (None, Some(_)) | (Some(_), None) => c.expect(false),
        }
    }
}
impl<A: Exact, B: Exact> Exact for (A, B) {
    fn same(&self, b: &Self, c: &mut Check) {
        c.child("tuple", 0, &self.0, &b.0);
        c.child("tuple", 1, &self.1, &b.1);
    }
}
impl<T: Exact> Exact for std::ops::Range<T> {
    fn same(&self, b: &Self, c: &mut Check) {
        c.child("start", 0, &self.start, &b.start);
        c.child("end", 1, &self.end, &b.end);
    }
}

impl<A: Exact, B: Exact> Exact for Result<A, B> {
    fn same(&self, b: &Self, c: &mut Check) {
        match (self, b) {
            (Ok(x), Ok(y)) => c.child("Ok", 0, x, y),
            (Err(x), Err(y)) => c.child("Err", 0, x, y),
            (Ok(_), Err(_)) | (Err(_), Ok(_)) => c.expect(false),
        }
    }
}
