"""Additional rejected inputs at each qualified real hit, on copies only."""
def instrument(base, edit):
    edit(base/'src/contact.rs',
         ('start.strike(', 'start.checked('),
         ('energy -= point.soil_share * normal;', '''
                if wall.is_some() {
                    eprintln!("BUDGET,{time},{},{closing},{normal},{energy},{},{},{}", point.push,
                              point.soil_share, self.points.len(), scale);
                }
                energy -= point.soil_share * normal;'''))
    edit(base/'src/ground_damage.rs',
         ('let site = fixed(position + basis.world(arm));', '''
            eprintln!("MARK,{time},{mass},{},{density},{speed},{engaged},{}",self.compression,
                rim_radius(body, a, density, speed));
            let site = fixed(position + basis.world(arm));'''))
    edit(base/'src/contact/rim.rs',
         ('pub(in crate::flight) struct RimStart {', '#[derive(Clone)]\npub(in crate::flight) struct RimStart {'),
         ("pub(super) struct Step<'a> {", "#[derive(Clone, Copy)]\npub(super) struct Step<'a> {"))
    with (base/'src/contact/rim.rs').open('a') as f:
        f.write('''
impl RimStart {
    pub(super) fn checked(
        &self, hull:&Hull, patch:GroundPatch, local:&State,
        attitude:&Attitude, props:Properties, step:Step<'_>
    ) -> Option<Hit> {
        let h = self.strike(hull,patch,local,attitude,props,step)?;
        let check = |s:&Self,l:&State| s.strike(hull,patch,l,attitude,props,step).is_some();
        let mut prior = self.clone();
        prior.time -= 1e-6;
        assert!(!check(&prior,local));
        prior = self.clone();
        prior.bed = Terrain::default();
        assert!(!check(&prior,local));
        prior = self.clone();
        prior.position = local.r;
        prior.center = props.center;
        prior.basis = attitude.basis;
        prior.pose = hull.pose(h.slot);
        assert!(!check(&prior,local));
        let basis = attitude.basis;
        let body=patch.body;
        let n=basis.world(h.normal);
        let tangent=n.clockwise().normalized();
        let spin=attitude.omega(props.inertia)-basis.local(body.rotation().spin());
        let zero=body.surface_velocity(local.r)-basis.world(
            spin.cross(h.arm)+step.field.at(h.slot,h.arm+props.center));
        let mut trial=*local;
        for v in [n*200., tangent*1000.-n*110., n*(-99.)] {
            trial.v=zero+v;
            assert!(!check(self,&trial));
        }
        // A true closing approach of 210 m/s on the identical geometry.
        trial.v=zero-n*210.;
        assert!(check(self,&trial));
        eprintln!("CHALLENGE,{},{}",self.time,step.time);
        Some(h)
    }
}
''')
