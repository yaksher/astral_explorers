// Private child of transient. Only the outermost real call is drained to a
// trial hull. Shadow calls own their structure, pulse and excursion storage.
pub(crate) mod sleeve {
    use super::*;
    type Pair = [usize; 2];
    pub(crate) struct Sample(pub String, pub Vec<Deflection>);
    thread_local! {
        pub(super) static ENDS: std::cell::Cell<Option<Pair>> = const { std::cell::Cell::new(None) };
        pub(super) static GRID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        static LOG: std::cell::RefCell<Vec<Sample>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    pub(crate) fn begin(slots: Option<Pair>) {
        ENDS.set(slots);
        assert!(LOG.with_borrow(Vec::is_empty));
    }
    pub(crate) fn drain() -> Vec<Sample> {
        ENDS.set(None);
        LOG.with_borrow_mut(std::mem::take)
    }
    fn vec(p: Vec3) -> String {
        format!("{} {} {}",p.x,p.y,p.z)
    }
    fn value(p: Deflection) -> String {
        format!("{} {}",vec(p.translation),vec(p.rotation))
    }
    pub(super) fn attach(stack: &super::super::Stack) -> Option<usize> {
        let slots=ENDS.get()?;
        stack.joints.iter().position(|j|j.installed_slots()==slots ||
            j.installed_slots()==[slots[1],slots[0]])
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn log(stack:&super::super::Stack, id:Option<usize>, phase:&str,
                      elapsed:f64,h:f64,dt:f64, coupled:bool, refine:bool, initial:f64,
                      remaining:f64,fraction:f64,work:f64, x:&[Deflection],
                      v:&[Deflection], a:&[Deflection], history:&[Set],damage:&[f64],
                      masses:&[Mass], tail:&[Impact], loads:&[Loads], pose:&[Deflection]) {
        let Some(i)=id else{return};
        let j=&stack.joints[i];
        let spring=&stack.springs[i];
        let ends=spring.ends;
        let [t,e]=ENDS.get().unwrap();
        let rest=j.rest(&history[j.id]);
        let travel=ends.relative(x);
        let adjusted=if j.reseated {travel-rest} else {travel};
        let failure=stack.joints.iter().filter(|o|damage[o.id]>=1.)
            .map(|o|o.id.to_string()).collect::<Vec<_>>().join(" ");
        let mut fields=vec![phase.to_string(),failure];
        macro_rules! push { ($($x:expr),*)=>{ $(fields.push(($x).to_string());)* }; }
        push!(GRID.get(),elapsed,h,dt,t,e,j.id,j.parent,j.child,j.reversed,j.continuous,
              j.reseated,stack.joints.iter().filter(|o|o.reseated).count(),coupled,refine,
              j.limits.lever,j.limits.fracture,j.mount_crush,vec(j.normal),spring.orientation,
              ends.a,ends.b,vec(ends.ra),vec(ends.rb),value(travel),value(rest),
              -spring.orientation*travel.translation.dot(j.normal),
              j.limits.travel(j.fold_travel(adjusted)),j.opened(travel,&history[j.id]),
              damage[j.id],history[j.id].dissipated,initial,remaining,fraction,work,
              stack.members.len(),masses.iter().map(|m|m.kg).sum::<f64>());
        for k in [t,e] {
            push!(masses[k].kg,value(x[k]),value(v[k]),value(a[k]),vec(tail[k].force),
                  vec(tail[k].torque),tail[k].joules,vec(loads[k].force),vec(loads[k].torque));
        }
        let mut view=pose.to_vec();
        for (slot,m) in stack.members.iter().enumerate(){view[m.id]=x[slot];}
        LOG.with_borrow_mut(|out|out.push(Sample(fields.join(","),view)));
    }
}
