# Import parts from a local KSP 1 installation

Run the converter from the Astral Explorers checkout with Python 3.11 or newer and Pillow. The converter reads your own installation and writes a private catalogue, meshes and textures to the ignored `target/ksp` directory. It never launches KSP, runs plugins or edits the installation. Keep the generated data and any KFR frame captures showing imported parts local. A KFR includes the displayed geometry and textures. The converter puts a Git ignore file in new output directories, including custom ones.

On macOS with the Steam library in its usual location, use the following commands. Replace `python3.14` with the interpreter that has Pillow installed.

```sh
KSP="$HOME/Library/Application Support/Steam/steamapps/common/Kerbal Space Program"
python3.14 -B tools/import_ksp.py "$KSP"
cargo build --locked --release
ASTRAL_KSP_PARTS="$PWD/target/ksp/parts.toml" target/release/astral-explorers
```

If you need Pillow, create an isolated environment with `python3 -m venv target/import-env`, then run `target/import-env/bin/python -m pip install Pillow==12.1.0`. Use `target/import-env/bin/python` for the converter. Build the game once. The same executable loads the stock catalogue when `ASTRAL_KSP_PARTS` is unset. Switching files, editing a definition or repeating the conversion only requires a relaunch.

You can also pass the `GameData` directory directly. Use `--output DIRECTORY` to select an empty private directory outside KSP or refresh a previous import. The converter checks the resolved destination even when `GameData` is a symlink. Keep `parts.toml` and the adjacent `models` directory together. If you move them, point `ASTRAL_KSP_PARTS` at the new `parts.toml` and relaunch the game. Re-run the converter after changing the installation or cleaning `target`. The part codes derive from the original internal names, so adding an expansion does not renumber the base catalogue. Load designs with the same parts installed.

## Check the result

`report.json` lists the source configurations, internal part names, simplified features and reasons for skips from the last successful run. Unsupported parts count as skips. A conversion error or an empty import gives a nonzero exit code and prints details to stderr. The previous catalogue, report and assets stay in place, even when only one part fails. Fix the reported issue and rerun the same command.

Each successful import reuses unchanged files and gives changed meshes and textures new filenames before replacing the catalogue. Older files stay available for running sessions. For a clean set of files, choose a fresh output directory.

For assembly thumbnails the converter checks each part's `@thumbs` folders up to the containing `Parts` directory. It selects the base variant, crops transparent margins and centres the image in a 128 × 128 RGBA8 `.thumb` file next to the mesh. The `thumbnail` entry in `report.json` identifies the source PNG. Missing or unreadable artwork leaves that entry null and adds a note. The local test installation provided artwork for 206 of 218 parts.

The assembly bay loads each image on first use. For the other 12 parts it renders a lit, angled preview from the converted mesh and diffuse maps. It also uses this preview if the local thumbnail file is missing. The catalogue, staging list and drag cursor share the cached image. Native Astral parts keep their original drawings.

The converter preserves each part’s KSP editor category. For example, the Vernor goes in **Command and Control** and the Launch Escape System goes in **Utility**. Older `Propulsion` entries go in **Fuel Tanks** or **Engines** according to their function. Re-run the converter and relaunch to pick up these categories on an existing installation. The VAB hides empty tabs.

The local KSP 1.12.x test installation yielded 156 base parts and 62 expansion parts from 489 part records, with 271 exclusions and no errors. Different versions or expansion sets can change the totals. The converter reads DDS, PNG and TGA textures, including assets with obsolete MBM references that now ship as DDS. Native MBM files are unsupported. Run `python3.14 -B -m unittest discover -s tools` for synthetic configuration and model checks without KSP.

To check the installed catalogue, run the following command on macOS. It assembles and saves a design for every imported part, steps the flight simulation, checks recording compatibility, decodes every mesh and texture reference and checks the framing and transparency of the thumbnails.

```sh
ASTRAL_KSP_PARTS="$PWD/target/ksp/parts.toml" cargo test --locked installed_ -- --ignored --nocapture
```

## Joint strength

Connections between two imported parts use four times the native fitting and wall yield strengths. A connection to a native part keeps the native rating. This applies to stack nodes, radial mounts and welds. Stiffness, allowable travel and damage accumulation follow the same rules for both catalogues.

For a straight stack, multiply the smaller part radius in metres by 2.4 MN/m to get the axial fitting yield force. A 3.75 m joint can carry 4.5 MN, giving a 4 MN motor 12.5% headroom even before accounting for the motor's own acceleration. This is a gameplay estimate. The converter does not use KSP's `breakingForce` or `breakingTorque`.

Press **U** in assembly to check full vacuum thrust. A narrow tank or a long lever arm can still overload a joint. In flight, press **3** to see the loads at the current pressure and throttle.

Existing craft designs pick up the new strengths on relaunch. [Recorded flights](../../benchmarks/mission/FORMAT.md) involving imported parts require model 2, including flights with an imported rendezvous target.

## What carries over

- The converter scans `Squad/Parts` and each installed `SquadExpansion/*/Parts` tree. It reads the original ConfigNodes and localization files. Mods, ModuleManager patches, hidden parts and deprecated directories are outside this scan.
- Crewed command capsules, cabins and probe cores retain seat counts or electric idle draw. Batteries retain initial charge and capacity. Generators, solar panels and alternators supply EC/s. Reaction wheels use the lower pitch/yaw rating on both transverse axes and the original roll rating, converted from kN·m to N·m.
- Rocket engines retain every `atmosphereCurve` key in `isp_curve`, sorted by pressure in atmospheres. Each key holds pressure and specific impulse in seconds, followed by incoming and outgoing slopes when supplied. Flight samples the curve at local pressure. The VAB estimates Δv at sea level or in vacuum. Re-run the converter to refresh older catalogues. At a fixed throttle and fuel flow, thrust scales with specific impulse relative to the vacuum rating. The game uses a 45:55 liquid fuel and oxidizer mixture. Stock liquid resources contribute 5 kg/unit each and solid charges contribute 7.5 kg/unit. Dual-mode engines use their compatible rocket mode. Integrated boosters and solid motors use side mounts. The liquid bipropellant RCS nozzle uses the wall jet controls.
- Parachutes retain their pressure threshold and deployment altitude. Effective drag area in m² is estimated from the fully deployed drag parameter times the pack mass in kg divided by 100. Crash energy is estimated from dry mass and crash speed.
- Static `.mu` geometry uses the base appearance, child transforms, UVs and shared 512 × 512 diffuse textures. Solar arrays with deployment clips use their extended pose. The game supplies canopy motion and effects. KSP-specific shaders, interiors, variant switching, normal maps and general-purpose animations are omitted.
- For rotationally symmetric stack modules, tanks and boosters, the converter samples the mesh at multiple heights. It records the median outer radius around the axis as a series of `[depth, radius]` pairs in metres, with depth measured down from the top node. Ordinary cylinders and strongly asymmetric parts retain their original bounds.
- Collision envelopes use measured mesh bounds with a 5.1 cm minimum thickness. Radial meshes retain separate width and depth measurements. Nearby top and bottom sockets set the axial spacing. Structural parts, nose cones, tanks and decouplers use the game's stack and wall attachment rules. Additional sockets, dynamic engine plates, custom colliders and staged fairing geometry are outside this representation.
- Parts dedicated to science, mining, EVA, robotics, deployable cargo, aircraft controls, landing wheels, docking, communication or unsupported propellants are excluded. Secondary functions such as crew reports, antennas, gimbals, lifting surfaces and monopropellant storage on otherwise usable parts are omitted.
