//! Cold-path attachment edits. Readers keep an immutable revision while a
//! worker prepares a replacement. Only the graph owner can publish.
use super::{Craft, structure::Structure};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[cfg(test)]
#[path = "graph_reference.rs"]
mod reference;
#[cfg(test)]
#[path = "graph_transaction.rs"]
mod transaction;

/// One physical instance. Mass in kg includes the current fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    pub id: u64,
    pub mass: f64,
    pub damage: f64,
}

/// IDs never repeat within a timeline. A replacement's new logical ID
/// also distinguishes the new occupant of a recycled slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle {
    timeline: u64,
    slot: usize,
    id: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Cut([Handle; 2]),
    Join([Handle; 2]),
    Damage(Handle, f64),
    /// Cut incident links first. Use a fresh ID above the previous maximum.
    Replace(Handle, Member),
}

/// Ordered payloads for the last accepted transaction. Endpoints are
/// logical IDs in ascending order, independent of the storage layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Cut([u64; 2]),
    Join([u64; 2]),
    Damage(u64, f64),
    Replace(u64, Member),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidMember,
    InvalidLink,
    StaleHandle,
    StaleRevision,
    EmptyEdit,
    Capacity,
    Exhausted,
}

#[derive(Debug)]
struct Connectivity {
    links: Vec<[usize; 2]>,
    components: Vec<u64>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    timeline: u64,
    number: u64,
    members: Arc<Vec<Member>>,
    topology: Arc<Connectivity>,
    changes: Arc<Vec<Change>>,
}

#[derive(Debug)]
pub struct Prepared(Snapshot);

pub struct Graph {
    current: Snapshot,
}

fn timeline() -> Result<u64, Error> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .map_err(|_| Error::Exhausted)
}

// Bound vector payloads, including scratch. Reserve before each fill.
// The writer sees a candidate only after the final reservation succeeds.
struct Budget(usize);

impl Budget {
    fn reserve<T>(&mut self, count: usize) -> Result<Vec<T>, Error> {
        let bytes = count.checked_mul(size_of::<T>()).ok_or(Error::Capacity)?;
        self.0 = self.0.checked_sub(bytes).ok_or(Error::Capacity)?;
        let mut v = Vec::new();
        v.try_reserve_exact(count).map_err(|_| Error::Capacity)?;
        Ok(v)
    }
}

fn valid(m: Member) -> bool {
    m.mass.is_finite() && m.mass > 0. && (0.0..=1.0).contains(&m.damage)
}

pub(super) fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

impl Connectivity {
    fn build(
        members: &[Member],
        links: Vec<[usize; 2]>,
        budget: &mut Budget,
    ) -> Result<Self, Error> {
        let mut parents = budget.reserve(members.len())?;
        parents.extend(0..members.len());
        for &[a, b] in &links {
            let i = root(&mut parents, a);
            let j = root(&mut parents, b);
            if members[i].id < members[j].id {
                parents[j] = i;
            } else {
                parents[i] = j;
            }
        }
        let mut components = budget.reserve(members.len())?;
        components.extend((0..members.len()).map(|i| members[root(&mut parents, i)].id));
        Ok(Self { links, components })
    }
}

impl Graph {
    /// Start a separate editing timeline from pad hardware, including each
    /// symmetry copy, its actual fill, and all secondary connections.
    pub fn from_craft(craft: &Craft) -> Result<Self, Error> {
        let report = craft.check();
        let members = report
            .instances()
            .iter()
            .enumerate()
            .map(|(slot, v)| Member {
                id: slot as u64,
                mass: v.part.spec().dry + craft.config(v.index).unwrap().mass(v.part),
                damage: 0.,
            })
            .collect();
        let mut links = Vec::new();
        if !report.instances().is_empty() {
            let row = report.groups.len() + usize::from(report.pad.is_some()) - 1;
            let structure = Structure::new(craft, &report);
            // A pair can have a mount and several struts. This graph
            // tracks connectivity, while the frame owns individual links.
            links.extend(
                structure
                    .attachments(row)
                    .map(|(a, b, _)| [a.min(b), a.max(b)]),
            );
            links.sort_unstable();
            links.dedup();
        }
        Self::new(members, links)
    }

