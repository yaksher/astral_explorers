//! Transfer installed physical links through a logical branch copy. Only a
//! cut through a side stack or a change in symmetry needs to fold copies.
use super::{Craft, Edit, Strut};
use std::collections::BTreeMap;

const SPLIT: &str = "Split symmetry first to keep different welds or struts";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Link {
    Weld([usize; 2]),
    Strut(Strut),
}

impl Link {
    fn slots(self) -> [usize; 2] {
        match self {
            Self::Weld(pair) => pair,
            Self::Strut(s) => s.slots,
        }
    }

    fn mapped(self, mut slots: [usize; 2], flip: [bool; 2]) -> Self {
        match self {
            Self::Weld(_) => {
                slots.sort_unstable();
                Self::Weld(slots)
            }
            Self::Strut(mut s) => {
                s.slots = slots;
                // The reflected part frame reverses local X. Move the
                // foot with its part even when the two slots trade order.
                for (anchor, reflected) in s.anchors.iter_mut().zip(flip) {
                    if reflected {
                        anchor[0] = -anchor[0];
                    }
                }
                s.order();
                Self::Strut(s)
            }
        }
    }
}

impl Craft {
    pub(super) fn copy_links(&mut self, source: &Self, map: &[Option<usize>]) -> Edit<()> {
        if source.welds.is_empty() && source.struts.is_empty() {
            return Ok(());
        }
        let to = self.layout();
        let mut slots = vec![Vec::new(); self.logical_len()];
        for (i, v) in to.iter().enumerate() {
            slots[v.index].push(i);
        }
        let mut counts = vec![0; map.len()];
        let addresses: Vec<_> = source
            .layout()
            .iter()
            .map(|v| {
                let copy = counts[v.index];
                counts[v.index] += 1;
                (v.index, copy)
            })
            .collect();

        let mut mapped = Vec::new();
        let mut folded = BTreeMap::new();
        for link in source
            .welds
            .iter()
            .copied()
            .map(Link::Weld)
            .chain(source.struts.iter().copied().map(Link::Strut))
        {
            let [(a, ca), (b, cb)] = link.slots().map(|s| addresses[s]);
            let (Some(x), Some(y)) = (map[a], map[b]) else {
                continue; // a link across the cut belongs to neither half
            };
            let (left, right) = (&slots[x], &slots[y]);
            let flip = [
                ca == 1 && source.mirror_group(a),
                cb == 1 && source.mirror_group(b),
            ];
            if (counts[a], counts[b]) == (left.len(), right.len()) {
                mapped.push(link.mapped(
                    [left[ca], right[cb]],
                    [
                        flip[0] ^ (ca == 1 && self.mirror_group(x)),
                        flip[1] ^ (cb == 1 && self.mirror_group(y)),
                    ],
                ));
            } else if counts[a] == counts[b] && ca == cb && left.len() == right.len() {
                // A representative may stand for the whole ring only if
                // each copy provided this exact seam or pair of feet.
                let key = link.mapped([x, y], flip);
                *folded.entry((key, counts[a])).or_insert(0) += 1;
            } else {
                return Err(SPLIT);
            }
        }
        for ((link, needed), present) in folded {
            if present != needed {
                return Err(SPLIT);
            }
            let [x, y] = link.slots();
            for (copy, (&a, &b)) in slots[x].iter().zip(&slots[y]).enumerate() {
                mapped.push(link.mapped(
                    [a, b],
                    [
                        copy == 1 && self.mirror_group(x),
                        copy == 1 && self.mirror_group(y),
                    ],
                ));
            }
        }
        let mut welds = self.welds.clone();
        for link in mapped {
            match link {
                Link::Weld(pair) => welds.push(pair),
                Link::Strut(s) => self.struts.push(self.check_strut(s, &to)?),
            }
        }
        self.struts.sort_unstable();
        if welds.len() != self.welds.len() {
            *self = self.with_welds(welds)?;
        }
        Ok(())
    }
}

impl super::Floating {
    // The local assembly also contains the hidden path to the original
    // host. Its second and later copies can lie beyond the first visible
    // slot, so compare logical indices at both ends of every link.
    pub(super) fn validate_links(&self) -> Edit<()> {
        if !self.mounted() || self.local.welds.is_empty() && self.local.struts.is_empty() {
            return Ok(());
        }
        let first = self.first();
        let parts = self.local.layout();
        if self
            .local
            .welds
            .iter()
            .copied()
            .chain(self.local.struts.iter().map(|s| s.slots))
            .flatten()
            .any(|i| parts.get(i).is_none_or(|p| p.index < first))
        {
            return Err(super::INVALID);
        }
        Ok(())
    }

    pub(super) fn visible_slot(&self, slot: usize) -> Option<usize> {
        if !self.mounted() || self.copies == 1 {
            return Some(slot);
        }
        let mut logical = self.local.stack.len();
        let mut physical = logical;
        for r in &self.local.rings {
            let end = physical + r.len() * usize::from(r.copies);
            if slot < end {
                let offset = slot.checked_sub(physical)?;
                return (offset < r.len()).then_some(logical + offset);
            }
            physical = end;
            logical += r.len();
        }
        None
    }
}
