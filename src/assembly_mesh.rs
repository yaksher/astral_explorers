//! Editor-only reuse of exact neutral hardware mesh spans. The native packet
//! retains its contiguous arrays and identical slot order. No geometry is
//! approximated and no live/damaged flight member enters this cache.
use super::*;

const LIMIT: usize = 32 << 20;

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
    #[cfg(test)]
    reused: usize,
}

impl AssemblyCache {
    fn size(out: &Mesh) -> usize {
        out.vertices.capacity() * std::mem::size_of::<Vertex>()
            + out.indices.capacity() * std::mem::size_of::<u32>()
    }

    pub(crate) fn build(&mut self, out: &mut Mesh, instances: &[Instance], deployed: bool) {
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
        #[cfg(test)]
        {
            self.reused = 0;
        }
        generate(out, instances, deployed, None, (&[], &[]), None, Some(self));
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
        if self.valid {
            std::mem::swap(&mut self.spans, &mut self.next);
            self.instances.clear();
            self.instances.extend_from_slice(instances);
            self.deployed = deployed;
            self.imports_revision = out.imports.revision;
        } else {
            // Keep no second full-size allocation after an oversized edit.
            self.old_vertices = Vec::new();
            self.old_indices = Vec::new();
            self.instances.clear();
            self.spans.clear();
            self.next.clear();
        }
    }

    pub(super) fn reuse(&mut self, out: &mut Mesh, slot: usize, instance: &Instance) -> bool {
        if !self
            .instances
            .get(slot)
            .is_some_and(|old| old.same_assembly_geometry(*instance))
            || !crate::part_preview::civilian(instance.part)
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
