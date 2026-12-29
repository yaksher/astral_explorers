// Evaluate support in the same posed coordinates as Water::load. Include
// geometrically dry cells. Compare to direct rigid velocity at witnesses.
impl Cell {
    pub(crate) fn cap_support(&self, f: Flow, n: Vec3) -> (f64, bool) {
        let k = n.cross(f.spin);
        let rel = self.center - f.center;
        let direct = |r: Vec3| (f.velocity + f.spin.cross(r)).dot(n).abs();
        let linear = |r: Vec3| f.velocity.dot(n) + k.dot(r);
        let tip = self.axial * self.half;
        let mut witness: f64 = 0.;
        let (peak, round) = match self.section {
            Section::Rect { u, v } => {
                for end in [rel - tip, rel + tip] {
                    for edge in [end - u, end + u] {
                        witness = witness.max(direct(edge - v)).max(direct(edge + v));
                    }
                }
                (linear(rel).abs()+k.dot(tip).abs()+k.dot(u).abs()+k.dot(v).abs(), false)
            }
            Section::Round {u,base,top} => {
                let v = self.axial.cross(u);
                let radial = u*k.dot(u) + v*k.dot(v);
                let dir = if radial.len()>0. {radial*radial.len().recip()} else {u};
                let mut peak: f64 = 0.;
                for (end,r) in [(rel-tip,base),(rel+tip,top)] {
                    witness=witness.max(direct(end-dir*r)).max(direct(end+dir*r));
                    peak=peak.max(linear(end).abs()+k.dot(u).hypot(k.dot(v))*r);
                }
                (peak,true)
            }
        };
        assert!((peak-witness).abs() <= 1e-8*(1.+peak));
        (peak, round)
    }
}
