// Append in structure::transient. Preserve the pressure cache key relation
// including a saved tree that refers to another stack or an expired owner.
#[derive(Default)]
pub(crate) struct RestoreFactors {
    owners: std::collections::HashMap<*const Vec<Stack>, Arc<Vec<Stack>>>,
    expired: std::collections::HashMap<*const Vec<Stack>, Weak<Vec<Stack>>>,
    trees: std::collections::HashMap<*const PreparedTree, Arc<PreparedTree>>,
}
impl RestoreFactors {
    fn owner(&mut self, old: &Arc<Vec<Stack>>) -> Arc<Vec<Stack>> {
        self.owners.entry(Arc::as_ptr(old))
            .or_insert_with(|| Arc::new((**old).clone())).clone()
    }
    fn key(&mut self, old: &Weak<Vec<Stack>>) -> Weak<Vec<Stack>> {
        if let Some(live) = old.upgrade() {
            return Arc::downgrade(&self.owner(&live));
        }
        self.expired.entry(old.as_ptr())
            .or_insert_with(|| Arc::downgrade(&Arc::new(Vec::new()))).clone()
    }
    fn rebind(&mut self, cache: &mut PressureFactor) {
        if let Some(old) = &cache.0 {
            let key = self.key(&old.stacks);
            let saved = self.trees.entry(Arc::as_ptr(old)).or_insert_with(|| {
                let PreparedTree { stacks: _old, row, fuel, h, blocks } = &**old;
                Arc::new(PreparedTree {
                    stacks: key, row: *row, fuel: fuel.clone(), h: *h, blocks: blocks.clone(),
                })
            });
            cache.0 = Some(Arc::clone(saved));
        }
    }
    pub(crate) fn isolate(&mut self, frame: &mut Structure) {
        frame.stacks = self.owner(&frame.stacks);
        self.rebind(&mut frame.response_factor);
        self.rebind(&mut frame.pulse_factor);
    }
}
