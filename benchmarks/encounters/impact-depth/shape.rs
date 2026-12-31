// Included inside encounter.rs in the private source archive.
impl Piece {
    pub(crate) fn witness(&self) -> String {
        let v = |p: Vec3| format!("{} {} {}", p.x, p.y, p.z);
        let c = v(self.offset);
        match self.form {
            Form::Sphere(r) => format!("sphere {c} {r}"),
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                format!("taper {c} {} {half} {base} {top}", v(axis))
            }
            Form::Box {
                axes: [x, y, z],
                half,
            } => {
                format!("box {c} {} {} {} {}", v(x), v(y), v(z), v(half))
            }
        }
    }
}

impl Piece {
    pub(crate) fn sample_wall(&self, mut point: impl FnMut(Vec3)) {
        let Form::Taper {
            axis,
            half,
            base,
            top,
        } = self.form
        else {
            return;
        };
        let x = axis
            .cross(if axis.x.abs() < 0.7 { Vec3::X } else { Vec3::Y })
            .normalized();
        let y = axis.cross(x);
        for k in 0..64 {
            let phi = k as f64 * std::f64::consts::TAU / 64.;
            let d = x * phi.cos() + y * phi.sin();
            for i in 0..=8 {
                let t = i as f64 / 8.;
                point(
                    self.offset + axis * ((2. * t - 1.) * half) + d * ((1. - t) * base + t * top),
                );
            }
        }
    }
}
