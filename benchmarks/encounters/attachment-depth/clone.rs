let watched = sleeve::attach(&self.stacks[row]);
if watched.is_some() && sleeve::GRID.get()==0 && coupled.is_none()
    && !self.stacks[row].joints.iter().any(|j| j.reseated)
    && dt<=super::RESPONSE_STEP && dt>1e-7 {
    for divisions in [1,2,4] {
        let mut shadow=self.clone();
        let mut input=tail.to_vec();
        let mut scratch=[0.;2];
        let scope=super::ResponseInterval {
            dt, coupled:None, rebound,
            excursion:if excursion.is_some(){Some(&mut scratch)}else{None}
        };
        sleeve::GRID.set(divisions);
        let _=shadow.respond_row((row,fuel),omega,loads,&mut input,scope,
                                  (|_,_|{}) as fn(f64,f64));
        sleeve::GRID.set(0);
    }
}
