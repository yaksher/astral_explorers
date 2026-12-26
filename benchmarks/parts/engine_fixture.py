"""Generate synthetic liquid motors and check the engine designer comparison."""
import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from import_ksp import definition, parse, record

SOURCE = """PART {
    name = Arc
    title = Arc
    category = Engine
    mass = 0.1
    attachRules = 1,0
    MODULE {
        name = ModuleEngines
        maxThrust = 60
        PROPELLANT { name = LiquidFuel }
        PROPELLANT { name = Oxidizer }
        atmosphereCurve {
            key = 1 240 -60 -40
            key = 0 300 0 -20
            key = 3 20 -10 0
        }
    }
}"""


def main(folder):
    folder.mkdir(parents=True)
    # The graph only reads ratings. Neither motor is installed or rendered.
    (folder / "unused.aem").touch()
    with (folder / "parts.toml").open("w", encoding="utf-8") as output:
        for source in [SOURCE, SOURCE.replace("Arc", "RadialArc").replace("1,0", "0,1")]:
            fields, radial, _ = definition(parse(source).node("PART"), {})
            fields.update(height=1, width=1, model="unused.aem")
            if radial:
                fields["mount_depth"] = 1
            output.write(record(fields))


def check_report(lines):
    expected = "275.000 s, 55.000 kN, 20.394 kg/s"
    rows = {"KspArc_2419": [], "KspRadialArc_29752": []}
    for line in lines:
        name, _, ratings = line.strip().partition(" at 0.5 atm | ")
        if name in rows:
            rows[name].append(ratings)
    for name, ratings in rows.items():
        if ratings != [expected]:
            raise ValueError(
                f"{name} at 0.5 atm should appear once with {expected}. "
                f"Found {ratings!r}"
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("folder", nargs="?", type=Path, help="new fixture directory")
    mode.add_argument("--check-report", type=Path, metavar="LOG", help="designer test output")
    args = parser.parse_args()
    try:
        if args.check_report is not None:
            with args.check_report.open(encoding="utf-8") as report:
                check_report(report)
            print("Both synthetic liquid engine comparisons matched.")
        else:
            main(args.folder)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")
