
// The local ground solve can propose a correction and still decide to
// keep the incoming conic. Capture both positions and every actual row.
{
    use super::intercraft::study::projected::{watch, v};
    if watch(props.mass) {
        let (n, altitude) = patch.tangent(old_r);
        self.history.push(format!(
            "floor,{time},{dt},{gap},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{old_push},{old_onset},{},{},{}",
            v(old_r),v(position),v(local.r),v(old_v),v(local.v),v(n),altitude,
            result.touching,result.damaged,continuous,wall.is_some(),buildings.len(),
            v(basis.world(total.force)),v(basis.world(total.torque)),self.last_push,self.onset,
            self.points.len()));
        for p in &self.points {
            self.history.push(format!("point,{time},{},{},{},{},{},{}",
                v(basis.world(p.arm)),v(basis.world(p.normal)),p.separating,p.push,
                v(basis.world(p.friction)),before.at(p.arm,p.axis).dot(p.normal)));
        }
    }
}
