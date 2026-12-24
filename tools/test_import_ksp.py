"""Synthetic ConfigNode and catalogue checks. No installed game is required."""

from math import cos, pi, sin, sqrt, tau
from pathlib import Path
from tempfile import TemporaryDirectory
import tomllib
import unittest

from PIL import Image

from import_ksp import bake_model, record, run
from ksp.catalogue import definition, isp_ratings, Unsupported
from ksp.config import parse
from ksp.mesh import Model


def part(body, category="Pods"):
    return parse(f"""PART {{
        name = test-kit
        title = #test
        mass = 0.25
        category = {category}
        {body}
    }}""").node("PART")


PROBE = """
    MODULE {
        name = ModuleCommand
        RESOURCE {
            name = ElectricCharge
            rate = 0.2
        }
    }
    MODULE {
        name = ModuleReactionWheel
        PitchTorque = 2
        YawTorque = 2
        RollTorque = 0.4
        RESOURCE {
            name = ElectricCharge
            rate = 0.3
        }
    }
    RESOURCE {
        name = ElectricCharge
        amount = 3
        maxAmount = 15
    }
"""


class ConfigTests(unittest.TestCase):
    def test_inline_braces_repeated_nodes_and_comments(self):
        root = parse("\ufeffPART { name = kit // }\n MODULE { mode = a=b } }\nPART { name = second }")
        self.assertEqual([p.get("name") for p in root.nodes("PART")], ["kit", "second"])
        self.assertEqual(root.node("PART").node("MODULE").get("mode"), "a=b")
        for bad in ("PART {", "}", "{ }"):
            with self.assertRaises(ValueError):
                parse(bad)

    def test_probe_has_separate_storage_idle_draw_and_wheel_cost(self):
        fields, radial, _ = definition(part(PROBE), {"#test": 'Unit "Atlas" node'})
        self.assertFalse(radial)
        self.assertEqual(fields["category"], "pods")
        self.assertTrue(fields["probe"])
        self.assertEqual(fields["label"], "Atlas")
        self.assertEqual(fields["dry"], 250)
        self.assertEqual(fields["charge"], 3)
        self.assertEqual(fields["capacity"], 15)
        self.assertEqual(fields["drain"], 0.2)
        self.assertEqual(fields["wheel_drain"], 0.3)
        self.assertEqual(fields["torque"], 2000)
        self.assertEqual(fields["roll_torque"], 400)
        with self.assertRaises(ValueError):
            definition(part(PROBE.replace("amount = 3", "amount = 90")), {})

    def test_cabin_is_not_a_command_station(self):
        cabin, _, _ = definition(part("CrewCapacity = 3", "Utility"), {})
        self.assertEqual(cabin["category"], "utility")
        self.assertEqual(cabin["crew"], 3)
        self.assertTrue(cabin["cabin"])
        pod, _, _ = definition(part("CrewCapacity = 2\nMODULE { name = ModuleCommand }"), {})
        self.assertEqual(pod["crew"], 2)
        self.assertNotIn("cabin", pod)
        self.assertNotIn("probe", pod)

    def test_auxiliary_equipment(self):
        panel, radial, _ = definition(part("""
            attachRules = 0,1,0,0,1
            MODULE {
                name = ModuleDeployableSolarPanel
                chargeRate = 8.4
            }""", "Electrical"), {})
        self.assertEqual(panel["solar"], 8.4)
        self.assertTrue(radial)
        chute, _, _ = definition(part("""
            MODULE {
                name = ModuleParachute
                fullyDeployedDrag = 200
                deployAltitude = 850
                minAirPressureToOpen = .03
            }""", "Utility"), {})
        self.assertEqual(chute["chute_area"], 500)
        self.assertEqual(chute["deploy_altitude"], 850)
        self.assertEqual(chute["min_pressure"], 0.03)

    def test_rocket_and_fuel_units(self):
        motor = """
            MODULE {
                name = ModuleEnginesFX
                maxThrust = 14
                PROPELLANT { name = LiquidFuel }
                PROPELLANT { name = Oxidizer }
                atmosphereCurve {
                    key = 1 240
                    key = 7 0.001
                    key = 0 300 0 0
                    key = 0.5 275 -41.5 -52
                }
            }
            MODULE {
                name = ModuleAlternator
                RESOURCE {
                    name = ElectricCharge
                    rate = 1.5
                }
            }
        """
        engine, _, _ = definition(part(motor, "Engine"), {})
        self.assertEqual(engine["category"], "engines")
        self.assertEqual(engine["thrust"], 14000)
        self.assertEqual(engine["isp"], 300)
        self.assertEqual(engine["isp_sea_level"], 240)
        saved = tomllib.loads(record(engine))["parts"][0]
        self.assertEqual(saved["isp_curve"], [
            [0, 300, 0, 0], [0.5, 275, -41.5, -52], [1, 240], [7, 0.001]
        ])
        with self.assertRaisesRegex(ValueError, "invalid Isp"):
            definition(part(motor.replace("1 240", "1 nan"), "Engine"), {})
        self.assertEqual(engine["alternator"], 1.5)
        self.assertEqual(engine["profile"]["shape"], "engine")
        legacy, _, _ = definition(part(motor, "Propulsion"), {})
        self.assertEqual(legacy, engine)
        resources = """
            RESOURCE { name = LiquidFuel
                amount = 45 }
            RESOURCE { name = Oxidizer
                amount = 55 }
        """
        tank, _, _ = definition(part(resources, "FuelTank"), {})
        self.assertEqual(tank["category"], "fuel_tanks")
        self.assertEqual(tank["fuel"], 500)
        legacy, _, _ = definition(part(resources + motor, "Propulsion"), {})
        self.assertEqual(legacy, tank)
        with self.assertRaises(Unsupported):
            definition(part(motor.replace("Oxidizer", "IntakeAir"), "Engine"), {})

    def test_invalid_atmosphere_curve_keys(self):
        for key in ("0 300", "-1 300", "nan 300", "2", "2 0", "2 300 1",
                    "2 300 inf 0", "2 300 1 2 3", "2 bad"):
            with self.subTest(key=key), self.assertRaises(ValueError):
                isp_ratings(part(f"atmosphereCurve {{ key = 0 300\n key = {key} }}"))
        with self.assertRaisesRegex(ValueError, "missing vacuum"):
            isp_ratings(part("atmosphereCurve { key = 1 300 }"))

    def test_generators_and_solid_charges(self):
        generator, _, _ = definition(part("""
            MODULE {
                name = ModuleGenerator
                OUTPUT_RESOURCE { name = ElectricCharge
                    rate = 1.5 }
            }
        """, "Electrical"), {})
        self.assertEqual(generator["generator"], 1.5)

        booster, radial, _ = definition(part("""
            MODULE {
                name = ModuleEngines
                maxThrust = 12
                atmosphereCurve { key = 0 250 }
                PROPELLANT { name = SolidFuel }
            }
            RESOURCE { name = SolidFuel
                amount = 80 }
        """, "Engine"), {})
        self.assertTrue(radial)
        self.assertTrue(booster["solid"])
        self.assertEqual(booster["isp"], 250)
        self.assertEqual(booster["isp_curve"], [[0, 250]])
        self.assertNotIn("isp_sea_level", booster)
        self.assertEqual(booster["fuel"], 600)
        self.assertEqual(booster["profile"]["shape"], "booster")

    def test_editor_tabs_follow_source_even_when_profiles_match(self):
        rail = "attachRules = 0,1,0,0,1\nMODULE { name = ModuleAnchoredDecoupler }"
        for category, expected, body in (
            ("Structural", "structural", rail),
            ("Coupling", "coupling", rail),
            ("Structural", "structural", ""),
            ("Aero", "aerodynamics", ""),
        ):
            with self.subTest(category=category, body=body):
                fields, _, _ = definition(part(body, category), {})
                self.assertEqual(fields["category"], expected)

    def test_excluded_categories_do_not_import_auxiliary_batteries(self):
        for category in ("Science", "Cargo", "Robotics", "none", "Ground"):
            with self.assertRaises(Unsupported):
                definition(part(PROBE, category), {})
        with self.assertRaises(Unsupported):
            definition(part(PROBE + "MODULE { name = ModuleResourceHarvester }", "Utility"), {})


