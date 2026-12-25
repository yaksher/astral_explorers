//! The desktop renderer and the standalone AEM authoring tool share this
//! validation and transform. Coordinates are in the original artwork frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Deserialize),
    serde(rename_all = "lowercase")
)]
pub enum EndNormal {
    Keep,
    Radial,
    Cap,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "desktop",
    derive(serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Run {
    pub first: u32,
    pub count: u32,
    pub weight: f32,
    pub normal: EndNormal,
}

#[derive(Debug)]
pub struct End<'a> {
    pub radius: f32,
    pub runs: &'a [Run],
}

fn validate_end(end: &End<'_>, count: usize) -> Result<(), &'static str> {
    if !end.radius.is_finite() || end.radius <= 0.0 || end.radius > 10_000.0 {
        return Err("invalid visual radius");
    }
    let mut previous = 0;
    for run in end.runs {
        let first = run.first as usize;
        let last = first
            .checked_add(run.count as usize)
            .ok_or("run overflow")?;
        if run.count == 0
            || first < previous
            || last > count
            || !run.weight.is_finite()
            || !(0.0..=1.0).contains(&run.weight)
        {
            return Err("invalid/unsorted visual vertex run");
        }
        previous = last;
    }
    Ok(())
}

fn overlap(a: &[Run], b: &[Run]) -> bool {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (x, y) = (a[i], b[j]);
        let (x_end, y_end) = (
            u64::from(x.first) + u64::from(x.count),
            u64::from(y.first) + u64::from(y.count),
        );
        if x_end <= u64::from(y.first) {
            i += 1;
        } else if y_end <= u64::from(x.first) {
            j += 1;
        } else {
            return true;
        }
    }
    false
}

pub fn validate(lower: &End<'_>, upper: &End<'_>, n: usize) -> Result<(), &'static str> {
    validate_end(lower, n)?;
    validate_end(upper, n)?;
    if overlap(lower.runs, upper.runs) {
        return Err("visual end runs overlap");
    }
    Ok(())
}

pub fn morph(
    mut p: [f32; 3],
    old: [f32; 3],
    end: &End<'_>,
    run: Run,
    upper: bool,
) -> Option<([f32; 3], [f32; 3])> {
    if !p.iter().all(|x| x.is_finite() && x.abs() <= 10_000.0)
        || !(0.99..=1.01).contains(&old.iter().map(|x| x * x).sum::<f32>())
    {
        return None;
    }
    if run.weight == 0.0 {
        return Some((p, old));
    }
    let r = p[0].hypot(p[2]);
    if !r.is_finite() || r <= 0.0 {
        return None;
    }
    let radial = [p[0] / r, 0.0, p[2] / r];
    let rr = if run.weight == 1.0 {
        end.radius
    } else {
        r + (end.radius - r) * run.weight
    };
    p[0] = radial[0] * rr;
    p[2] = radial[2] * rr;
    if !p.iter().all(|x| x.is_finite() && x.abs() <= 10_000.0) {
        return None;
    }
    let dst = match run.normal {
        EndNormal::Keep => return Some((p, old)),
        EndNormal::Radial => radial,
        EndNormal::Cap => [0.0, if upper { 1.0 } else { -1.0 }, 0.0],
    };
    let mixed = if run.weight == 1.0 {
        dst
    } else {
        std::array::from_fn(|k| old[k] * (1.0 - run.weight) + dst[k] * run.weight)
    };
    let length = mixed.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_finite() || length <= 1e-6 {
        return None;
    }
    Some((p, mixed.map(|x| x / length)))
}
