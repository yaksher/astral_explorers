//! Fixed-epoch scene-only contact sheet camera views; no Game or motion.
#[allow(dead_code)]
#[path="src/landscape.rs"]
mod landscape;
use astral_explorers::flight::{Body,Vec3};
use landscape::{View,neutral_sky_probe};
use std::io::{self,Write};
fn main(){
    // Snapshot existing neutral body positions once at epoch zero, exactly
    // as static gallery views do. Never advance or evaluate a flight path.
    let centers=Body::ALL.map(|b|b.position(0.));
    let mut out=io::BufWriter::new(io::stdout().lock());
    for body in Body::ALL {
        for zoom in [2.0,3.0,8.0] {
            for i in 0..12 {
                let yaw=f64::from(i)*std::f64::consts::TAU/12.;
                for pitch in [-0.8_f64,-0.3,0.3,0.8] {
                    let delta=Vec3::new(yaw.sin()*pitch.cos(),yaw.cos()*pitch.cos(),pitch.sin())*body.radius()*zoom;
                    let eye=centers[body as usize]+delta;
                    let forward=delta.normalized()*-1.;let right=forward.cross(Vec3::Z).normalized();let up=right.cross(forward);
                    let eyes=centers.map(|c|eye-c);
                    for pivot in [[720.0_f64,450.],[800.,460.]] {
                        let w=1440_f64;let h=900_f64;let focal=h*3_f64.sqrt()*0.5;
                        let view=View{axes:[right,up,forward],size:[2.*pivot[0].max(w-pivot[0]),2.*pivot[1].max(h-pivot[1])],focal,angle:0.35_f64.to_radians(),map:true,time:0.};
                        let mut scene=[0.;92];scene[0]=w as f32;scene[1]=h as f32;scene[2]=2.;
                        scene[16..19].copy_from_slice(&[pivot[0] as f32,pivot[1] as f32,focal as f32]);
                        for (i,v) in [(19,right),(22,up),(25,forward)]{scene[i..i+3].copy_from_slice(&[v.x as f32,v.y as f32,v.z as f32]);}
                        scene[30]=2.;neutral_sky_probe(eyes,&view).submit_map(&mut scene);
                        // Each fixed scene record: focus ID, visual air presence, zoom, then original Scene words.
                        out.write_all(&[body as u8,u8::from(body.atmosphere()>0.),zoom as u8,0]).unwrap();
                        for f in scene {out.write_all(&f.to_le_bytes()).unwrap();}
                    }
                }
            }
        }
    }
}
