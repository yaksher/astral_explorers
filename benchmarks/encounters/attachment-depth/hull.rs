// Private additions to contact.rs. Keep geometry in the frame of this hull.
impl Hull {
    pub(super) fn pair_slots(&self,time:f64)->Option<[usize;2]> {
        if time>=0.026 {return None}
        let frames=&self.shape.frames;
        let t=frames.iter().position(|f|f.kind==crate::craft::Part::SIC)?;
        let e=frames.iter().position(|f|f.kind==crate::craft::Part::FiveF1)?;
        Some([t,e])
    }

    fn pair_shapes(&self,slots:[usize;2])->String {
        let shape=|slot:usize|{
            let piece=self.solids().iter().find(|s|s.slot==slot).unwrap().piece;
            piece.deformed(self.pose(slot)).witness()
        };
        format!("{},{},{},{}",self.damage[slots[0]],self.damage[slots[1]],
                shape(slots[0]),shape(slots[1]))
    }

    pub(super) fn pair_result(&mut self,time:f64,rig:&[PartPose]) {
        let log=crate::craft::structure::sleeve::drain();
        if log.is_empty(){return}
        let slots=self.pair_slots(time).unwrap();
        let mut copy=self.clone();
        for crate::craft::structure::sleeve::Sample(line,values) in log {
            copy.articulate(&values,rig);
            self.projections.push(format!("@step,{time},{line},{}",copy.pair_shapes(slots)));
        }
    }

    pub(super) fn pair_pose(&mut self,tag:&str,start:f64,time:f64,p:Vec3,v:Vec3,mass:f64) {
        let Some(slots)=self.pair_slots(start) else {return};
        let shapes=self.pair_shapes(slots);
        self.projections.push(format!("@pose,{start},{time},{tag},{mass},{} {} {},{} {} {},{shapes}",
                                      p.x,p.y,p.z,v.x,v.y,v.z));
    }
}
