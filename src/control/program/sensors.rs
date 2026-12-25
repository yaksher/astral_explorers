//! The only reads available to player code. Cache expensive samples within
//! this transaction only. Even cached reads count against the host quota.
use super::{Fault, Work};
use crate::flight::{AirData, Body, Elements, Flight, Vec3};
use std::cell::OnceCell;

macro_rules! sensors {
    ($($tag:ident => $name:literal),* $(,)?) => {
        #[derive(Clone,Copy,Debug)]
        pub(super) enum Sensor {$($tag,)*}
        impl Sensor {
            pub(super) fn named(name:&str)->Option<Self>{
                match name {$($name=>Some(Self::$tag),)* _=>None}
            }
        }
    };
}

sensors! {
    Elapsed=>"elapsed", Time=>"time", Moon=>"moon", Parts=>"parts", Stages=>"stages",
    Mass=>"mass", Fuel=>"fuel", Power=>"power", Load=>"g", HasJets=>"has_jets",
    Altitude=>"altitude", Clearance=>"clearance", Vertical=>"vertical", Horizontal=>"horizontal",
    OrbitSpeed=>"speed", Bound=>"bound", Ap=>"apoapsis", Pe=>"periapsis",
    Tilt=>"tilt", Wx=>"wx", Wy=>"wy", Wz=>"wz", Vx=>"vx", Vy=>"vy", Vz=>"vz",
    Cx=>"cx", Cy=>"cy", Cz=>"cz",
    Mach=>"mach", Pressure=>"pressure", Drag=>"drag", Flow=>"jet_flow",
    Slot=>"slot", Prop=>"propellant", Jet=>"jet", Engine=>"thrust",
    Temperature=>"temperature", Damage=>"damage", Jammed=>"jammed",
}
impl Sensor {
    pub(super) fn needs_slot(self) -> bool {
        use Sensor::*;
        matches!(
            self,
            Slot | Prop | Jet | Engine | Temperature | Damage | Jammed
        )
    }
}
pub(super) struct Snapshot<'a> {
    f: &'a Flight,
    pub elapsed: f64,
    clearance: OnceCell<f64>,
    motion: OnceCell<(Vec3, Vec3)>,
    velocity: OnceCell<Vec3>,
    orbit: OnceCell<Elements>,
    air: OnceCell<Option<AirData>>,
}

impl<'a> Snapshot<'a> {
    pub(super) fn new(f: &'a Flight, elapsed: f64) -> Self {
        Self {
            f,
            elapsed,
            clearance: OnceCell::new(),
            motion: OnceCell::new(),
            velocity: OnceCell::new(),
            orbit: OnceCell::new(),
            air: OnceCell::new(),
        }
    }
    pub(super) fn parts(&self) -> usize {
        self.f.impact_damage().len()
    }

    pub(super) fn read(&self, sensor: Sensor, i: usize, work: &mut Work) -> Result<f64, Fault> {
        use Sensor::*;
        let f = self.f;
        let stage = f.stages().last().unwrap();
        work.query(match sensor {
            Clearance if self.clearance.get().is_none() => 48 + 4 * self.parts() as u16,
            Cx | Cy | Cz | Wx | Wy | Wz if self.motion.get().is_none() => {
                8 + 2 * self.parts() as u16
            }
            Ap | Pe | Bound if self.orbit.get().is_none() => 24,
            Mach | Pressure if self.air.get().is_none() => 24,
            Tilt | Vertical | Horizontal | OrbitSpeed | Altitude | Vx | Vy | Vz => 10,
            _ => 1,
        })?;
        let motion = || self.motion.get_or_init(|| f.center_and_spin());
        let velocity = || {
            self.velocity.get_or_init(|| {
                let v = f.surface_velocity();
                let (x, y) = (f.right(), f.direction());
                Vec3::new(x.dot(v), y.dot(v), x.cross(y).dot(v))
            })
        };
        let orbit = || self.orbit.get_or_init(|| f.orbit());
        let air = || self.air.get_or_init(|| f.air_data());
        Ok(match sensor {
            Elapsed => self.elapsed,
            Time => f.time,
            Moon => f64::from(f.body == Body::Moon),
            Parts => self.parts() as f64,
            Stages => f.stages().len() as f64,
            Mass => f.mass(),
            Fuel => f.fuel_fraction(),
            Power => f.throttle,
            Load => f.load_g,
            HasJets => f64::from(f.has_rcs()),
            Altitude => f.center_altitude(),
            Clearance => *self.clearance.get_or_init(|| f.altitude()),
            Vertical => f.vertical_speed(),
            Horizontal => f.horizontal_speed(),
            OrbitSpeed => f.speed(),
            Bound => f64::from(orbit().apoapsis.is_some()),
            Ap => orbit().apoapsis.ok_or(Fault::Unavailable)?,
            Pe => orbit().periapsis,
            Tilt => f.tilt().to_radians(),
            Cx => motion().0.x,
            Cy => motion().0.y,
            Cz => motion().0.z,
            Wx => motion().1.x,
            Wy => motion().1.y,
            Wz => motion().1.z,
            Vx => velocity().x,
            Vy => velocity().y,
            Vz => velocity().z,
            Mach => air().map_or(0., |a| a.mach),
            Pressure => air().map_or(0., |a| a.pressure),
            Drag => f.drag(),
            Flow => f.rcs_allocation().map_or(0., |a| a.flow),
            Slot => i as f64,
            Prop => stage.propellant_mass(i),
            Jet => f64::from(stage.reaction_motor(i)),
            Engine => f.engine_output(i),
            Temperature => f.part_heat(i).ok_or(Fault::Unavailable)?.kelvin,
            Damage => f64::from(f.impact_damage()[i]) * 0.01,
            Jammed => f64::from(f.jammed(i)),
        })
    }
}
