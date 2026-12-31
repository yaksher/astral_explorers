// Optional refinement of a failed whole-ball certificate. The box axes are
// the barrel, its downward radial vector and the corresponding transverse.
impl RimStart {
    fn verify_cells(&self, solid: Piece, center: Vec3, time: f64) -> bool {
        use crate::encounter::CrossSection::Disk;
        let (offset, size) = solid.bounds();
        let Disk { axis, .. } = solid.cross_section(offset) else { return false };
        let cap = |sign| solid.cross_section(offset + axis * (size * sign));
        let Disk { center: a, radius: ra, .. } = cap(-1.) else { return false };
        let Disk { center: b, radius: rb, .. } = cap(1.) else { return false };
        let pos = center + offset;
        let half = (b-a).len() * 0.5;
        let radius = ra.max(rb);
        let up = pos.normalized();
        let normal = up.cross(axis);
        if normal.len() < 1e-5 {return false;}
        let side = normal.normalized();
        let down = side.cross(axis);
        let axes = [axis,down,side];
        let mut todo = vec![[(-half,half),(-radius,radius),(-radius,radius)]];
        let height = pos.len() - Body::Earth.radius();
        for _ in 0..192 {
            let Some(mut cell) = todo.pop() else {return true;};
            let (u,v) = cell[2];
            let radial = (radius*radius - u.max(-v).max(0.).powi(2)).max(0.).sqrt();
            cell[1].0 = cell[1].0.max(-radial);
            cell[1].1 = cell[1].1.min(radial);
            if cell[1].0 > cell[1].1 {continue;}
            let mut lower = height;
            let mut mid = pos;
            let mut width2 = 0.;
            let mut longest = 0.;
            let mut axis = 0;
            for (i,(lo,hi)) in cell.into_iter().enumerate() {
                let p = axes[i].dot(up);
                lower += (p*lo).min(p*hi);
                mid = mid + axes[i] * (0.5*(lo+hi));
                width2 += (hi-lo).powi(2);
                if hi-lo > longest {axis=i;longest=hi-lo;}
            }
            let Some(bound) = self.bed.apron_ceiling(mid,time,0.5*width2.sqrt()) else {return false;};
            if lower > bound + SKIN {continue;}
            if longest < SKIN {return false;}
            let (lo,hi) = cell[axis];
            for span in [(lo,0.5*(lo+hi)),(0.5*(lo+hi),hi)] {
                cell[axis]=span;
                todo.push(cell);
            }
        }
        false
    }
}
