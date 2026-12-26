"""Convert two synthetic liquid motors for the engine designer comparison."""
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


if __name__ == "__main__":
    main(Path(sys.argv[1]))
