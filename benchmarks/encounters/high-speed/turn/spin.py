"""Isolate the upper bound for torque-free singleton turns on accepted steps."""
from pathlib import Path
import sys

from prepare import mirror, replace

dest = Path(sys.argv[1])
mirror(dest, True)
src = dest / "src"
replace(src / "stamp.rs", [
    ("pub singleton: bool,", "pub singleton: bool, pub coast: bool, pub free: bool, pub axial: bool,"),
    ('{}",', '{},{},{},{}",'),
    ("s.singleton as u8", "s.singleton as u8, s.coast as u8, s.free as u8, s.axial as u8"),
])
replace(src / "ground.rs", [("s.omega = rate;", """s.omega = rate;
                s.coast = coasting;
                s.free = self.torque == Some(Vec3::ZERO);
                s.axial = self.inertia.body.axially_symmetric();""")])
