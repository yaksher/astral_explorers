//! Editor-only reuse of exact neutral hardware mesh spans. The native packet
//! retains its contiguous arrays and identical slot order. No geometry is
//! approximated and no live/damaged flight member enters this cache.
use super::*;

const LIMIT: usize = 32 << 20;
// Unlike a second complete mesh, stable slot metadata is small even when
// the resident render packet exceeds LIMIT. Bound the extra allocation
// independently, and keep only a single stock member as patch scratch.
const PATCH_MEMBERS: usize = 16_384;
const PATCH_SCRATCH_LIMIT: usize = 2 << 20;

#[derive(Clone, Copy)]
struct Span {
    vertices: [usize; 2],
    indices: [usize; 2],
}

#[derive(Default)]
pub(crate) struct AssemblyCache {
    instances: Vec<Instance>,
    spans: Vec<Span>,
    next: Vec<Span>,
    old_vertices: Vec<Vertex>,
    old_indices: Vec<u32>,
    deployed: bool,
    imports_revision: u64,
    valid: bool,
    patch_valid: bool,
    scratch: Mesh,
    #[cfg(test)]
    reused: usize,
    #[cfg(test)]
    patched: usize,
}

impl AssemblyCache {
    fn size(out: &Mesh) -> usize {
        out.vertices.capacity() * std::mem::size_of::<Vertex>()
            + out.indices.capacity() * std::mem::size_of::<u32>()
    }

    /// A loose, stock civilian member has independent neutral geometry:
    /// no attached-member prefix, imported layers or live pose records.
    /// Generate it through the ordinary builder, and patch only a stable
    /// same-size span. The resident hardware order and all unchanged bytes
    /// remain intact. Any topology/identity/configuration mismatch takes the
    /// proven full-build path before modifying the old mesh.
    fn patch(&mut self, out: &mut Mesh, instances: &[Instance], deployed: bool) -> bool {
        if !self.patch_valid
            || self.deployed != deployed
            || self.imports_revision != out.imports.revision
            || self.instances.len() != instances.len()
            || self.spans.len() != instances.len()
            || !out.gimbals.is_empty()
        {
            return false;
        }
        let mut changed = None;
        for (slot, (before, after)) in self.instances.iter().zip(instances).enumerate() {
            if !before.same_assembly_geometry(*after) {
                if changed.is_some()
                    || !before.floating
                    || !after.floating
                    || before.part != after.part
                    || before.index != after.index
                    || before.column != after.column
                    || !after.part.spec().model.is_empty()
                {
                    return false;
                }
                changed = Some(slot);
            }
        }
        let Some(slot) = changed else {
            return false;
        };
        let span = self.spans[slot];
        let last = self.spans.last().unwrap();
        let (v0, v1) = (span.vertices[0], span.vertices[1]);
        let (i0, i1) = (span.indices[0], span.indices[1]);
        let (vend, iend) = (last.vertices[1], last.indices[1]);
        if vend > out.vertices.len() || iend > out.indices.len() || v1 > vend || i1 > iend {
            return false;
        }
        let (Ok(base), Ok(_), Ok(physical)) =
            (u32::try_from(v0), u32::try_from(v1), u32::try_from(slot))
        else {
            return false;
        };
        super::build(
            &mut self.scratch,
            &instances[slot..slot + 1],
            deployed,
            &[],
            &[],
            None,
        );
        if Self::size(&self.scratch) > PATCH_SCRATCH_LIMIT {
            self.scratch = Mesh::default();
            return false;
        }
        if self.scratch.vertices.len() != v1 - v0
            || self.scratch.indices.len() != i1 - i0
            || !self.scratch.gimbals.is_empty()
            || self.scratch.indices.iter().any(|&i| i as usize >= v1 - v0)
        {
            return false;
        }
        // The scratch build has local slot 0 and starts its indices at 0.
        // Floating stock members have no other slot-dependent pose tag.
        for (old, new) in out.vertices[v0..v1].iter_mut().zip(&self.scratch.vertices) {
            *old = *new;
            old.slot = physical;
        }
        for (old, &new) in out.indices[i0..i1].iter_mut().zip(&self.scratch.indices) {
            *old = base + new;
        }
        // The caller appends its brace/deck/effects suffix after hardware.
        // Do not keep the previous suffix across a neutral hardware edit.
        out.vertices.truncate(vend);
        out.indices.truncate(iend);
        self.instances[slot] = instances[slot];
        self.valid = Self::size(out) <= LIMIT;
        if !self.valid {
            self.old_vertices = Vec::new();
            self.old_indices = Vec::new();
        }
        #[cfg(test)]
        {
            self.patched = 1;
            self.reused = instances.len() - 1;
        }
        true
    }

