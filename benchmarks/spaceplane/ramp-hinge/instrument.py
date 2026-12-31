"""Install the flight probes only in the pinned headless archive."""
from pathlib import Path
import shutil
import subprocess

here = Path(__file__).resolve().parent
work = here.parents[2] / "dist/22-ramp-hinge/work"
assert work.joinpath("src/flight.rs").is_file() and not work.joinpath(".git").exists()
# The uninstrumented pin runs the permanent regression. The A/B harness
# compiles only the runtime diff so mode 0 can run the original library tests.
runtime, _ = (here / "candidate.patch").read_bytes().split(b"--- a/src/flight/spool_interruptions.rs")
subprocess.run(["/usr/bin/patch", "-s", "-p1"], cwd=work, input=runtime, check=True)


def patch(file, old, new):
    path = work / "src" / file
    src = path.read_text()
    assert src.count(old) == 1, old
    path.write_text(src.replace(old, new))


patch("flight.rs", "mod spool_interruptions;", """mod spool_interruptions;
#[cfg(test)]
mod ramp_hinge;""")
patch("flight.rs", "                if !pulse.ramping\n", """                if ramp_hinge::MODE.get() == 2
                    && !pulse.ramping
""")
patch("flight.rs", "                    let end = self.time + control.hinge_interval;", """                    ramp_hinge::BOUND.set(true);
                    let end = self.time + control.hinge_interval;""")
patch("flight.rs", "                    if until < end {\n                        control.hinge_interval", """                    ramp_hinge::BOUND.set(false);
                    if until < end {
                        control.hinge_interval""")
patch("ground.rs", "        // Only resolve individual sites near the surface.", """        super::ramp_hinge::count(false);
        // Only resolve individual sites near the surface.""")
patch("ground.rs", "            let gap = start.elevation_gap(self.terrain) - reach;", """            super::ramp_hinge::count(true);
            let gap = start.elevation_gap(self.terrain) - reach;""")
patch("rotation.rs", "        (self.basis.world(wheel + external), max_step, axis)", """        ramp_hinge::load(control.hinge_interval, command, requested, loads.force, loads.torque,
            drive.torque, wheel);
        (self.basis.world(wheel + external), max_step, axis)""")
patch("flight.rs", "            // A sweep fits a single smooth force interval.", """            ramp_hinge::sample(self, row, props.center, air.fins, motor_dt, &pulse, retry.is_some());
            // A sweep fits a single smooth force interval.""")
patch("flight.rs", "                resample = Some((trial.end, jet_braking));", """                ramp_hinge::log(self, 0., 0.);
                resample = Some((trial.end, jet_braking));""")
patch("flight.rs", "            self.attitude.integrate(torque, props.inertia, elapsed);", """            self.attitude.integrate(torque, props.inertia, elapsed);
            ramp_hinge::log(self, elapsed, used);""")
shutil.copyfile(here / "probe.rs", work / "src/flight/ramp_hinge.rs")