class WallProfileTests(unittest.TestCase):
    def shell(self, rings, offset=0):
        # A translated mesh with stack axis +Y, measured from its top node.
        model = Model()
        for depth, radius in rings:
            start = len(model.vertices)
            for i in range(24):
                angle = tau * i / 24
                p = (4 + radius * cos(angle) + offset * depth, 3 - depth, 6 + radius * sin(angle))
                model.vertices.append((p, (0, 1, 0), (0, 0), 0))
                if start:
                    a, b = start + i, start + (i + 1) % 24
                    model.indices.extend((a - 24, a, b, a - 24, b, b - 24))
        model.finish(part(PROBE), False, 1)
        return model

    def test_taper_uses_node_frame_and_keeps_overall_width(self):
        node = part(PROBE)
        fields, radial, _ = definition(node, {})
        model = self.shell([(0, 0.25), (2, 1)])
        with TemporaryDirectory() as temporary:
            output = Path(temporary)
            (output / "models").mkdir()
            bake_model(None, None, node, fields, radial, output, lambda *a, **kw: model)
        result, = tomllib.loads(record(fields))["parts"]
        self.assertEqual(result["width"], 2)
        top, bottom = result["wall_profile"]
        self.assertEqual([top[0], bottom[0]], [0, result["height"]])
        self.assertAlmostEqual(top[1], 0.25, places=3)
        self.assertAlmostEqual(bottom[1], 1, places=3)

    def test_hemisphere_and_sphere_follow_curvature(self):
        for extent in (pi / 2, pi):
            angles = (extent * i / 128 for i in range(129))
            model = self.shell([(1 - cos(a), sin(a)) for a in angles])
            knots = model.wall_profile(model.height, model.width)
            self.assertTrue(all(a[0] < b[0] for a, b in zip(knots, knots[1:])))
            self.assertTrue(all(0 <= r <= model.width / 2 for _, r in knots))
            for i in range(101):
                depth = model.height * i / 100
                (a, r), (b, s) = next((a, b) for a, b in zip(knots, knots[1:])
                                      if a[0] <= depth <= b[0])
                actual = r + (s - r) * (depth - a) / (b - a)
                self.assertAlmostEqual(actual, sqrt(depth * (2 - depth)), delta=0.01)

    def test_nozzle_does_not_change_cylindrical_booster_body(self):
        model = self.shell([(0, 1), (2, 1), (2.2, 0.4), (2.5, 0.75)])
        self.assertIsNone(model.wall_profile(model.height, model.width, booster=True))
        wide_bell = self.shell([(0, 0.8), (2, 0.8), (2.2, 0.4), (2.5, 1)])
        profile = wide_bell.wall_profile(wide_bell.height, wide_bell.width, booster=True)
        self.assertEqual(profile, [(0, 0.8), (2.5, 0.8)])

    def test_cylinder_and_off_axis_cone_use_envelope(self):
        cylinder = self.shell([(0, 0.8), (0.1, 1), (1.9, 1), (2, 0.8)])
        tilted = self.shell([(0, 0.25), (2, 1)], offset=0.5)
        for model in (cylinder, tilted):
            self.assertIsNone(model.wall_profile(model.height, model.width))


