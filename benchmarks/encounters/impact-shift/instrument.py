"""Attach work and witness diagnostics to the same trial hull as 21-impact-depth."""
from pathlib import Path

HERE = Path(__file__).resolve().parent


def measure(src, replace):
    path = src/'contact.rs'
    place = '        let previous = self.stamp.take();'
    replace(path, place, place + '\n        let old_momentum = attitude.momentum;')
    place = '        attitude.momentum = attitude.momentum + basis.world(total.torque);'
    # Keep the first projections[] entry for 21-impact-depth's journal annotation.
    place2 = '        result\n    }\n'
    s = path.read_text()
    a = s.index(place)
    b = s.index(place2,a)
    path.write_text(s[:b] + (HERE/'measure.rs').read_text() + s[b:])
    place = '        let wall = if let rim::Apron::Clear = apron {'
    replace(path, place, place + '''
            let v = |p:Vec3| format!("{} {} {}",p.x,p.y,p.z);
            let shape = self.shape.solids[0].piece.deformed(self.pose(0)).placed(props.center,|w|basis.world(w));
            let lower = local.r.len()-body.radius()+shape.support(local.r.normalized() * -1.).dot(local.r.normalized());
            let (off,size) = shape.bounds();
            let ceiling = start.unwrap().incoming().apron_ceiling(local.r,time,off.len()+size).unwrap();
            self.projections.push(format!("clear,{time},{dt},{gap},{},{lower},{ceiling},{},{},{}",
                props.mass,v(local.r),shape.witness(),terrain.revision()));''')
    with (src/'contact/rim.rs').open('a') as f:
        f.write('''
impl RimStart {
    pub(super) fn previous(&self, hull:&Hull, center:Vec3, arm:Vec3) -> Vec3 {
        let now = hull.pose(0);
        let q = now.inverse_direction(arm + center - now.point(Vec3::ZERO));
        self.position + self.basis.world(self.pose.point(q) - self.center)
    }
    pub(super) fn incoming(&self) -> &Terrain { &self.bed }
}
''')
    path = src/'witness.rs'
    replace(path,'    floor: Log,','    floor: Log,\n    audit: Log,')
    replace(path,'        floor: log(','''        audit: log("audit.csv", ""),
        floor: log(''')
    replace(path,'                let extra = if f.ship(id).is_some()', '''                if log.starts_with("audit,") || log.starts_with("clear,") {
                    writeln!(s.audit,"{seq},{id},{log}").unwrap();
                    continue;
                }
                let extra = if f.ship(id).is_some()''')
    replace(path,'t.joints, t.floor, t.tanks','t.joints, t.floor, t.audit, t.tanks')
    path = src/'debris.rs'
    replace(path,'if self.hull.projections.len() > log_len {',
            'if self.hull.projections.len() > log_len && !self.hull.projections[log_len].starts_with("audit,") {')