    pub(crate) fn build(&mut self, out: &mut Mesh, instances: &[Instance], deployed: bool) {
        #[cfg(test)]
        {
            self.reused = 0;
            self.patched = 0;
        }
        if self.patch(out, instances, deployed) {
            return;
        }
        if self.valid
            && self.deployed == deployed
            && self.imports_revision == out.imports.revision
            && Self::size(out) <= LIMIT
            && self
                .instances
                .iter()
                .zip(instances)
                .any(|(a, b)| a.same_assembly_geometry(*b))
        {
            std::mem::swap(&mut out.vertices, &mut self.old_vertices);
            std::mem::swap(&mut out.indices, &mut self.old_indices);
        } else {
            self.instances.clear();
            self.spans.clear();
        }
        out.vertices.clear();
        out.indices.clear();
        self.next.clear();
        generate(
            out,
            instances,
            deployed,
            (&[], &[]),
            Hull::Primary(None),
            Some(self),
        );
        // A large previous scene can leave oversized buffers even after
        // returning to a small assembly. Recover once it fits comfortably.
        if Self::size(out) > LIMIT
            && std::mem::size_of_val(out.vertices.as_slice())
                + std::mem::size_of_val(out.indices.as_slice())
                <= LIMIT / 2
        {
            out.vertices.shrink_to_fit();
            out.indices.shrink_to_fit();
        }
        self.valid = Self::size(out) <= LIMIT;
        // Preserve metadata for the sparse in-place path even if the full
        // resident mesh is too large to retain a second copy. Leave mixed
        // non-civilian assemblies on the existing rebuild path.
        self.patch_valid = !instances.is_empty()
            && instances.len() <= PATCH_MEMBERS
            && instances
                .iter()
                .all(|i| crate::part_preview::civilian(i.part));
        if self.valid || self.patch_valid {
            std::mem::swap(&mut self.spans, &mut self.next);
            self.instances.clear();
            self.instances.extend_from_slice(instances);
            self.deployed = deployed;
            self.imports_revision = out.imports.revision;
            if !self.valid {
                self.spans.shrink_to_fit();
                self.instances.shrink_to_fit();
                self.next = Vec::new();
                if self.spans.capacity() > PATCH_MEMBERS
                    || self.instances.capacity() > PATCH_MEMBERS
                {
                    self.patch_valid = false;
                }
            }
        }
        if !self.valid {
            // No second full-size allocation after an oversized edit.
            self.old_vertices = Vec::new();
            self.old_indices = Vec::new();
            if !self.patch_valid {
                self.instances = Vec::new();
                self.spans = Vec::new();
                self.next = Vec::new();
            }
        }
        if !self.patch_valid {
            self.scratch = Mesh::default();
        }
    }

    pub(super) fn reuse(
        &mut self,
        out: &mut Mesh,
        slot: usize,
        instances: &[Instance],
        flap_tag: u32,
    ) -> bool {
        let instance = &instances[slot];
        if !self
            .instances
            .get(slot)
            .is_some_and(|old| old.same_assembly_geometry(*instance))
            || !crate::part_preview::civilian(instance.part)
            || wren::round_socket(&self.instances, slot) != wren::round_socket(instances, slot)
        {
            return false;
        }
        let Some(span) = self.spans.get(slot).copied() else {
            return false;
        };
        let first_vertex = out.vertices.len();
        let first_index = out.indices.len();
        out.vertices
            .extend_from_slice(&self.old_vertices[span.vertices[0]..span.vertices[1]]);
        // A change to another panel or to the member count may shift the
        // secondary pose index even when this wing's mesh stays identical.
        if flap_tag != 0 {
            for v in &mut out.vertices[first_vertex..] {
                if v.part & GIMBAL != 0 {
                    v.part = flap_tag;
                }
            }
        }
        let base = span.vertices[0] as u32;
        let start = first_vertex as u32;
        out.indices.extend(
            self.old_indices[span.indices[0]..span.indices[1]]
                .iter()
                .map(|&i| i - base + start),
        );
        self.record(out, first_vertex, first_index);
        #[cfg(test)]
        {
            self.reused += 1;
        }
        true
    }