class SampleModel:
    span, height, depth, width = 0.5, 0.2, 1.5, 1.5

    def __init__(self, data=b"fixture"):
        self.data = data

    def wall_profile(self, height, width, *, booster=False):
        return None

    def write(self, destination):
        destination.write_bytes(self.data)


class ThumbnailTests(unittest.TestCase):
    def setUp(self):
        temporary = TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.game = Path(temporary.name) / "GameData"
        self.output = Path(temporary.name) / "private"
        (self.game / "Squad/Parts").mkdir(parents=True)
        parts = self.game / "SquadExpansion/Test/Parts"
        self.icons = parts / "@thumbs"
        self.icons.mkdir(parents=True)
        self.cfg = parts / "Beam/part.cfg"
        self.cfg.parent.mkdir()

    def convert(self, modules=""):
        self.cfg.write_text("PART { name = test_beam\n category = Structural\n mass = 0.5\n"
                            + modules + " }")
        result, = run(self.game, self.output, lambda *a, **kw: SampleModel())
        self.assertEqual(result["status"], "imported")
        fields, = tomllib.loads((self.output / "parts.toml").read_text())["parts"]
        return result, fields

    def test_base_variant_top_down_alpha_and_framing(self):
        modules = """MODULE {
            name = ModulePartVariants
            baseVariant = Long
            VARIANT { name = Short }
            VARIANT { name = Long }
        }"""
        Image.new("RGBA", (16, 16), "green").save(self.icons / "test.beam_icon0.png")
        source = Image.new("RGBA", (256, 256))
        source.paste((255, 0, 0, 128), (50, 20, 90, 60))
        source.paste((0, 0, 255, 255), (50, 60, 90, 100))
        source.save(self.icons / "test.beam_icon1.png")
        result, fields = self.convert(modules)
        self.assertEqual(result["thumbnail"], "SquadExpansion/Test/Parts/@thumbs/test.beam_icon1.png")
        self.assertRegex(fields["thumbnail"], r"^models/[0-9a-f]{16}\.thumb$")
        pixels = (self.output / fields["thumbnail"]).read_bytes()
        self.assertEqual(len(pixels), 128 * 128 * 4)
        icon = Image.frombytes("RGBA", (128, 128), pixels)
        self.assertEqual(icon.getbbox(), (34, 4, 94, 124))
        self.assertEqual(icon.getpixel((64, 32)), (255, 0, 0, 128))
        self.assertEqual(icon.getpixel((64, 96)), (0, 0, 255, 255))
        # An older base name should select variant zero, as it does for meshes.
        _, updated = self.convert(modules.replace("baseVariant = Long", "baseVariant = Old"))
        self.assertNotEqual(fields["thumbnail"], updated["thumbnail"])
        self.assertEqual((self.output / fields["thumbnail"]).read_bytes(), pixels)

    def test_nested_thumbnails_and_missing_or_invalid_cache(self):
        nested = self.cfg.parent / "@thumbs/test.beam_icon.png"
        nested.parent.mkdir()
        for case in ("missing", "corrupt", "empty", "external"):
            with self.subTest(case=case):
                if case == "corrupt":
                    nested.write_bytes(b"invalid PNG")
                elif case == "empty":
                    Image.new("RGBA", (8, 8)).save(nested)
                elif case == "external":
                    nested.unlink()
                    outside = self.game.parent / "outside.png"
                    Image.new("RGBA", (8, 8), "blue").save(outside)
                    nested.symlink_to(outside)
                result, fields = self.convert()
                self.assertNotIn("thumbnail", fields)
                self.assertIsNone(result["thumbnail"])
                self.assertIn("thumbnail skipped", result["notes"][-1])
        nested.unlink()
        Image.new("RGBA", (8, 8), "blue").save(nested)
        result, fields = self.convert()
        self.assertEqual(result["thumbnail"], "SquadExpansion/Test/Parts/Beam/@thumbs/test.beam_icon.png")
        self.assertTrue((self.output / fields["thumbnail"]).is_file())