    pub fn new(members: Vec<Member>, mut links: Vec<[usize; 2]>) -> Result<Self, Error> {
        let mut budget = Budget(usize::MAX);
        let mut ids = budget.reserve(members.len())?;
        for &m in &members {
            if !valid(m) {
                return Err(Error::InvalidMember);
            }
            ids.push(m.id);
        }
        ids.sort_unstable();
        if ids.windows(2).any(|p| p[0] == p[1]) {
            return Err(Error::InvalidMember);
        }
        for pair in &mut links {
            pair.sort_unstable();
            if pair[0] == pair[1] || pair[1] >= members.len() {
                return Err(Error::InvalidLink);
            }
        }
        links.sort_unstable();
        if links.windows(2).any(|p| p[0] == p[1]) {
            return Err(Error::InvalidLink);
        }
        let topology = Connectivity::build(&members, links, &mut budget)?;
        Ok(Self {
            current: Snapshot {
                timeline: timeline()?,
                number: 0,
                members: Arc::new(members),
                topology: Arc::new(topology),
                changes: Arc::default(),
            },
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        self.current.clone()
    }

    pub fn commit(&mut self, Prepared(next): Prepared) -> Result<Snapshot, Error> {
        if next.timeline != self.current.timeline
            || Some(next.number) != self.current.number.checked_add(1)
        {
            return Err(Error::StaleRevision);
        }
        self.current = next;
        Ok(self.snapshot())
    }

    /// Preserve the logical revision while invalidating handles and jobs
    /// from both the saved snapshot and the abandoned branch.
    pub fn restore(&mut self, saved: &Snapshot) -> Result<Snapshot, Error> {
        self.current = Snapshot {
            timeline: timeline()?,
            ..saved.clone()
        };
        Ok(self.snapshot())
    }
}

impl Snapshot {
    pub fn revision(&self) -> u64 {
        self.number
    }
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    pub fn links(&self) -> &[[usize; 2]] {
        &self.topology.links
    }
    /// Minimum logical member ID in each slot's connected component.
    pub fn components(&self) -> &[u64] {
        &self.topology.components
    }
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn handle(&self, slot: usize) -> Option<Handle> {
        Some(Handle {
            timeline: self.timeline,
            slot,
            id: self.members.get(slot)?.id,
        })
    }

    pub fn prepare(&self, edits: &[Edit]) -> Result<Prepared, Error> {
        self.prepare_bounded(edits, usize::MAX)
    }

    /// Apply a batch in order, rebuilding membership at most once. The
    /// byte limit covers new vector payloads, including the scratch map.
    pub fn prepare_bounded(&self, edits: &[Edit], bytes: usize) -> Result<Prepared, Error> {
        if edits.is_empty() {
            return Err(Error::EmptyEdit);
        }
        let number = self.number.checked_add(1).ok_or(Error::Exhausted)?;
        let mut budget = Budget(bytes);
        let mut changes = budget.reserve(edits.len())?;
        let mut members = None;
        let mut links = None;
        if edits
            .iter()
            .any(|e| matches!(e, Edit::Damage(..) | Edit::Replace(..)))
        {
            let mut v = budget.reserve(self.members.len())?;
            v.extend_from_slice(&self.members);
            members = Some(v);
        }
        if edits.iter().any(|e| !matches!(e, Edit::Damage(..))) {
            let count = edits.iter().filter(|e| matches!(e, Edit::Join(_))).count();
            let mut v = budget.reserve(
                self.links()
                    .len()
                    .checked_add(count)
                    .ok_or(Error::Capacity)?,
            )?;
            v.extend_from_slice(self.links());
            links = Some(v);
        }
        let mut highest_id = None;
        for &edit in edits {
            let check = |h: Handle| {
                let current = members.as_deref().unwrap_or(&self.members);
                if h.timeline != self.timeline || current.get(h.slot).map(|m| m.id) != Some(h.id) {
                    return Err(Error::StaleHandle);
                }
                Ok(h.slot)
            };
            changes.push(match edit {
                Edit::Cut(pair) | Edit::Join(pair) => {
                    let mut edge = [check(pair[0])?, check(pair[1])?];
                    edge.sort_unstable();
                    let mut ids = pair.map(|h| h.id);
                    ids.sort_unstable();
                    let links = links.as_mut().unwrap();
                    match (edit, links.binary_search(&edge)) {
                        (Edit::Cut(_), Ok(i)) => {
                            links.remove(i);
                            Change::Cut(ids)
                        }
                        (Edit::Join(_), Err(i)) if edge[0] != edge[1] => {
                            links.insert(i, edge);
                            Change::Join(ids)
                        }
                        _ => return Err(Error::InvalidLink),
                    }
                }
                Edit::Damage(h, amount) => {
                    let slot = check(h)?;
                    if !(0.0..=1.0).contains(&amount) {
                        return Err(Error::InvalidMember);
                    }
                    members.as_mut().unwrap()[slot].damage = amount;
                    Change::Damage(h.id, amount)
                }
                Edit::Replace(h, m) => {
                    let slot = check(h)?;
                    let max = highest_id
                        .get_or_insert_with(|| self.members.iter().map(|m| m.id).max().unwrap());
                    if !valid(m) || m.id <= *max {
                        return Err(Error::InvalidMember);
                    }
                    if links
                        .as_ref()
                        .unwrap()
                        .iter()
                        .any(|edge| edge.contains(&slot))
                    {
                        return Err(Error::InvalidLink);
                    }
                    *max = m.id;
                    members.as_mut().unwrap()[slot] = m;
                    Change::Replace(h.id, m)
                }
            });
        }
        let members = members.map_or_else(|| self.members.clone(), Arc::new);
        let topology = match links {
            Some(v) => Arc::new(Connectivity::build(&members, v, &mut budget)?),
            None => self.topology.clone(),
        };
        Ok(Prepared(Self {
            timeline: self.timeline,
            number,
            members,
            topology,
            changes: Arc::new(changes),
        }))
    }
}