    pub(super) fn record(&mut self, out: &Mesh, first_vertex: usize, first_index: usize) {
        self.next.push(Span {
            vertices: [first_vertex, out.vertices.len()],
            indices: [first_index, out.indices.len()],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Craft;

    fn bits(v: &Vertex) -> ([u32; 3], [u32; 3], u32, u32, u32, u32) {
        (
            v.pos.map(f32::to_bits),
            v.normal.map(f32::to_bits),
            v.color,
            v.part,
            v.logical,
            v.slot,
        )
    }

    fn same_mesh(actual: &Mesh, fresh: &Mesh) {
        assert_eq!(actual.indices, fresh.indices);
        assert!(
            actual
                .vertices
                .iter()
                .map(bits)
                .eq(fresh.vertices.iter().map(bits))
        );
        assert!(actual.gimbals.is_empty() && fresh.gimbals.is_empty());
    }

    #[test]
    fn single_loose_stock_span_patches_at_its_physical_slot_and_discards_old_suffix() {
        let mut cache = AssemblyCache::default();
        let mut actual = Mesh::default();
        let mut fresh = Mesh::default();
        let mut visible: Vec<_> = Craft::default()
            .check()
            .instances()
            .iter()
            .copied()
            .filter(|v| crate::part_preview::civilian(v.part))
            .collect();
        let floating = Instance {
            index: 1 << 23,
            part: astral_explorers::craft::Part::Tank,
            floating: true,
            x: 8.,
            ..visible[0]
        };
        visible.insert(2, floating);
        cache.build(&mut actual, &visible, false);
        assert!(cache.patch_valid);
        build(&mut fresh, &visible, false, &[], &[], None);
        same_mesh(&actual, &fresh);
        // Simulate the non-hardware suffix the renderer adds every frame.
        actual.vertices.push(actual.vertices[0]);
        actual.indices.extend_from_slice(&[0, 0, 0]);
        let vertex_ptr = actual.vertices.as_ptr();
        let index_ptr = actual.indices.as_ptr();
        for i in 0..4 {
            visible[2].x += 1.17;
            visible[2].depth += 0.4;
            visible[2].pose.rotation = [0, 15 * i, 0];
            cache.build(&mut actual, &visible, false);
            assert_eq!(cache.patched, 1);
            assert_eq!(cache.reused, visible.len() - 1);
            assert_eq!(vertex_ptr, actual.vertices.as_ptr());
            assert_eq!(index_ptr, actual.indices.as_ptr());
            build(&mut fresh, &visible, false, &[], &[], None);
            same_mesh(&actual, &fresh);
        }
        // An actual attached-member edit or mixed changes must not take the
        // single loose-member path.
        visible[0].x += 1.;
        visible[2].x += 1.;
        cache.build(&mut actual, &visible, false);
        assert_eq!(cache.patched, 0);
        build(&mut fresh, &visible, false, &[], &[], None);
        same_mesh(&actual, &fresh);
        actual.imports.revision += 1;
        visible[2].x += 1.;
        cache.build(&mut actual, &visible, false);
        assert_eq!(cache.patched, 0);
        build(&mut fresh, &visible, false, &[], &[], None);
        same_mesh(&actual, &fresh);
    }

    #[test]
    fn large_neutral_mesh_patches_without_a_second_large_buffer() {
        let mut cache = AssemblyCache::default();
        let mut actual = Mesh::default();
        let mut fresh = Mesh::default();
        let craft = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(512))).unwrap();
        let mut visible = craft.check().instances().to_vec();
        visible.insert(
            0,
            Instance {
                index: 1 << 23,
                floating: true,
                x: 8.,
                ..visible[1]
            },
        );
        cache.build(&mut actual, &visible, false);
        assert!(AssemblyCache::size(&actual) > LIMIT);
        assert!(!cache.valid && cache.patch_valid);
        let vertex_ptr = actual.vertices.as_ptr();
        let index_ptr = actual.indices.as_ptr();
        visible[0].x += 1.3;
        cache.build(&mut actual, &visible, false);
        assert_eq!(cache.patched, 1);
        assert_eq!(vertex_ptr, actual.vertices.as_ptr());
        assert_eq!(index_ptr, actual.indices.as_ptr());
        assert_eq!(cache.old_vertices.capacity(), 0);
        assert_eq!(cache.old_indices.capacity(), 0);
        assert!(cache.spans.capacity() <= PATCH_MEMBERS);
        assert!(cache.instances.capacity() <= PATCH_MEMBERS);
        assert!(AssemblyCache::size(&cache.scratch) <= PATCH_SCRATCH_LIMIT);
        build(&mut fresh, &visible, false, &[], &[], None);
        same_mesh(&actual, &fresh);
    }

    #[test]
    fn cached_ailerons_follow_changes_in_the_number_of_members_and_hinges() {
        let mut parts = Craft::decode(include_str!("../examples/aileron-jet.craft"))
            .unwrap()
            .check()
            .instances()
            .to_vec();
        let mut cache = AssemblyCache::default();
        let mut mesh = Mesh::default();
        let mut fresh = Mesh::default();
        cache.build(&mut mesh, &parts, false);
        let first = parts
            .iter()
            .position(|v| v.wing.is_some_and(|w| w.control == WingControl::Aileron))
            .unwrap();
        parts[first].wing.as_mut().unwrap().control = WingControl::Fixed;
        for _ in 0..2 {
            cache.build(&mut mesh, &parts, false);
            assert!(cache.reused > 0);
            build(&mut fresh, &parts, false, &[], &[], None);
            same_mesh(&mesh, &fresh);
            parts.pop();
        }
    }

    #[test]
    fn cached_neutral_spans_match_fresh_mesh_through_movement_reorder_and_reconfigure() {
        let mut cache = AssemblyCache::default();
        let mut actual = Mesh::default();
        let mut fresh = Mesh::default();
        let original = Craft::default().check().instances().to_vec();
        let mut visible = vec![Instance {
            index: 1 << 23,
            floating: true,
            x: 8.,
            ..original[0]
        }];
        visible.extend_from_slice(&original);
        let check = |cache: &mut AssemblyCache,
                     actual: &mut Mesh,
                     fresh: &mut Mesh,
                     parts: &[Instance],
                     deployed| {
            cache.build(actual, parts, deployed);
            build(fresh, parts, deployed, &[], &[], None);
            assert_eq!(actual.indices, fresh.indices);
            assert!(
                actual
                    .vertices
                    .iter()
                    .map(bits)
                    .eq(fresh.vertices.iter().map(bits))
            );
        };
        // Simulate capacity retained from an oversized earlier scene.
        actual.indices.reserve_exact(LIMIT / size_of::<u32>() + 1);
        assert!(AssemblyCache::size(&actual) > LIMIT);
        check(&mut cache, &mut actual, &mut fresh, &visible, false);
        assert!(AssemblyCache::size(&actual) <= LIMIT);
        assert_eq!(cache.reused, 0);
        visible[0].x += 1.17;
        visible[0].depth += 0.4;
        check(&mut cache, &mut actual, &mut fresh, &visible, false);
        assert_eq!(
            cache.reused,
            original
                .iter()
                .filter(|v| crate::part_preview::civilian(v.part))
                .count()
        );
        // A moved member's signed-zero geometry input must invalidate its
        // span too; ordinary floating-point equality alone is insufficient.
        let mut zero = visible[0];
        zero.z = 0.0;
        let mut neg_zero = zero;
        neg_zero.z = -0.0;
        assert_eq!(zero, neg_zero);
        assert!(!zero.same_assembly_geometry(neg_zero));
        visible[0].pose.rotation = [0, 15, 0];
        check(&mut cache, &mut actual, &mut fresh, &visible, false);
        assert_eq!(
            cache.reused,
            original
                .iter()
                .filter(|v| crate::part_preview::civilian(v.part))
                .count()
        );
        visible.swap(0, 1);
        check(&mut cache, &mut actual, &mut fresh, &visible, false);
        assert_eq!(
            cache.reused,
            visible[2..]
                .iter()
                .filter(|v| crate::part_preview::civilian(v.part))
                .count()
        );
        check(&mut cache, &mut actual, &mut fresh, &visible, true);
        assert_eq!(cache.reused, 0);
        actual.imports.revision += 1;
        check(&mut cache, &mut actual, &mut fresh, &visible, true);
        assert_eq!(cache.reused, 0);
        let plane = Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap();
        let mut parts = plane.check().instances().to_vec();
        check(&mut cache, &mut actual, &mut fresh, &parts, false);
        let wing = parts.iter_mut().find(|p| p.wing.is_some()).unwrap();
        wing.angle += 0.2;
        check(&mut cache, &mut actual, &mut fresh, &parts, false);
        assert_eq!(
            cache.reused,
            parts
                .iter()
                .filter(|v| crate::part_preview::civilian(v.part))
                .count()
                - 1
        );
    }
}