class ConversionTests(unittest.TestCase):
    def test_radial_hardware_uses_separate_span_and_depth(self):
        def read_model(game, cfg, node, radial):
            self.assertTrue(radial)
            return SampleModel(node.get("category").encode())

        with TemporaryDirectory() as temporary:
            output = Path(temporary)
            (output / "models").mkdir()
            solid = """MODULE {
                    name = ModuleEngines
                    maxThrust = 5
                    PROPELLANT { name = SolidFuel }
                    atmosphereCurve { key = 0 250 }
                }
                RESOURCE { name = SolidFuel
                    amount = 3 }"""
            for shape, category, tab, body in (
                ("rail", "Coupling", "coupling", """attachRules = 0,1,0,0,1
                    MODULE { name = ModuleAnchoredDecoupler }"""),
                ("jet", "Control", "control", """MODULE {
                    name = ModuleRCSFX
                    thrusterPower = 2
                    PROPELLANT { name = LiquidFuel }
                    PROPELLANT { name = Oxidizer }
                    atmosphereCurve { key = 0 250 }
                }"""),
                ("booster", "Propulsion", "engines", solid),
                ("booster", "Utility", "utility", solid),
            ):
                with self.subTest(shape=shape, category=category):
                    node = part(body, category)
                    fields, radial, _ = definition(node, {})
                    self.assertEqual(fields["profile"]["shape"], shape)
                    self.assertEqual(fields["category"], tab)
                    bake_model(None, None, node, fields, radial, output, read_model)
                    self.assertEqual(fields["width"], 0.5)
                    self.assertEqual(fields["mount_depth"], 1.5)

    def test_local_scan_stable_codes_and_external_models(self):
        def read_model(game, cfg, part, radial):
            self.assertTrue(radial)
            return SampleModel()

        with TemporaryDirectory() as temporary:
            base = Path(temporary) / "KSP"
            game = base / "GameData"
            parts = game / "Squad/Parts"
            parts.mkdir(parents=True)
            (game / "Squad/Localization").mkdir()
            (game / "Squad/Localization/dictionary.cfg").write_text('#test = Unit "A" \\ \\')
            cfg = parts / "fixture.cfg"
            cfg.write_text("""PART {
                name = test-kit
                mass = 0.1
                title = #test
                category = Electrical
                attachRules = 0,1,0,0,1
                RESOURCE {
                    name = ElectricCharge
                    maxAmount = 14
                }
            }
            PART { category = Science }
            """)
            output = Path(temporary) / "private"
            results = run(base, output, read_model)
            self.assertEqual([r["status"] for r in results], ["imported", "skipped"])
            catalogue = output / "parts.toml"
            original = catalogue.read_bytes()
            self.assertIn("*", (output / ".gitignore").read_text().splitlines())
            item = tomllib.loads(original.decode())["parts"][0]
            self.assertEqual(item["category"], "electrical")
            self.assertEqual(item["title"], 'Unit "A" \\ \\')
            self.assertEqual(item["width"], 0.5)
            self.assertEqual(item["mount_depth"], 1.5)
            self.assertTrue(256 <= item["code"] <= 65535)
            self.assertEqual((output / item["model"]).read_bytes(), b"fixture")
            run(game, output, read_model)
            self.assertEqual(catalogue.read_bytes(), original)
            duplicate = game / "SquadExpansion/Test/Parts/same.cfg"
            duplicate.parent.mkdir(parents=True)
            duplicate.write_bytes(cfg.read_bytes())
            results = run(game, output, read_model)
            self.assertIn("conflicts", results[2]["reason"])
            self.assertEqual(results[2]["status"], "error")
            self.assertEqual(catalogue.read_bytes(), original)
            duplicate.write_text("PART { category = Science }")
            cfg.write_text("PART {")
            with self.assertRaisesRegex(ValueError, "no compatible"):
                run(game, output, read_model)
            self.assertEqual(catalogue.read_bytes(), original)
            with self.assertRaisesRegex(ValueError, "outside GameData"):
                run(game, parts, read_model)

    def test_failed_refresh_preserves_previous_import_and_success_reuses_assets(self):
        with TemporaryDirectory() as temporary:
            base = Path(temporary)
            game = base / "GameData"
            parts = game / "Squad/Parts"
            parts.mkdir(parents=True)
            (parts / "fixture.cfg").write_text(
                "PART { name = beam\n category = Structural\n mass = 0.5 }")
            output = base / "private"
            catalogue = output / "parts.toml"

            def snapshot():
                return {p.relative_to(output): p.read_bytes()
                        for p in output.rglob("*") if p.is_file()}

            def model_path():
                return output / tomllib.loads(catalogue.read_text())["parts"][0]["model"]

            run(game, output, lambda *a, **kw: SampleModel())
            original, first = snapshot(), model_path()
            broken = parts / "broken.cfg"
            broken.write_text("PART {")

            def updated(*args, **kwargs):
                return SampleModel(b"changed")

            results = run(game, output, updated)
            self.assertCountEqual([r["status"] for r in results], ["imported", "error"])
            self.assertEqual(snapshot(), original)
            broken.write_text("PART { category = Science }")
            run(game, output, updated)
            self.assertNotEqual(first, model_path())
            self.assertEqual(first.read_bytes(), b"fixture")
            self.assertEqual(model_path().read_bytes(), b"changed")
            refreshed = snapshot()
            run(game, output, updated)
            self.assertEqual(snapshot(), refreshed)

    def test_installation_and_symlinked_game_data_are_read_only(self):
        with TemporaryDirectory() as temporary:
            base = Path(temporary)
            install, game = base / "KSP", base / "external"
            install.mkdir()
            (game / "Squad/Parts").mkdir(parents=True)
            (install / "GameData").symlink_to(game, target_is_directory=True)
            for output in (install / "private", game / "private"):
                with self.assertRaisesRegex(ValueError, "outside GameData"):
                    run(install, output, None)
                self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
