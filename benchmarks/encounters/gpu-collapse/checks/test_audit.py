"""Synthetic traces for testing the reader. These are never solver observations."""
import csv
import tempfile
import unittest
from pathlib import Path

from audit import audit, event_groups
from controls import Case, SCENES
from material import permanent_set
from reference import compression_reference, first_contact, load_scene


def synthetic():
    nodes = []
    stats = []
    for tick in (0,1):
        stats.append(dict(tick=tick,time=tick/60,backend="synthetic",device="test",
                          contacts=tick,floor=0,yields=0,breaks=0,kinetic_j=(1-tick)*1e8,
                          potential_j=0,elastic_j=0,contact_j=tick*1e8,fracture_j=0,
                          plastic_j=0,residual_j=0))
        for i, sign in enumerate((-1,1)):
            nodes.append(dict(tick=tick,id=i,craft=i,part=0,x=sign*(.5 if tick else 10),
                              y=0,z=0,vx=0 if tick else -sign*10000,vy=0,vz=0,mass=1,radius=.5))
    events = [dict(tick=1,step=0,time=.00095,kind="contact",a=0,b=1,bond=-1,
                   gap=0,vn=-20000,impulse=10000,nx=-1,ny=0,nz=0,work=1e8)]
    return dict(nodes=nodes,stats=stats,events=events,bonds=[])


def run_trace(data, backend="synthetic"):
    with tempfile.TemporaryDirectory() as temp:
        for name, rows in data.items():
            with (Path(temp)/(name+".csv")).open("w", newline="") as f:
                writer = csv.DictWriter(f,fieldnames=list(rows[0]) if rows else ["tick","id"])
                writer.writeheader()
                writer.writerows(rows)
        return audit(Path(temp),Case("fast"),16,backend)


class Controls(unittest.TestCase):
    def test_geometry(self):
        for name, when in (("fast",.00095),("offset",.00096),("panel-bead",.00442)):
            a, b, *_ = load_scene(SCENES/(name+".scene")).nodes
            self.assertAlmostEqual(first_contact(a,b,1/60).time,when)
        for name in ("tangent","near-miss","separating","different-times","panel-hole"):
            a, *others = load_scene(SCENES/(name+".scene")).nodes
            for b in others:
                self.assertIsNone(first_contact(a,b,1))

    def test_continuous_limit(self):
        scene = load_scene(SCENES / "compress.scene")
        # 1 microsecond and 0.5 microsecond scalar steps through the first unload.
        exact = permanent_set()
        errors = []
        for n in (5000,10000):
            for state in compression_reference(scene, "crush", .005/n, n):
                pass
            _, _, rest, work, damping, numerical = state
            errors.append(abs(1-rest-exact["shortening_m"]))
            self.assertLess(abs(work-exact["plastic_j"]), .1)
            self.assertGreater(damping, 0.)
            self.assertGreater(numerical, 0.)
        self.assertLess(errors[1], errors[0])
        self.assertLess(errors[1], .00001)

    def test_invalid_bond_events(self):
        scene = load_scene(SCENES / "recontact.scene")
        case = Case("recontact", "brittle", 2)
        event, = synthetic()["events"]
        with self.assertRaisesRegex(ValueError,"active bond"):
            event_groups(scene,case,16,[event])
        failed = dict(event, kind="break", impulse=0., bond=0)
        with self.assertRaisesRegex(ValueError,"stale bond"):
            event_groups(scene,case,16,[failed,failed])
        with self.assertRaisesRegex(ValueError,"plastic flow"):
            event_groups(scene,case,16,[dict(failed,kind="yield")])

    def test_complete_trace(self):
        self.assertEqual(run_trace(synthetic())["status"],"pass")
        with self.assertRaisesRegex(ValueError, "backend"):
            run_trace(synthetic(), "metal")

    def test_v2_account_corruptions(self):
        for field, error in [("kick_error_j","gravity work"), ("end_depth","published depth"),
                             ("dashpot_j","unattached damper"), ("integration_j","split residual")]:
            data = synthetic()
            for r in data["stats"]:
                r.update(kick_error_j=0.,end_depth=0.,path_depth=0.,dashpot_j=0.,integration_j=0.)
            data["stats"][1][field] = 1e6
            if field=="dashpot_j":
                data["stats"][1]["integration_j"] = -1e6
            with self.subTest(field=field), self.assertRaisesRegex(ValueError,error):
                run_trace(data)

    def test_corruptions(self):
        for table, row, field, value, expected in [
            ("nodes",3,"vx",float("nan"),"nonfinite"),
            ("nodes",3,"mass",.5,"mass"),
            ("nodes",3,"part",1,"labels"),
            ("nodes",3,"id",0,"order"),
            ("nodes",3,"x",.51,"post-flight position"),
            ("stats",1,"time",.01,"clock"),
            ("stats",1,"contacts",0,"counter"),
            ("stats",1,"residual_j",1e6,"energy closure"),
            ("stats",1,"contact_j",0,"contact work sum"),
            ("events",0,"gap",.002,"gap"),
            ("events",0,"time",.0009499,"first contact time"),
            ("events",0,"nx",1,"contact normal"),
            ("events",0,"vn",1,"separating"),
            ("events",0,"impulse",-1,"nonpositive"),
            ("events",0,"impulse",20000,"normal impulse"),
            ("events",0,"step",1,"substep"),
        ]:
            with self.subTest(field=field):
                data = synthetic()
                data[table][row][field] = value
                try:
                    result = run_trace(data)
                except ValueError as exc:
                    self.assertIn(expected,str(exc))
                else:
                    self.assertEqual(result["status"],"fail")
                    self.assertIn(expected,result["reason"])

    def test_missing_or_double(self):
        data = synthetic()
        data["nodes"].pop()
        with self.assertRaisesRegex(ValueError,"incomplete"):
            run_trace(data)
        data = synthetic()
        data["events"].clear()
        data["stats"][1].update(contacts=0,contact_j=0)
        self.assertIn("missed hit",run_trace(data)["reason"])
        data = synthetic()
        data["events"] *= 2
        data["stats"][1].update(contacts=2,contact_j=2e8)
        self.assertIn("repeated",run_trace(data)["reason"])


if __name__ == "__main__":
    unittest.main()
