// Read only public installed hardware and pad inventories at f3ccbff8.
use astral_explorers::{craft::Craft, flight::Flight};

fn main() {
    let craft = Craft::lunar();
    let report = craft.check();
    let flight = Flight::try_new(&craft).unwrap();
    let mut total = 0.;
    println!(
        "slot,name,stage,x,y,z,height,top,bottom,dry,fuel,oxidizer,local,impact,crush,mount,span,shell,radius,barrel,nose"
    );
    for (slot, &item) in report.instances().iter().enumerate() {
        let stage = report
            .groups
            .iter()
            .position(|g| g.instances.len() > slot)
            .unwrap();
        let [x, y, z] = item.center();
        let hardware = item.hardware();
        let [fuel, oxidizer, local] = flight.propellants(slot).unwrap_or_default();
        let [shell, radius, barrel, nose] = item.fairing.map_or([0.; 4], |f| {
            [
                f.shell_mass(),
                f.radius() as f64,
                f.barrel() as f64,
                f.nose() as f64,
            ]
        });
        let dry = item.dry();
        total += dry + fuel + oxidizer + local;
        println!(
            "{slot},{},{stage},{x},{y},{z},{},{},{},{dry},{fuel},{oxidizer},{local},{},{},{},{},{shell},{radius},{barrel},{nose}",
            item.part.spec().name,
            item.height(),
            hardware.top_width,
            hardware.bottom_width,
            hardware.impact,
            hardware.crush_depth,
            hardware.mount_strength,
            item.wall_depth()
        );
    }
    assert!((total - report.mass).abs() < 1e-5 && (total - flight.mass()).abs() < 1e-5);
    eprintln!(
        "{} installed slots, {total} kg wet",
        report.instances().len()
    );
}
