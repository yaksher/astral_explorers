// Append in flight::contact. One pool per private replay across ALL of its roots.
// Keep the source roots alive while detaching. Drop the pool before stepping.
#[derive(Default)]
pub(crate) struct RestoreShapes(
    std::collections::HashMap<*const Shape, std::sync::Arc<Shape>>
);
impl Hull {
    pub(crate) fn isolate_shape(&mut self, pool: &mut RestoreShapes) {
        let key = std::sync::Arc::as_ptr(&self.shape);
        let owned = pool.0.entry(key).or_insert_with(|| {
            std::sync::Arc::new((*self.shape).clone())
        });
        self.shape = std::sync::Arc::clone(owned);
    }
}
