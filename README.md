# Astral Explorers

**Explore eight planets and fourteen moons.** Build a vehicle in a 3D hangar and fly from Earth or start in orbit around any planet or moon. The desktop app uses Rust, AppKit and Metal on macOS, and SDL3 with Vulkan on Linux and Windows. An experimental [LAN flight](#fly-together-on-a-lan) lets two to four pilots bring their own ships.

## Explore the system

Run `cargo run --release --locked` from the checkout on macOS, Linux or Windows. Install the desktop build dependencies below first.

To host a flight without the desktop build dependencies, [build the headless server](#run-a-headless-server).

- **macOS:** Rust 1.95 and the Apple command-line development tools. To build a double-clickable application, run `make app` and open `target/Astral Explorers.app`. Metal is the default. To test Vulkan on Apple hardware, follow the [MoltenVK setup](native/vulkan/README.md#test-on-macos-with-moltenvk) and add `--features vulkan` to the Cargo command.
- **Linux:** Rust 1.95, C compiler, SDL3 (3.4.22 recommended for Vulkan), FreeType, libpng, Python 3, glslang and a Vulkan driver. On Debian 13 / Ubuntu with SDL3 packages:

  ```sh
  sudo apt install build-essential pkg-config libsdl3-dev libfreetype-dev libpng-dev python3 glslang-tools fonts-dejavu-core fonts-dejavu-mono mesa-vulkan-drivers
  cargo run --release --locked
  ```

  For NVIDIA use the installed vendor Vulkan driver instead of selecting Mesa's software driver. Older SDL3 packages can build the adapter, but Debian's tested 3.2.10 has a known Vulkan 4× resize validation defect. For qualification use [SDL 3.4.22 in an isolated prefix](native/vulkan/README.md#sdl-version-and-dependency-selection). The renderer explicitly selects Vulkan; no OpenGL or D3D fallback is used.

- **Windows (MSVC):** Install Rust 1.95, Visual Studio Build Tools with the C++ desktop workload, Python 3 and the Vulkan SDK (or a standalone `glslangValidator.exe`), and a Vulkan-capable display driver. In PowerShell, with [vcpkg](https://github.com/microsoft/vcpkg) set up:

  ```powershell
  vcpkg install 'sdl3[vulkan]:x64-windows' freetype:x64-windows libpng:x64-windows
  $env:ASTRAL_DEPS_ROOT = "C:\vcpkg\installed\x64-windows" # adjust to your installation
  $env:PATH = "$env:ASTRAL_DEPS_ROOT\bin;$env:PATH"
  cargo run --release --locked
  ```

  Use SDL 3.4.22 for Windows Vulkan qualification; check the actual installed SDK and loaded DLL rather than assuming classic vcpkg selects that release. See the [version guidance](native/vulkan/README.md#sdl-version-and-dependency-selection). For MinGW/MSYS2 use the Rust `x86_64-pc-windows-gnu` toolchain, the corresponding SDL3, FreeType and libpng packages and compiler in PATH, and set `ASTRAL_DEPS_ROOT` to the MinGW prefix (for example `C:\msys64\mingw64`). Windows GNU builds are cross-compiled in the port verification; the Windows desktop and MSVC build still need native execution checks.

Build overrides: `ASTRAL_PYTHON` and `ASTRAL_GLSLANG` select the Python and glslang executable; `ASTRAL_DEPS_ROOT` and optional `ASTRAL_DEPS_LIBDIR` select a nonstandard native SDK prefix/library directory. Leave them unset on ordinary Linux installs. A Linux or Windows release executable needs the platform shared libraries at runtime but does not invoke Python or the shader compiler.

The Vulkan renderer uses the same shader algorithms and frame packets as Metal. It compiles Vulkan SPIR-V from the shared shader sources at build time, supports offscreen `--capture` and `--replay-frame`, and defaults to 4x MSAA where supported (`ASTRAL_EXPLORERS_VULKAN_MSAA=1` requests one sample). Linux defaults to DejaVu Sans / DejaVu Sans Bold / DejaVu Sans Mono; Windows uses Segoe UI / Segoe UI Bold / Consolas. Override individual font paths with `ASTRAL_FONT_REGULAR`, `ASTRAL_FONT_BOLD` and `ASTRAL_FONT_MONO`. Saves use `$XDG_DATA_HOME/astral-explorers` (or `~/.local/share/astral-explorers`) on Linux, `%LOCALAPPDATA%\Astral Explorers` on Windows, and the existing Application Support folder on macOS.

See [the Vulkan host notes](native/vulkan/README.md) for shader bindings, test commands and remaining qualification gaps.

The game opens on the main menu. Choose **New World**, accept the suggested name or type one, then choose **Create World**. **Load World** opens a saved fleet. The default world is **Home**. To [join or host a LAN game](#fly-together-on-a-lan), choose **Multiplayer** on the main menu. Use the arrow keys and **Enter** or click a menu item. **Settings** controls the graphics and interface scale.

For a quick look without creating a world, choose **Scenarios → Start in Orbit → Choose World**. Select a planet or moon. **Esc → Back to Scenarios** ends the exercise. From inside a solo world, go to the space center and choose **Esc → Main Menu → Scenarios**.

To launch into the current fleet, open the **VAB**, select **Load → Examples → Mercury RCS**, then choose **Debug → Choose orbit**. Pick a destination to start in a circular orbit with the pilot off. The first stage fires immediately, so check the staging list if you bring your own vehicle. Inside **Debug**, **I** deploys to 180 km above Earth and **Shift+I** opens the destination list.

Press **M** for the map and choose **System** to see the planets around the Sun. Use **[** and **]** to visit each world in orbital order, or right-click a world and choose **Focus View**. **Show Moons** zooms out to include a planet’s satellites. Click **Reset** to return to your craft.

| World | Moons in the game | What to look for |
|---|---|---|
| Mercury | — | Impact basins and gray lava plains |
| Venus | — | Volcanic mesas in dense golden haze and retrograde rotation |
| Earth | Moon | Equatorial launch site, oceans and a cratered lunar landing site |
| Mars | Phobos, Deimos | Red dunes, polar caps and two small irregular moons |
| Vesta and Ceres | — | Two landable main-belt destinations |
| Jupiter | Io, Europa, Ganymede, Callisto | Cloud belts, an oval storm and four contrasting moons |
| Saturn | Enceladus, Titan, Iapetus | Pale cloud bands, icy flats and Titan’s dark seas |
| Uranus | Miranda, Titania | Cyan bands and nearly polar satellite orbits |
| Neptune | Triton | Blue jets and a retrograde moon |
| Pluto | Charon | Ice shelves and a large, close companion |

Earth and Titan have liquid surfaces. Mercury, the main-belt bodies, Pluto and all moons except Titan use vacuum. The Sun and the four giant planets have no solid surface. Descending through 8 atm on Jupiter or Saturn, 6 atm on Uranus, 7 atm on Neptune or 0.12 atm near the Sun destroys the vehicle. The forecast ends at the same pressure limit. These are game cutoffs.

## Space center and persistent world

At the space center, press **Esc** or click **Menu** for the same pause menu you use in flight. Choose **Resume** or press **Esc** again to close it. Choose **Main Menu** to go to the title screen. You can switch worlds without losing your place. The fleet, elapsed time and manual flight save belong to each world. The two workbenches and the craft library are shared across worlds.

The space center sits on Earth's rotating surface. Drag over open ground or right-drag to orbit the view, scroll to zoom and press **C** to recenter. Nearby spacecraft and released stages appear at their flight positions.

The VAB, tracking station, dishes, launch tower and storage tanks are solid. Craft and debris can strike the walls or come to rest on roofs. Impacts can damage your vehicle. Buildings stay intact, and small trim and diagonal tower braces are decorative. A wide design that would overlap a structure starts on a clear clamp farther along the apron.

Click a building or its label. Select **VAB** (**V**) to edit a rocket, **Plane Hangar** (**H**) to assemble horizontally, **Launch Pad** (**L**) to send the current design to the pad, or **Tracking Station** (**T**) to manage the fleet. In either hangar, **Space Center** or **Esc** returns to the campus with your edits intact. **Esc** first closes a dialog or cancels an active edit or selection. Save your design separately if you want it on the workbench after restarting.

**Esc → Return to Space Center** saves the solo world, including other craft, released stages, terrain changes and elapsed time. The next launch joins that world. The whole fleet advances while you fly or run the tracking station clock. Time stops at the center and in the VAB. Return to the center before quitting to keep the current flight. Board any astronaut and let an impact finish before returning. Rendezvous, sea drop, meteor watch, asteroid flyby and the rover track are separate practice runs.

**Scenarios** offers Rover Track, Sea Drop, Meteor Watch, Start in Orbit, Asteroid Flyby, Rendezvous, Docking, Station Docking, Moon landing, Moon impact and Saturn V impact. Each flight comes with a suitable craft. Where available, select **Load craft** and choose from **Examples** or **Saved**. **Use workbench** copies the design from the most recently used assembly room. Neither room loses its edits.

Choose **Scenarios → Moon landing → Start Flight** to fly Eagle over the [surveyed lunar site](content/terrain/landing.md). You start paused, 120 m up with the engine ready. Press **P**, click **UP** below SAS to level the cabin, then press **G** to lower the legs. For keyboard flight, hold **W** for about 1.9 seconds instead of clicking **UP**.

Press **Z** for full thrust as the altimeter passes **58 m**. Watch the vertical speed above the digits. Press **X** when the descent slows to **−1 m/s**, or immediately on contact if you touch down sooner. Aim for an upright **LANDED** with all four legs intact. **Esc → Restart Scenario** returns to the opening pause or, after loading a practice save, to that saved instant.

Choose **Scenarios → Moon impact** to inspect an 8 km/s collision. Click, tap or press **1** for **Vertical** (8 m clear of the slope) or **2** for **Angled** (4.8 m clear). Vertical means perpendicular to the hillside. The instruments measure tilt and lateral speed relative to the Moon’s radius, so both can be nonzero. Each approach opens paused at 1× and has its own save.

Press **7** or tap **Step 1 Tick** for the first contact. Press **8** to hide or show the flashes while paused. Drag to orbit, pinch or scroll to zoom, then press **P** to play or pause. **Auto** follows the first breakup and stays with the rotating site as fragments travel away. **V** follows the capsule and **C** resets the view. [Previews and capture commands](benchmarks/encounters/lunar/practice/README.md)

Choose **Scenarios → Saturn V impact** to drop one stock lunar launcher onto another. Click or tap **500 m/s** (**1**) or **250 m/s** (**2**), or use the arrow keys and **Enter**. The flight opens paused with the noses one metre apart. Drag to look around, pinch or scroll to zoom, then press **P** or tap **Resume**. Contact occurs on the first tick. **Auto** keeps the deck in view through breakup. Press **V** to follow the pilot or **C** to reset to the deck. Each speed has a separate save.

In a practice flight, choose **Esc → Restart Scenario** to retry from the starting conditions. After loading a flight, **Revert to Start** returns to the saved instant. Each practice activity has its own save, separate from every solo world.

At the space center, press **M** for [optional solo missions](benchmarks/mission/FLIGHT.md#optional-solo-missions). Try the runway climb with the Wren Trainer. Return to the space center while airborne at least 100 m above the ground to record the result. Missions and EVA field surveys are independent.

This build starts fresh worlds and manual flights in separate folders. Earlier saves remain on disk for the build that created them. The solo world and manual flight saves store fleet snapshots. Loading resumes at the saved instant. Save directories are specific to the format and simulation model. [Current save locations and checkpoint details](benchmarks/mission/FLIGHT.md)

- **Revert to Launch** retries from this launch. On a resumed or loaded flight, **Revert to Start** returns to the point where you took control or loaded the save.
- **Revert to VAB** discards the current flight's changes, including any new launch. The previous world and your design stay available.
- **Reset World**, beside **Save Flight** and **Load Flight**, asks for confirmation before clearing the solo world. Saved designs and the manual flight save survive a reset. Loading a manual save replaces the whole fleet when you next return to the center.

In the **Tracking Station**, click a row or map icon to follow an object and see its trajectory. Drag or use the arrow keys to orbit. Scroll or use **+** and **−** to zoom. Double-click a world to focus it, use **[** and **]** to cycle worlds, or press **C** to return to Earth. **Pilot** resumes the selected ship. **Delete** removes an object after confirmation.

**Craft** and **Debris** filter both the list and map, including paths and labels. Debris starts hidden. Choose **All**, **Landed** (including the pad), **In space** (outside the atmosphere) or **Active** (flying in atmosphere). Wrecks follow the same filters. You can delete a wreck, but you cannot pilot it.

With a ship on record, the solo clock starts paused. Click a rate to start at that speed, or press **P** for 1×. Use **.** and **,** to speed up and slow down. Press **P** again to pause. Starting the clock releases flight controls and advances the whole fleet, including hidden objects. Hover over a dimmed rate to see the limit. Pausing, leaving the station or taking control saves the new world time.

**Debris Cleanup** works across all bodies, including hidden rows. Set how many pieces to keep, choose a removal order and confirm the cull. **Smallest** removes assemblies with the fewest parts first, breaking ties by oldest release. **Oldest** removes the earliest releases first, breaking ties by fewest parts. Filtering alone leaves the physics unchanged.

## Try the guided lunar flight

In the VAB, choose **Load → Examples → Saturn V** to load the full-scale Saturn V lunar stack. Its S-IC, S-II and S-IVB stages carry five F-1s, five J-2s and a single J-2, respectively. **Launch** or **Enter** takes it to the pad. Leave **Pilot** on and press **Space**. The four fairing panels protecting Eagle release with the S-IC. The pilot climbs to a 185 km parking orbit, waits for the Moon, fires the upper stage again and releases Eagle for direct descent. Its four legs open automatically near the surface. Press **M** to watch the transfer. Select a high time warp on the long coast and raise it again after the lunar correction. The clock shows the effective rate, which drops automatically for burns and landing. The trip takes a little over five simulated days. Choose **Menu → Return to Space Center** to keep the lander in the world. [Saturn lunar stack](design/hardware.md#saturn-lunar-stack)

Moving atmospheric flight uses physics warp, with **1×, 2×, 4×, 8× and 16×**. Time warp offers **1×, 5×, 10×, 50×, 100×, 1,000×, 10,000×, 100,000× and 1,000,000×** on eligible coasts and while parked. Press **.** to step up or click **1M** on the flight or map clock for the top rate. While everyone is on the launch clamps, use the **Tracking Station** clock to advance time.

Hold **Option** on macOS or **Alt** on Linux or Windows while pressing **.** to increase physics warp in space, including during a burn. **,** decreases the selected mode. Time warp runs at **1×** during thrust, manual steering or powered rover travel, and ends on atmosphere entry. Active attitude control and altitude can also limit time warp. Physics warp stays available down to the surface and continues through touchdown, crashes and vehicle contact.

If manual physics warp consistently takes longer than 1/60 second per tick, the game selects the highest rate it estimates it can sustain. **Warp reduced / Physics load** appears below the clock. One or two slow ticks won't lower the rate. You can select a higher rate again when the scene settles. In LAN flight the host measures physics load and applies any reduction to everyone.

While two pieces of debris settle against each other on a surface, **Debris contact** caps time warp at 10×. The first collision stops time warp. Repeated knocks between the same two fragments let your selection resume on the next tick if they close at less than 1 m/s and every ship is more than 10 km away.

If warp stops, look below the clock in flight or on the map. The reason stays there for four seconds of active play or until you select another rate. **Vehicle contact** means two bodies touched. **Encounter limit** means the simulation reached the end of the interval it could check safely. Hover over a rate to see whether you can select it now.

In flight, time warp slows as the craft descends through the minimum altitudes below. Altitudes are measured from the current primary body's reference radius. On Earth the 150 km atmosphere boundary sets the lower warp bands. Other worlds have their own limits. High terrain adds a local guard. Below 1 km over the surface, a flying craft returns to 1× time warp. [World catalog](src/system.rs)

| Time warp | Earth minimum | Moon minimum |
|---|---:|---:|
| 1× | Any | Any |
| 5× | 150 km | 5 km |
| 10× | 150 km | 5 km |
| 50× | 150 km | 10 km |
| 100× | 200 km | 25 km |
| 1,000× | 240 km | 50 km |
| 10,000× | 480 km | 100 km |
| 100,000× | 600 km | 200 km |
| 1,000,000× | 1,200 km | 400 km |

| Action | Controls |
|---|---|
| Build | Hover over a catalogue part for a rotating 3D preview; moving away restores its default view. Click a tile or a part on the vehicle to pick it up. A grey 3D ghost follows the pointer. Click a node or wall to attach, or clear space to park. Hold Ctrl on the second click to insert at an occupied joint. Escape cancels. |
| Find a part | Click **Find** above the parts grid in either hangar or press **Ctrl+F**. Enter any part of the full or short name, then press Enter. Choose a category to narrow the matches; **Find → Clear** restores all parts. |
| Placement | In Place mode, **R** cycles Auto, Axial and Radial. Use **Option+A** for Axial or **Option+R** for Radial, then release Option. On Linux and Windows use **Alt**. With a part in hand, hold **Option/Alt** as you click for Free face. Click the yellow wheel at the bottom left or press X to cycle through 1×, 2×, 3×, 4×, 6× and 8× radial symmetry. Right-click or press Shift-X to go back. Click **Radial**/**Mirror** beneath the yellow wheel or press Tab to switch symmetry families. Mirror mode alternates 1× and a reflected pair. Click the smaller dial or press F to toggle 15° angle and 10 cm position snapping. |
| Links | **L** and **V** open with **Symmetry on**. Choose **Single copy** in the footer or hold **Option/Alt** for one edit. |
| Weld | **V** opens the seam preview. Toggle a marker or list row to change matching seams together. Enter applies, Esc cancels. |
| Rigid strut | Press **L**, then click a surface on each of two different parts. Click the **×** at the midpoint to remove a strut. |
| Inspect | Right-click a part or staging icon for settings. Drag the title bar to move the window. Drag empty space or right-drag to orbit the camera. Scroll to zoom. Shift-scroll moves up and down the stack in the bay. C or **Reset** restores the north-facing view with east on the right. |
| Edit | Click a staging icon to select, or pick up a part and press Escape to leave it selected. Up and Down shift a radial mount by 10 cm or move a part to an adjacent node. Q and E rotate a selection or preview by 15°. **Delete**, **Backspace** or **Remove** cuts the selected branch. Hold **Ctrl** to splice out one stack member and its mounts. Delete while carrying a part discards exactly what you picked up. Z and Y undo and redo. |
| Name, save and load a design | Click the title to edit it. Use **Save**, **Save As** and **Load** on the assembly toolbar. Before your first save, **Load** opens **Examples**. It then opens **Saved**. **Examples** has twenty editable vehicles, including the [Shrike ramjet and Peregrine scramjet](examples/fast-aircraft.md). Tab switches between **Examples** and **Saved**. Type the start of a name and use Backspace to refine it. Up/Down selects a craft, Shift-Up/Down moves a page, Left/Right jumps to the first/last design and Enter or a double-click on a row loads it. |
| [Astronaut](#fly-with-jedidiah-yakman) | Click **Cabin** beside the portrait to toggle the cabin view. Click **EVA** on the ground or in flight. **F** arms the personal parachute. **B** boards at the hatch. |
| Fly manually | Click **Pilot** above SAS to toggle the mission pilot. S pitches up and W pitches down. A/D yaw and Q/E roll about the vehicle axes. **Fine Steering 6** toggles one-eighth pitch and yaw on the keyboard and touch stick. Roll and throttle stay at full sensitivity. Steering cancels automatic pointing except in Stability, which holds your new attitude when you release the keys. |
| Stabilize | T toggles SAS rate damping. With SAS off, releasing the keys leaves the craft spinning until a torque slows it. Press **0** or click **DATA** at lower right to toggle the flight computer and detailed telemetry. The miniature and safety warnings work with DATA off. |
| Set thrust | Use Shift to raise throttle and Ctrl to lower it in flight or map view. I/K also adjust throttle in flights started without reaction thrusters or driven wheels. Drag the THR gauge, use Z for full thrust or X to cut thrust. |
| Translate | On craft built with reaction or shared motors, R arms RCS. Hold I/K to move toward the nose/tail, J/L left/right or U/O along the local +Z/−Z axis. Y changes priority. |
| [Drive a rover](#drive-on-rover-track) | With driven wheels and RCS off, hold I/K for forward/reverse and J/L to steer or pivot. Release the keys to brake. The HUD shows speed in cm/s. |
| Stage and land | Space activates the highest numbered stage. Press again to work down to stage 0. G extends or retracts landing legs and folding wheels. Free travel takes 2.4 seconds. Press again to reverse mid-stroke. |
| Flight camera | Press V or click the camera mode below the top-right toolbar. Right-drag or hold the arrow keys to orbit. Scroll or hold +/− to zoom. Press C to reset to Auto. |
| Part controls | Right-click a part on the pad or in external flight to use its controls and see live readings. Adjust an engine’s thrust or steering limits, set tank flow priority or fire a separator. Landing gear moves with its symmetry group. Scroll over the window to see more readings. |
| Part windows | Drag the title to move the window or pin it to compare parts. Click away to dismiss an unpinned window. Use × or Esc to close a window. Windows close when their parts separate from your craft. |
| Navigate | M toggles the orbital map. Right-drag or use the arrow keys to orbit. Scroll or hold +/− to zoom. Click **Reset** to restore the Self view. Comma and period decrease and increase warp. Option-period on macOS or Alt-period on Linux or Windows selects or increases physics warp. |
| Identify other craft | On the map, your ship has a gold arrow. Other rockets, planes and probes have white icons, with a line underneath when grounded. Hover for a name. Short leader lines point to the true positions of overlapping craft. Double-click the violet target to focus it. |
| Compare orbits in a solo world | Click another crewed ship or powered probe on the map. Its name and predicted coast appear in violet. Click a different ship to switch, or **Clear** under **Closest Approach** to stop comparing. For a timed pass, hover **Coast** or **After Burn** to see both positions at the same instant. Right-click a row to pin it. **No shared coast** means the two paths have no common stretch in vacuum. The comparison leaves steering and docking alone and clears on reload or a change of pilot. |
| Find the selected ship | Press **M** to return to Pilot. The violet card shows range, closing speed and sideways drift. Negative **Closing** means the ships are moving apart. **BRG** runs clockwise from north and **ELEV** measures the angle above or below the horizon. The docking sight takes priority while a port is active. |
| [Save and load a flight](benchmarks/mission/FLIGHT.md) | Open the flight menu with **Esc**, then click **Save Flight** or **Load Flight**. Wait for the generation number. After restarting the game, open the same world, launch any design and open that menu to load. **Esc** cancels a pending load. The assembly bay keeps its own design. |
| Help and recovery | Click ? or press / for controls. P pauses in solo play. Escape or **Menu** opens the flight menu. Choose **Revert to Launch**, **Revert to VAB** or **Return to Space Center** there. R also opens it in flights started without reaction thrusters or driven wheels. |
| Cloud quality | Choose **Menu → Clouds** in flight or on the map. **Balanced** is the default. **Fast** simplifies lighting, **High** resolves fine edges and shadows, and **Off** keeps the atmosphere clear. The choice lasts until you quit. |
| UI scale | Use **UI − / +** in the assembly footer or **UI Scale** in the flight menu. Choose 70% to 120% in steps of 10%. **Default** resets it to 100%. The game remembers the setting across launches. Captures start at 100% unless you set `ASTRAL_EXPLORERS_UI_SCALE`, for example `ASTRAL_EXPLORERS_UI_SCALE=80`. |
| Frame stats | Choose **Menu → Debug → Frame Stats** or press **F** on the Debug tab. The setting starts off and lasts until you quit. |

**Flight sound** follows actual engine and jet output, airspeed, density and contact. Rockets surge at ignition, settle into a deep, sustained roar and rumble briefly after cutoff. A turboprop sounds four blade beats per shaft revolution. They sharpen under load and soften as the propeller coasts. Jet exhaust fades before the compressor whine winds down. Both follow delivered thrust, including intake losses.

A small leak whistles through the puncture. A larger flow adds a lower, uneven rush. A light knock turns into a deeper crunch as impact energy rises. Metal rings over the thud, and loose pieces clatter after a break. Larger explosions have a longer, lower boom. Large impacts, fuel blasts and meteor strikes add a low rumble in air. Zooming out fades the sound. You hear your own engines, scrapes and impacts through the hull even in vacuum. Released stages and other vehicles need air at both the source and camera. The thinner end limits the volume. Pause, menus and the orbital map mute flight audio.

## Fly with Jedidiah Yakman

Jedidiah is a purple Yaktoron with three eyes, two antennae and four arms. His live portrait shows the suited pilot you see in the Aster and Friendship 7 windows and on EVA. The flexible antenna covers leave the sensory tips unshielded. Replace [the YEx flag](content/art/yex-flag.png) with a 2:1 PNG and restart to change the chest and pack patches.

- **Boarding**. Every crewed command module has a hatch. Capsules use forward hatches. Wren, Swift, Dove and ATR cabins have port-side doors. Select **Manual boarding** below **Launch** in the bay to start outside. Press **B** at the assigned module's hatch to board. Click **EVA** to step outside through the same hatch.
- **On foot**. Use **WASD** to trot on the lower arms and feet. Hold **Shift** while moving to gallop on all six limbs, or **Option** (**Alt**) to walk slowly.
- **Field survey**. Step off the pavement onto dry ground and stop. Press **L** or click **Log site A** to record your location, elevation and slope. Walk at least **15 m** on dry ground and stop at least 15 m from A to log B. Return to your hatch and press **B** or click **Board and file**. The pilot panel confirms the report. You can save mid-walk. Boarding with only one reading ends that attempt.
- **Jump** with **Space**. A running start carries you farther and higher. In midair, hold **Shift** for upward jet thrust or **Ctrl** for downward thrust. Use **WASD** with the jets to steer. Release to coast. Press **G** to catch a reachable surface.
- **Uncontrolled flight**. A conscious pilot waves all four arms and kicks during a fast unpowered descent in air or a rapid tumble in vacuum. The camera holds the horizon during a tumble. The pilot steadies when firing the pack or taking hold of the wing.
- **Launch pad ladder**. Hold **Ctrl** at the hatch to descend. At its foot, hold **Shift** without moving to start up. Use **W/S** or **Shift/Ctrl** on the ladder.
- **After landing**, EVA starts with a grip on the hatch rail. Move onto the hull with **WASD** or press **G** to let go. To return, approach the hull, press **G**, climb to the hatch and press **B**. On Lune you can also jump, boost up with **Shift** and press **G** to catch the rail.
- **Free climbing**. Tap **G** beside the hull, a building or a steep slope. **W/S** moves toward the head or feet, **A/D** traverses sideways. Keep moving to round an edge or climb underneath. Release movement to stay put. **C** centers the camera. **G** lets go.
- **Bail out** by clicking **EVA** in flight. Press **F** or click **Arm chute** while airborne. The pack waits for descent in sufficiently dense air at a safe speed. It opens in stages, reaching full size below 1,500 m above ground. Allow six seconds for inflation. The canopy collapses on landing.
- **Steer the paraglider** with **A/D** to turn and **W** to glide faster. Left and right follow the pilot even as you orbit the camera. The upper hands pull the brake lines, bending the wing’s trailing edge, and the lower arms counterbalance. The jetpack stays off under canopy.
- **Speed up a long glide** with **.** and slow down with **,** or click the warp strip under the pilot portrait. Physics warp runs up to 16× and returns to 1× on blackout or approach, at 20 m above terrain or four seconds of descent remaining, whichever comes first.
- **Flare for touchdown** by pressing and holding **S** when **Flare now** appears, usually about 5 m above the ground. Both hands pull down to slow your descent. Holding **S** early uses up the flare. Release it and let the suit regain its glide before pulling again.
- **Watch suit temperature and G load** beside the portrait. The suit has no heat shield. Its 380 K thermal limit is much lower than a capsule’s. Burnup and fatal impacts end pilot control. A blackout blocks all suit commands, including the ripcord. A chute armed beforehand still works. If you tried to arm it while unconscious, press **F** again after recovery.
- **PASTED** appears when the pilot dies on EVA. The screen gives the pilot’s name and cause of death. Press **Esc** or click **Flight menu** to choose what to do next.
- **Spacewalk**. Choose **Load → Examples → Mercury RCS**, then **Debug → Earth orbit** in the bay and click **EVA** while coasting. Use **WASD** and **Shift/Ctrl** to fly relative to the camera. **Space** matches hatch velocity. **G** catches the rail or nearby hull from any orientation at up to 4.5 m/s relative to the hull. Move from the rail to climb. **B** boards within 0.78 m at up to 2.5 m/s. Drag to look around and scroll to zoom.

Jedidiah wears an EVA pack with twin tanks and directional nozzles. The nozzles fire as you steer or match the hatch’s velocity. The suit flies as a separate 80 kg spacecraft. The occupied pod includes that mass. The jetpack provides 2 m/s² without a fuel limit. EVA uses 1× speed and switches control to the suit. Exiting in flight cuts guidance and sets throttle to zero. Lit solid boosters keep burning. Re-enable guidance or SAS after boarding as needed. Use **P** to pause or **Esc** to save and resume a walk.

Manual boarding starts off. Your choice applies to solo pad launches until you change it or quit. With manual boarding enabled, Jedidiah starts outside the first eligible command pod. **Revert to Launch** restores the original starting position. Orbit and sea tests start seated. Probe-only craft and bare rigs skip boarding. LAN and paired rendezvous flights keep their pilots seated. Only the launch pad provides an automatic access arm and ladder.

## Power a spacecraft

Load the MarCO example in the VAB and choose **Debug → Earth orbit**. The lower-right **BAT** readout starts at **172.8/172.8 kJ**. **NET** shows generation minus demand in watts or kilowatts. One EC represents one kilojoule, so 1 EC/s is 1 kW. Hover over part tiles in the bay to see their ratings. [MarCO probe walkthrough](examples/marco-probe.md)

- The **MarCO core** in **Pods** draws 12 W for command. Its built-in panel and the **Solar deck** from **Electrical** together produce 72.15 W in full sunlight at Earth's distance from the Sun. Coast into Earth's shadow to see the charge fall. If the bus runs flat, the probe loses control and can recover when power returns. Crewed pods retain direct command on an empty bus.
- Solar output follows an inverse-square law with distance from the Sun, assumes perfect tracking and drops to zero during eclipse. The Hubble-inspired **Solar wing** is rated for 2.5 kW at Earth's distance. The Perseverance-inspired **Power module** supplies 110 W continuously.
- **Hubble wheels** use electricity to turn the craft about all three axes. Power use follows the largest fraction of rated torque delivered on any axis. Attached hardware shares charge even across a closed fuel valve. Stored energy follows each battery through stage changes.

- **NSTAR unit** carries its own xenon and works in vacuum. Try the ion probe with **Debug → Earth orbit** and **Z**. Inspect the drive in orbit to see actual and rated power, thrust in millinewtons and xenon flow in milligrams per second. The blue beam shortens when the electrical bus limits thrust. [Ion probe](examples/ion-probe.md)

## Recover a capsule

In either hangar, open **Utility** or search for **parachute** to see all five packs. The **Cirrus parachute** mounts on top and the **Nimbus side chute** mounts on a wall. Both can open partway above 1 km and deploy fully below it.

Fit the **Single ringsail** from **Utility** above the **Friendship 7** capsule from **Pods**. The bay puts parachutes on the last staging row by default. Press **Space** when that row is next and look for **PARACHUTE ARMED**. The pack waits for descent, at least 0.65 atm of pressure and dynamic pressure at or below 12 kPa. Below about 3 km above the surface it takes six seconds to spread from packed to full diameter. An open canopy tears above 24 kPa, so allow time and altitude for a safe opening. Touchdown releases the canopy. After the capsule settles in water, the flight status reads **Afloat**. [Friendship 7 recovery walkthrough](examples/friendship.md)

Run `cargo run --locked -- --capture target/friendship-chute.png chute --craft examples/friendship.craft 8` to see **PARACHUTE 100% OPEN** eight seconds into a drop from 480 m. The test starts with the parachute armed. The trajectory preview holds the current opening fixed.

## Fire an impactor

Mount a **Kite** from **Utility** on a tank wall. Aim its red face toward the target. Use the staging list to choose when to fire. To try it in orbit, build a capsule and tank with one Kite, leave its icon in stage 0 and choose **Debug → Earth orbit**. **Space** fires it once. Watch the carrier drift and turn from recoil. Repeat with two opposite mounts on the same stage to cancel that motion.

The Kite itself leaves the ship. A bare 16 kg Kite moves at about 500 m/s relative to a heavy carrier. Extra payload on its outer node travels with it and reduces that speed. The released assembly keeps flying, can hit a target or the carrier and remains in the fleet. A stage dropped before its Kite fires carries the unfired part away.

## Aim a heat pulse

Place a **Lumen** from **Utility** on a tank and point the blue face at the target. It has its own stage by default. A capsule, a tank and one emitter are enough to try it. Choose **Debug → Earth orbit**, aim and press **Space**. The precharged unit fires once for one second. Time warp returns to 1× while the beam is active.

The beam reaches 500 m. The first exposed part absorbs the heat, including a part of your own craft. A ridge, passing stage, space center building or vehicle on launch clamps can shield the target. Excavating a passage can open the line of sight. Water alone does not block the beam. A waiting craft is protected until ignition. Once a motor is running, the craft can overheat even on the stand. Losing the mount or disabling the emitter ends the pulse. The game uses the same temperature and failure rules as reentry.

## Stage a burst charge

Mount a **Pyre** from **Utility** on the side of a tank. Try a capsule, an empty tank and one Pyre. Choose **Debug → Earth orbit**, then press **Space** to activate the charge in its default later row. From the pad, press **Space** once to launch and again to arm it. **BURST IN** appears under the warp controls and counts down for one second of flight time at 1×. Watch the damage readout after the burst. To arm it on orbit entry or pad ignition, move the charge to the first firing row in the staging rack before starting.

To release a timed payload, put the charge on the discarded side and assign it to the separator’s stage. The countdown follows the departing piece. Destroying a charged casing triggers it immediately, even before staging. Each unit fires once. Its spent casing stays in the simulation.

## Try the range equipment

In a disposable design, attach a **Pivot** robotic cannon from **Utility** to the side of an empty tank under a powered capsule. Before launch, right-click **Pivot** in either hangar to see **Mount travel**. Use **−** and **+** to change stages. Each row checks one direction from neutral, with the other axis fixed and the gear stowed. Hover over a row to mark the first contact. **Unresolved** gives the angle checked so far. A second attachment can lock both axes.

In the [mount clearance example](examples/mount-fit.craft), the second Pivot hits the PSLV rail at −47.63° of swivel on the pad. Select **Stage 00** to see the full ±180° of swivel and 90° of pitch after the rail drops. A combined turn and lift can have different limits.

Choose **Debug → Earth orbit**. Use the arrows below **FIRE B** to select **Swivel** or **Pitch**, then click the travel bar. Swivel turns through a full circle with forward at 50%. Pitch raises the barrel from parallel to the hull at 0% to straight outward at 100%. Try 65% swivel and 40% pitch. **STOP** brakes the selected axis. Both motors draw battery charge.

Aim into clear space and press **B** or click **FIRE B**. Every ready cannon fires one of its six spikes point-first at Mach 3 relative to the muzzle. In vacuum the game uses Earth's sea-level rating of about 1,021 m/s. **Jolt** has the same speed and a fixed forward barrel. Watch **ROUNDS** drop and the craft drift and turn from recoil. **HOLD** lasts 0.4 seconds between shots. **EMPTY** appears after the sixth. Each spike enters the fleet and uses the normal contact rules.

Watch the muzzle as you fire. Dense air keeps the jet narrow and leaves a brief trail of smoke. As pressure drops, the gas fans out. In vacuum the flash fades quickly and leaves no smoke.

For a separate run, replace the cannon with **Nova** from **Utility**. Nova starts its one-second countdown when its row activates. With the default staging, choose **Debug → Earth orbit**, then **Space** to arm it. From the pad, the first **Space** launches and the next arms it. Move Nova to the first firing row to arm it on orbital deployment or launch instead. Watch **BURST IN**, then the flash and the **VEHICLE DAMAGE** panel. Nova can damage, heat and push other craft, including an exposed ship in the next 80 m orbital slot. Intervening hulls and terrain provide cover. Ships on launch clamps stay protected until ignition. Nova can also destroy the test craft. Use **Menu → Revert to VAB** after either run.

Run `cargo run --locked -- --capture target/pivot.png range --turret 1.05` to see Pivot fire after aiming. Use `range 0.05` for Jolt. For Nova, try `range --air --charge 1.033 --camera free 0.30` for the flash and change the time to `1.35` for the rising fireball. Omit `--air` for orbit.

## Fly past an asteroid or watch a meteor strike

Choose **Scenarios → Asteroid Flyby → Start Flight** to start in orbit beside a tumbling asteroid and three smaller fragments. The largest is your navigation target. Use the paired view and short thruster pulses to move alongside it.

Choose **Scenarios → Meteor Watch → Start Flight** for three atmospheric entries over the spaceport. Use a liquid-powered craft to stay on the pad. The first stage activates at zero throttle. Solid motors still fire. The Auto camera follows the incoming rocks while your craft is grounded. Press **V** to return to your craft. A bright bow shock curves around fast craft and debris. As rocks lose mass, sparks and an expanding trail of vapor and dust join the glow. Watch the first trail split just before eight seconds. High air pressure breaks each incoming rock in two. Auto pulls back to follow the pair as their paths diverge. Each fragment keeps losing mass and can burn up entirely. Survivors strike separately, excavate larger craters on steep hits and can damage nearby hardware. The crater appears when the flash reaches full size. In air, a low wave of dust rolls out past the rising fireball. Look for glints on the dark, glassy floor, a raised lip of pale rubble and a band of scorched soil beyond the rim. Isolated craters around the space center stay dry. Craters that connect to a pool or reach beyond the island interior can fill with water below sea level. Revert to launch to replay the event with an intact landscape.

## Move a payload in flight

Choose **Load → Examples → [Inspection Arm](examples/inspection-arm.craft)** in the assembly bay and choose **Debug → Earth orbit**. The joint panel sits below the landing gear controls. Use the arrows to select **Elbow**, **Reach** or **Slew**, then click the travel bar to set a target. The amber mark is the target and the green dot tracks the mechanism. **STOP** brakes at the current pose.

Try **100%** on Reach, **100%** on Elbow and **12%** on Slew. The ram slides out one metre, the plate folds through a quarter turn and the camera swings around the mounting axis. The controls draw battery charge. A cross-brace or another part in the way can block motion. Select the opposite end to back away.

For your own designs, install a joint from **Utility** immediately below the stack you want it to move. The narrower end of the hinge assembly needs clearance on the side of its pin. Use the [capture scenario](tracker/51.md#inspection-arm-captures) to see the inspection arm in motion at any flight time.

Right-click a hinge, ram or turntable in the bay or hangar to see **Motor travel**. Use **−** and **+** to check each stage. The bar shows how far the joint can move from zero with the gear stowed and the other joints still. A missing payload or a brace across the joint can stop it at zero. **Tested** shows how far an uncertain check got.

In the [elbow example](examples/elbow-fit.craft), the Columbia CM reaches the Eagle cabin at 23.5% travel. The gold marker shows the first contact. The dashed line traces the cabin's collision shape at that height. You can still launch. To see the warning, run `cargo run --frozen -- --capture target/elbow.png bay --craft examples/elbow-fit.craft --configure 1`.

## Try a design in orbit

Choose **Load → Examples → Mercury RCS** in the bay to load the editable [Mercury RCS trainer](examples/rendezvous.craft). **Z** restores your previous design. Choose **Debug → Earth orbit** on an assembled craft to start prograde in a circular orbit 180 km above Earth. The first staging row fires, including solid boosters and separators. Liquid throttle starts closed, SAS damps rotation and fitted reaction jets are armed.

On Mercury RCS, hold **L** to translate right. The control requests up to 1 m/s², so **JET LIMIT** appears while propellant still flows. Release **L** to end the translation command. Press **M** for the trajectory. For a reproducible view, run `cargo run -- --capture target/mercury-rcs.png jets 1 --camera free 1.48`.

## Fly together on a LAN

Use the same build and stock part definitions on all computers on a trusted local network. If any ship uses [imported parts](#import-ksp-parts-locally), every pilot needs the same imported catalogue. Choose **Multiplayer** on the main menu. For an easy first meeting, keep the suggested **Mercury RCS** and choose **Orbit** on both computers. The ships start 80 m apart in formation. Press **V** to change camera and **5** to cycle the target for relative speed, steering and map forecasts.

To bring another vehicle, choose **Load craft**. Pick an example, a saved design or **Use workbench** to copy the current build. Your workbenches and solo fleet stay intact.

1. On the host computer, select **Host**. Check that the suggested IPv4 address belongs to the shared network. An untouched suggestion refreshes when you reopen this panel. Use **Clear** to type a different address, or **Auto** to return to automatic detection. Choose **Earth Pad** or **Orbit** for your ship and press **Enter**.
2. Share the address shown on the flight pause menu (**Esc**). Each other pilot opens **Multiplayer → Join**, types that address (or uses Ctrl+V to paste the complete IPv4 address on Linux or Windows), chooses a start for their own design and presses **Enter**. Allow local network access if macOS asks. The host listens on TCP port **47655**. Use **127.0.0.1** only for separate instances on the same computer.
3. The host is **P1**. Each guest flies a separate vehicle. From the pad, launch with **Space** when ready. Orbit starts at 180 km with the first staging row already fired. Use **M** for your private map. All ships and released stages share one clock and can collide.

| Control | Shared clock |
|---|---|
| **Period** or **Option-period** | Request the next rate, or agree to the proposal on screen. Option-period requests physics warp in space. |
| **Clock strip** or **warp to maneuver** | Propose a specific rate or arrival time. The request shows who still needs to agree. The clock speeds up only after every pilot currently flying agrees. |
| **Comma** | Decline or cancel a request and step down without a vote. Any pilot can do this. |
| **P** | Return to 1×. At a maneuver stop, **P** or **Space** resumes flight for everyone. |

The slowest ship’s physical limit applies to everyone. Only a moving flight in the atmosphere requires physics warp. A ship on the pad or at rest on the surface lets the fleet use time warp when another ship is in space. Launch, joining and leaving reset the clock to 1×. A vote appears in flight, on the map and in the flight menu. Opening the menu releases your held controls while the simulation continues.

**Return to Space Center** releases your controls and keeps the connection open. The shared clock keeps running. When nobody is in flight, P1 can change warp in the tracking station. When P1 leaves the station the clock returns to 1×. Use the pad or choose **Launch** or **Debug → Earth orbit** in the VAB to add a ship in the same session. Use tracking to fly an earlier ship or delete one you own. Each station keeps one ship for reconnection. Only P1 can delete or cull shared debris. The four-player limit counts stations, independently of the number of ships.

**Leave flight** disconnects a guest and returns to the main menu. At the space center, **Esc → Main Menu** keeps you connected until you choose **Disconnect** and confirm. The host keeps your ship in the world with its controls neutralized. Rejoin the same address in the same app to reclaim it. The app remembers tickets for the eight most recently attempted host addresses until it closes. **Previous Address** and **Next Address** in Join cycle through those addresses. Only **Join** attempts a connection. **End hosted flight** closes the session for everyone. Flight saves are available in solo play. Each pilot can run a [flight program](#run-the-flight-computer) on their own ship. The program source travels to the other computers and the fleet clock stops accelerating for a scheduled wake.

Each cockpit simulates ahead of the host’s confirmed clock. The host forwards controls as soon as they arrive. Guests can also exchange small inputs directly over UDP. Flight still works if UDP is blocked. A late correction can move your ship or undo a predicted contact. If **Input rejected** appears, check the ship’s current state before trying the command again. Warp votes and fleet changes wait for the host.

Joining or reconnecting loads a checkpoint of the current fleet. The [LAN experiment](design/multiplayer.md) uses unencrypted connections. Keep it on a trusted network. The shared world lasts for the hosted session and stays separate from each pilot’s solo world.

### Run a headless server

Run `make server` or use Cargo directly. This builds the dedicated server without the desktop window, renderer or audio.

```sh
cargo build --locked --release --no-default-features --features server --bin astral-server
./target/release/astral-server --bind 192.168.1.20
```

Replace the example address with the server computer’s IPv4 address on a trusted LAN. On Windows use `target\release\astral-server.exe`. Omit `--bind` for local testing on `127.0.0.1`. The desktop **LAN → Join** screen uses TCP port **47655**. A custom port in `--bind IPv4:PORT` is available for clients that accept a port. When moving the executable to another computer, copy `content/parts.toml` into a `content` directory beside it. Use the same game build and part catalogues on every machine, including any `ASTRAL_KSP_PARTS` imports.

All players choose **Join** and enter the server’s address. The first pilot starts the world as **P1**. All four stations are available to remote pilots. P1 can leave without ending the flight. The server pauses the world while nobody is connected and retains ships and reconnect tickets in memory. **Ctrl+C** stops the server and discards the session.

## Fly a rendezvous

Choose **Scenarios → Rendezvous**. Mercury RCS is ready to fly. The preview shows both designs facing each other 180 km above Earth. Drag to orbit the camera or scroll to zoom. Choose a starting condition and press **Enter**. The default target is the same Mercury stack with its radial jets removed.

| Key | Flight | Try it |
|---|---|---|
| **1** | Formation | Both start on the same circular orbit. Use **I** and **K** on Mercury RCS to approach and brake. |
| **2** | Slow | Close at 1 m/s. Coasting brings the hulls into contact at about 26.1 seconds. Hold **U** for one second at the start to slide clear. The closest centre separation in that run was about 9.19 m. |
| **3** | Fast | Close at 25 m/s from farther away. With Mercury RCS and the standard target, the damage panel appears after contact at about six seconds. |
| **4** | Dock | Start at 0.3 m/s with the ports armed. Press **H** to release after docking. |
| **5** | Station | Approach a powered station at 0.075 m/s with a 1.5 m port gap. |
| **6** | 8 km/s | Coast into a head-on impact after about eight seconds, or steer clear. The preview brings the ships closer so you can see both designs. Flight starts about 64 km apart. |

For the **8 km/s** encounter, watch **CLOSING** for the relative speed. Auto follows Mercury RCS until the target comes within 2 km, then frames the pair. To avoid the collision with the stock ships, hold **U** for the first three seconds and release. The centres pass about 5.8 m apart.

In rendezvous, **TARGET** speed is your speed relative to the other craft. Purple brackets on the navball point toward its centre of mass. A cross inside the brackets points away. The matching SAS buttons track either direction. Green shows relative motion when **TARGET** is selected. The strip under the altimeter shows centre-to-centre range, closing or opening speed and sideways drift. Line up the green prograde mark with the open brackets to approach. Use short jet pulses to reduce drift and keep closing speed low.

**Closest Approach** compares the coast with the path after the first planned burn. Hover either row to highlight both positions at the same instant. The distance is between mass centres. Hulls can touch earlier. **Steady** means constant range, **Now** means the minimum is at the current instant and **At limit** means the minimum falls at the forecast horizon. Search stops at atmosphere entry. For a worked example run `cargo run -- --capture target/pass.png map --rendezvous 0 --node 5 0 1 0`. The forecast shows a closest approach of 0.47 mm on the coast and 19.46 m after the planned 1 m/s normal burn at five seconds.

For a gentle head-on approach, leave the controls neutral and coast. Time warp stops when the two capsules touch. Physics warp can continue while the frames compress and release over the next few hundredths of a simulated second. You can still steer or stage during contact. Angled and high-speed impacts use the general collision solver.

The pilot uses the normal orbital ignition sequence. Solid boosters can change the approach immediately. The target starts unlit with all its fuel and hardware. The two vehicles coast, collide and take damage independently. Auto camera frames the nearby pair. **V** switches back to a pilot view and **C** resets to Auto.

To fly two custom designs, select **Load craft** to choose the target first, then **Copy pilot here**. Use **Load craft** again to choose the pilot. **Swap designs** exchanges the roles and **Reset target** restores the three-part target. **Esc** returns to the scenario list.

Press **M** to compare orbits. Violet dashes show the target’s own coast. **Tgt Ap** and **Tgt Pe** mark its apsides. Hover for altitude and time. The brackets surround the pilot marker when the vessels are too close to resolve. Predictions assume immediate engine cutoff and ignore future collisions. After a real impact both paths update. To capture the map use `cargo run -- --capture target/both.png map --rendezvous 1`.

For offscreen captures use `cargo run -- --capture target/pair.png scenarios --rendezvous`, `cargo run -- --capture target/approach.png rendezvous 25.5` or `cargo run -- --capture target/contact.png rendezvous --impact 6.8`.

Capture the **8 km/s** setup, approach, predicted pass or debris with the separate `--hypervelocity` flag.

```sh
cargo run -- --capture target/setup.png scenarios --hypervelocity
cargo run -- --capture target/incoming.png rendezvous --hypervelocity 1
cargo run -- --capture target/prediction.png map --rendezvous --hypervelocity 1
cargo run -- --capture target/debris.png rendezvous --hypervelocity 8.5
```

### Practice docking

Choose **Scenarios → Docking** and press **Enter**. The default pair fits NDS ports to the Mercury capsules on tapered collars. Each design without a port is replaced by the fitted trainer. Both ports start armed and the practice target gives standing consent. Leave the controls neutral and coast toward the ring at 0.3 m/s. The port card offers **H** to close or arm your port. A clean capture changes it to **DOCKED / PILOT**.

With your port armed and a working target port within 100 m, the
[docking sight](design/docking.md#docking-sight) appears left of the gap strip.
The violet dot shows the target’s lateral position and the outlined diamond
projects the arrival point. For a forward port, use **J/L** and **U/O** to
cancel sideways and vertical drift. Keep the projected miss inside the green
8 cm ring and the faces aligned.

For separately launched solo ships, the sight can find a nearby free ship
without a selected target. Use **Return to Space Center → Tracking Station**
to pilot each ship and arm its port with **H**, then resume the approaching
ship. The sight can show a closed peer port and provides no automatic
steering reference. Match the orbits and align the faces yourself.

For a pair with compatible ports, use **Load → Examples** to open **Solar
Station** and **Mercury Visitor** in turn. Start each with **Debug → Earth orbit** in a solo
world. They begin facing the same way. The [two-launch flight](design/docking.md#reproduce-the-two-launch-flight)
shows how to turn the visitor, brake, dock and release using pilot inputs.

For a live powered target, choose **Scenarios → Station Docking** and press **Enter**. The
Mercury visitor starts 1.5 m from the solar station’s port, closing at
0.075 m/s. Coast for about 20 seconds. The target card shows station port
state, battery charge and net power. The station is a game assembly of
surveyed hardware with its own electrical bus.

Press **H** to release after capture. The port gives the ships about
0.2 m/s of separating speed. Press **H** again to request re-arming both
ports. Try a short thrust pulse to turn the visitor back toward the station.
The simulation check used 10% throttle for one second, four seconds after
release. Manual throttle timing can vary, so watch the closing speed and
alignment as you approach.

With **Station** selected, compatible **Copy pilot here** and **Swap designs**
keep the live exercise. Loading a craft without a port or choosing **Reset target**
switches the approach to **Slow** and preserves the selected designs.

In a two-pilot flight, each pilot arms their port with **H** before contact. Keep the faces aligned and approach below 0.5 m/s with little sideways drift. The controlling view reads **DOCKED / PILOT**; the other reads **DOCKED / PASSIVE**. Only the controlling pilot flies the joined pair. Watch **LOAD** during a burn. The port warns at 80% and disconnects above 100%. Either pilot can press **H** or click **UNDOCK** to release, then fly independently. A missed or fast contact can damage the ships. See the [docking limits](design/docking.md) for the full envelope.

## Run the flight computer

Choose **Load → Examples → Mercury RCS** and choose **Debug → Earth orbit**. Press **1**. The [slide program](examples/rcs-slide.pilot) waits five seconds, accelerates right at 0.08 m/s² for two seconds and brakes for two seconds. Mercury RCS moves about 0.32 m relative to its unforced coast and uses about 0.50 kg of propellant. The flight computer shows time to wake, then work and reads per control tick. Try warp while it waits. Warp ends at the wake time and the program runs at 1×.

**X** cuts the program and throttle. Steering, throttle, pilot, SAS and RCS commands also take over. Successful completion restores the earlier SAS and RCS switches. A failed program clears its controls and reports the fault. A staging cut or broken connection invalidates its control of the remaining craft. Engines already released keep their physical settings.

Drag one `.pilot` file from Finder onto the game window to select it. In solo flight, release the controls and click **Run File** at lower right. The button and program status work with DATA off. After editing and saving the file, click **Run File** again to restart it with a fresh clock and memory. A rejected file leaves your current controller running. **X** also cancels a pending load.

Try [Settle](examples/settle.pilot) on Mercury RCS. With SAS off, turn for a moment, let go and click **Run File** to brake the spin using jets. To test a file on a fresh orbital craft from the command line, run `cargo run -- --capture target/pilot.png program examples/rcs-slide.pilot 6`.

See [Flight programs](design/pilot.md) for command meanings and limits. For a repeatable test run `cargo run -- --capture target/slide.png slide 6`.

## Fly with reaction control

The [Mercury RCS trainer](examples/rendezvous.craft) starts at 4,452.61 kg. Its Friendship 7 capsule sits above an Apollo service tank resized to 1.905 m in diameter and 2.7 m long, and an LM APS main engine. Sixteen Apollo **R-4D** jets provide translation and all attitude torque. Each delivers up to 445 N at 289 s specific impulse in vacuum.

To fit your own jets, place an **R-4D** on a tank. Its exhaust initially points outward and its engine role defaults to **RCS**. Aim with **Rotate**. A local X rotation of +90° gives forward thrust and −90° reverse. Fit pairs fore and aft of the mass centre to translate without turning. A radial decoupler needs crossfeed enabled for a jet on its rail to use the tank.

You can also right-click a liquid engine with a **Role** control and set it to **RCS** or **Shared**. Activate its stage and arm **RCS**. Translation commands up to 1 m/s² along each vehicle axis. **Attitude first** minimizes moment error before movement error. A single side jet may stay shut if firing it would cause a spin. **Move first** prioritizes movement and may allow spin. SAS and the steering keys can also use the jets. The main throttle still controls **Shared** engines when RCS is off.

**UNMET** shows the magnitudes of the remaining jet force and moment demands before wheel and fin assistance. **JET LIMIT** lights above 1 N or 1 N·m, and the adjacent flow can stay positive while the jets deliver part of the requested force. **FIRING** appears when fuel flows and neither error exceeds its threshold. Monopropellant jets draw liquid fuel. Bipropellant jets such as the R-4D draw liquid fuel and oxidizer. Both need a clear feed and an active stage. The display shows the last integration interval. A held key stays assigned to translation even after the last jet drops.

## Drop a design into the sea

Choose **Scenarios → Sea Drop → Start Flight**. The default craft is a single **Friendship 7** capsule. The lowest part starts 2.5 m above a calm patch of Earth's ocean. This starts the first stage with the pilot off and liquid throttle at zero. Scheduled solid boosters still light. Use normal flight controls, including **Space** to stage. **Esc → Restart Scenario** repeats the drop.

The altimeter strip shows displaced water in litres and buoyancy in kilonewtons. **Waterline** shows local depth, the fraction of sealed volume submerged and buoyancy as a percentage of effective weight. Expect about 100% once a floating hull settles. Solid contact is with the seabed. Open nozzles, legs and fins add no displacement. There is no flooding. Run `cargo run -- --capture target/sea-drop.png splash 12` to inspect the built-in sea-drop scenario.

## Drive on Rover Track

For a crewed drive in your world, open **Plane Hangar → Load → Examples → [Trail Rover](examples/trail-rover.md)** and select **Runway**. Hold **I** for 6 m/s, then release to brake before turning with **J** or **L**. **K** reverses.

For a rover built from stock parts, load the [survey rover](examples/survey-rover.md) in the Plane Hangar and select **Runway**. Keep **RCS** off and use **I/K** for travel and **J/L** for steering. This craft runs on the ordinary flight surface at about 1 cm/s.

For a heavier rover, open **Ground → Rover wheels**. **Trail wheel** has a 0.92 m tyre and a 6 m/s drive. **Quarry wheel** trades speed for pulling power with a 1.56 m tyre and a 4 m/s drive. Fit matching pairs ahead of and behind the centre of mass, pointing down. Add a charged battery and a command unit. Release the drive keys to brake. Check **BAT** while driving, as a heavy load can drain a small battery quickly.

Choose **Scenarios → Rover Track**. The course runs in its own instance of Earth, away from the space center and your fleet. Your rocket stays on the workbench while you drive an independent 108 kg rover. The center lane has 1 cm and 5 cm steps followed by a loose 14 kg ball. **Esc → Jump ramp** and **Esc → Low grip** start new runs in the two side lanes. Use **Esc → Back to Scenarios** to leave the course.

Hold **W/S** to drive forward or reverse, **A/D** to steer, or use the arrows. Release to coast. **Space** brakes. **C** toggles a 1 m/s crawl, canceled by braking or taking manual drive. Right-drag to orbit the camera, scroll to zoom and use **F** to recenter. The lower-left instruments report spring travel from the installed position, vertical contact load and slip speed for each wheel. The center display shows forward speed, signed motor power and cumulative work. The rover uses rigid, rounded wheel contacts and a box collider for the chassis. The sensor mast and antenna are visual details.

Choose **Esc → Slalom + precision stop** (**G**) for a solo timed run. The clock starts when you drive, reverse or engage crawl. Follow the cyan arrows through four alternating gates, nose first. Leave room for the wheels on both sides. The board shows your time at each gate. Coast between short presses of **W**, or tap **C** and hold the on-screen steering buttons. Stop entirely inside the cyan box and hold **Space** or **Brake** for one second. A miss or wrong-way crossing ends the attempt. Click **Restart** or press **R** to try again. **Esc** pauses the clock. A saved slalom reopens as untimed practice at the saved position. Restart for a fresh timed run.

Choose **Esc → Paired run** to drive a second rover beside the step lane. Press **1** for amber, **2** for blue or **3** for both. The buttons above the two speeds also switch control. The lights beside each speed show which vehicles are linked. Unlinked rovers coast without drive or steering power. Losing a wheel interrupts that rover’s link. Select it again or press **3** to reconnect both. On a solo run, press **1** to reconnect. Both rovers can push each other and the ball. With both selected, amber supplies the detailed instruments and the camera widens to include blue while it is nearby.

Press **Esc** to pause. Choose **Save run** (**S**) and wait for **Run saved**. All courses share one save in `~/Library/Application Support/Astral Explorers/Track`. **Load run** (**L**) restores the course, camera, vehicle damage and control links. Check the course and time above **Resume**. The run stays paused with the pedals and steering released. Resuming during a load cancels it. If the newest write was interrupted, the game can recover the previous save. A failed load leaves your current run intact.

**Bent** means a suspension mount has taken a permanent set. **Drive out** disables the affected wheel motor, including its brake. **Detached** leaves the wheel rolling independently. The peak multiple compares the worst bracket load with the start of permanent bending. To see a failure, hold W down the step course through the loose ball and into the end barrier. Keep driving or restart from the menu.

## Build in the VAB

**Try a tank on its own.** Any nonempty design can launch if a clamp is free. A new vehicle uses the first clear site, starting with the central pad and then trying three more on either side. If all seven are blocked, fly or remove a nearby craft or clear debris in tracking. A stage with no fuel or no exposed motor stays on the rotating pad. An underpowered motor can burn fuel until the craft becomes light enough to lift off. You can still stage on the pad and press **Z** to throttle up.

The grid tab shows **All parts**. The other tabs group similar parts under named headings, with counts on the right. **Engines** starts with **Jets**, then **Turboprops** and **Liquid rockets**. Every stock category has an adjustable part. Look for a green slider symbol on those parts and right-click the installed part to configure it. Search keeps its compact grid across families. Hover over a tab on the left to see its name. Empty categories are hidden. Choose **Find** or press **Ctrl+F** to search by a part or engine name. Look for probes in **Pods**, reaction wheels and RCS thrusters in **Command and Control**, landing legs in **Ground** and parachutes and passenger cabins in **Utility**. Some practice scenarios and example craft load additional parts. To capture a tab, run `cargo run --locked -- --capture target/electrical.png bay --category Electrical`.

Scroll over the parts list or drag its scrollbar to browse longer categories. When no part is selected or held, **Ctrl+Shift+Up/Down** pages through the catalogue, and **Ctrl+Shift+Left/Right** jumps to its first or last page. The top-left tools select placement, translation, rotation, welding and strut placement. Use the row above the symmetry wheel to check mass, thrust, aerodynamics and landing gear. **Debug** groups the ignition load overlay and orbital deployment controls. The bottom bar shows vehicle totals and previews changes while you place a part.

Click the pencil beside the craft title and type a name. **Enter** applies it and **Esc** cancels. Names can contain up to 48 printable ASCII characters. Avoid slashes, colons and a leading dot.

- **Save** writes the current title to a `.craft` file in `~/Library/Application Support/Astral Explorers/`. Choose **Load → Examples** for a stock design. When you **Save** an example, it becomes a personal copy. If the name already exists, confirm replacement or choose **Save As**. Later saves update the active file.
- **Save As** gives the copy a new name and makes it the active design. Changing the title and saving also leaves the original file in place. Confirm **Replace** to overwrite a different design.
- **Load** opens the list. Scroll, drag the scrollbar or use the arrow keys. Choose **Load** or press **Enter** to open the selection. **Rename** changes the selected file’s name on disk. Loading an invalid design leaves your work intact.

### Fit a capsule to a booster

In the VAB, choose **Load → Examples → Adapter Fit** to try the four-part stack. The stock catalogue gives the tested parts, ratings and historical references. [Adapter fit example](examples/adapter-fit.md) · [Playable hardware guide](design/hardware-guide.md)

1. Choose **New** and place **Falcon core** first. Press **C** to frame the tank. Attach **Friendship 7** to its upper node, then fit **9 × M1D** below the tank. Use **Find** to search for each part and **C** to reframe as needed.
2. Pick up the **LVSA** and **Ctrl**-click the capsule/tank joint to insert it. Right-click the LVSA and check that both diameters show **Matched** at 1.905 m and 3.70 m. Set **Height** to 6 m. Size sliders snap to 0.25 m steps and to the exact fitting diameters near the amber ticks. Hold **Shift** for free adjustment, or use −/+ for 0.01 m nudges and **Ctrl** with a button for 0.10 m.
3. Check liftoff thrust with **SEA**, then check that the engine is in the first staging row. **Launch** or **Enter** sends the stack to the pad. Press **Z** to set full throttle and take manual control, then press **Space** to ignite.

- **Thrust vectoring.** Right-click an installed **Merlin 1D** or **9 × M1D** and set **Gimbal limit**. At 50%, either can tilt up to 2.5° from the mount axis. At 0%, the nozzle stays fixed. The setting applies to linked copies and saves with the craft. Pitch and yaw share one cone. Steering torque depends on the distance and direction from the current center of mass to the engine. A single centered engine can steer in pitch and yaw. Opposite deflections on offset engines can also roll the craft.
- **Part diameters.** The upper left of each round part portrait shows the preset diameter in metres. Adaptors show top/bottom diameters. Engine clusters show the full mount size. Fitting a part to a socket can change its size.
- **Stack nodes.** Click or tap a stack part in the picker to place it at the center of the empty work area. On a touchscreen you can also drag it to a starting position. Use **C** to frame it again. Launch places the completed vehicle on the pad. Pick up another part and click a green socket. Hold **Ctrl** to reveal gold insertion points for tanks, landing gear, stack decouplers and adaptors. Click a gold marker while holding Ctrl to insert there. Engines fit below a stack and can be shrouded by a decoupler or adaptor.
- **Weld tanks.** Liquid tanks with matching contents can overlap within a rigid section. The overlap sets their shared capacity independently of the structural welds you edit with **V**. A copper seam shows the weld. The older shell keeps its volume and the new one only holds propellant in the space it adds. Overlapping copies placed together share their combined capacity evenly. Both shells still cost dry mass. Select the new tank to see its usable fraction. The calculation starts at the root, then works outwards through each attached branch.
- **Read the preview.** The green outline marks the position you will get on click. A shallow recess is fine. If necessary, **Fit** slides along the same hull wall or looks for a nearby spot on the same face. Hard sockets stay fixed. A blocked red outline means the assembly will not fit there.
- **Face placement.** Line up a blue ring on the ghost with a green node on the vehicle, or click a green marker directly. Hold **Option / Alt** after picking up a part to ignore the nodes and place on the face under the pointer. Try the end of a tank, the skin of a wing, or another part mounted on the side. The seat follows the parent when you edit its pose. A motor sits on its thrust plate, a wing on its root and other stack-only hardware on its base. Keep clear of moving surfaces. Use 1× symmetry for a single attachment on the center stack. To duplicate a branch, hold **Option/Alt** as you pick it up.
- **Inline sizing.** Automatic sizing applies when a circular face can join
  flush. At a free stack socket, a cylindrical tank matches both diameters
  to that face. A manually tapered tank or adjustable adaptor fits only
  its touching end and keeps its free diameter. **Ctrl**-click to insert
  either part at an occupied joint and fit each eligible end independently.
  Height stays unchanged. Afterwards, edit the diameters with the sliders
  and **Shift** adjustment. In the bay and in flight, the renderer
  smooths small gaps between nearly matching circular rims. Check the part
  settings for exact dimensions and see the [visual fit limits](content/art/SEAM_MORPH.md#fitted-reversible-joins-in-the-editor-and-flight).
- **Ground → Skid.** Fit a pair of fixed runners and set width, reach, length and frame. Each runner slides more easily along its length than across it.
- **Utility → Trim block.** Balance the craft with adjustable ballast. Width, thickness, height and packing set the mass. Standard packing holds 2,500 kg per cubic metre.
- **Try the [Workshop](examples/workshop.craft).** Choose **Load → Examples → Workshop**, then **Debug → Earth orbit**. Try shutting the cargo doors over the interior Sun tile, then fold and unfold the arrays on the girder. Watch the change in generation.
- **Cargo and reentry.** Fit a **Service bay** or **Cargo bay** from Structural. Right-click and choose **Open**, then aim through the opening at the floor or inner wall. The fixed cradle accepts single fittings or a **Mirror** pair. The moving doors stay clear. Hold **Option / Alt** if a nearby node catches the pointer. **Closed** shelters fully contained cargo from airflow, entry heating and sunlight. In flight use the door buttons in the part controls. The **Heat shield** under Aerodynamics fits below the load with its dark ceramic face aft. Match its diameter to the body to cover the end, then enter shield first.
- **Power and control.** Try the Cell 240, Bank 4K or Brick batteries and the three Gyro sizes, including a surface pod. Right-click a **Brick 100** or **Gyro pod** to adjust width, thickness, height and packing. Doubling the number of cells or wheels doubles mass and storage or torque. The wheels also draw twice the power. The panel shows the new ratings as you edit. **Sun tile** and **Sun strip** work in sunlight. **Folio 3** and **Folio 7** start folded. Right-click to deploy in the editor or in flight. Folding stops generation and tucks the leaves against their carrier. All linked copies on the same vehicle move together. The **Tandem** cockpit has two seats and adjustable dimensions. The single-seat **Cupola** has panoramic windows and a small battery.
- **Shape the ends.** Try the **Vector nose** for a long cone or the **Crown nose** for a short rounded cap. Choose **Tail spike** in Structural for an aft taper. The wide end seats on the body. Right-click to match its diameter, set the tip size, and adjust length, fullness and frame thickness.
- **Structural hardware.** Fit a **Lattice** open truss between stack parts and size its two collars independently. Put a **Girder** or **Deck** on any fixed face and adjust width, thickness, length and frame strength. Attach more hardware directly to the beams and plates. The **Union** docking port under Coupling mates with the same installed diameter. Choose 1.6 m to mate with stock ports.
- **Reuse a diameter.** In the part settings, click a diameter label with a down arrow. Pick a size to match a joint exactly. Custom sizes on this craft come first. The most common stock sizes fill any empty slots. Page through additional sizes with the arrows. In the engine designer, click **Throat** or **Exit** for the nearest available bell settings. The buttons show the resulting diameters in millimetres.
- **Offset a fuselage.** Right-click a dry **Spine** from Structural or a liquid-fuel fuselage such as **Spar**. Choose **Advanced** to offset the aft face by up to 5 m along either local X or Z axis. Drag in 5 cm steps, hold **Shift** to slide freely or use −/+ for 1 cm steps. **Basic** keeps the offset. Both ends stay parallel. Attached stacks, surface seats, struts and stands follow the new shape. An offset increases skin area and dry mass while preserving volume.
- **Shape an aircraft.** Place a **Swift cockpit** from Pods between a **Needle nose** from Aerodynamics and a **Spar fuselage**. Right-click the nose to change its length, base, tip diameter and curve. At 0% the sides form a cone. At 100% the curve flattens into the barrel. Add more Spar sections and set their end diameters and lengths to make a narrow waist at the wings or taper the tail toward the engine. A fixed wing or a wing with ailerons can sit up to 8% of its span into neighbouring Spar sections, with a 25 cm limit. Leave all-moving fins clear. In the hangar, **Top** faces the nose. **Matched** marks the diameter of the neighbouring part.
- **Tune the structure.** Right-click an adjustable tank, adaptor or Needle nose and move **Frame** between 50% and 200%. The stock gauge is 100%. Thicker walls add dry mass, reduce bending and increase yield load without changing fuel capacity. A continuous seam is limited by its thinner neighbour. Narrow sections bend more easily, so reinforce them selectively.
- **Fly at Mach 2.** In the plane hangar choose **Load → Examples → [Spear Mach 2](examples/sonic-jet.craft)**. Take it to the runway. Select the white **Stability** button and press **Z** for full throttle. Let the engine spin up. When **LAT** reaches 95 m/s, hold **S** for about a second. Release at 11° nose up (**TILT** 79°) and let Stability hold the climb. Wait until you have more than 30 m of ground clearance, then press **G** once to retract the wheels. Look for **UP** beside the altimeter. The [test flight](benchmarks/air/README.md#powered-supersonic-flight) reaches Mach 1 in about 16 seconds and Mach 2 in 86 seconds. The Spear engine needs liquid fuel and 76 kg/s of intake capacity. Fit two **Comet** intakes on its feed circuit.
- **Level off.** About five seconds after reaching Mach 2, keep full throttle and Stability, switch on **Fine** with **6** and hold **W** until **TILT** reads **89.5°**. Release W and let the jet settle. The reference flight cruises near Mach 2.15 for a minute. Use **3** to watch the frame load. Full-size pitch inputs at this speed can permanently bend the aircraft. Press **6** again to restore normal steering.
- **Try a higher cruise.** On a second flight, continue the climb until the mission clock reads **00:02:30**. With Stability and full throttle still on, press **6** and hold **W** to **TILT 88.5°**. Release W. Spear settles near 15 km. Press **4** to compare the air forces with the [lower cruise](benchmarks/air/README.md#powered-supersonic-flight). The longer climb costs fuel, but the jet uses about a third as much during the next minute of steady flight.
- **Move the craft.** In Place mode, click the first part you placed, move the pointer, then click again to set the whole craft down. **Esc** cancels. Use **T** on that part to move along one axis, or **Ctrl-click** in Place mode to detach the part itself. Parked parts stay put. The design remembers the first part as its root when you save, even if you build above it. Its position in the bay lasts for the editing session.
- **Plane hangar.** The camera opens side-on, nose left and dorsal side up. The lower ruler measures length along the fuselage. Orbit to inspect from above or behind, then press **C** to reframe. The hangar opens with the [Dove Jet](examples/ducted-jet.craft), mirror symmetry and sea-level estimates. It carries 16% fuel in its forward tank and flies on a JT8D-17 fed by a 727 S-duct. **Load → Examples → Dove Jet** restores that aircraft. Select **Runway** or press **Enter** to deploy eastbound at idle in the solo world. Press **Z** and let the turbine spin up. Leave the stick centred until 62 m/s, then tap **S** or **W** to hold 3–4° nose up. Ease back on the throttle as speed builds. The [short hop](benchmarks/spaceplane/dove.md) touches down on the strip and rolls beyond it. The VAB opens with Saturn V and radial symmetry. Each keeps its own workbench and undo history while the game runs. Use a named save to transfer a design between them.
- **Fly the [Wren Trainer](examples/wren-trainer.md).** In the Plane Hangar choose **Load → Examples**, type **Wren** and press **Enter**. Choose **Runway**, press **Z** and leave the controls centred. The propeller plane lifts off near 38 m/s after about 14 seconds. Keep full power for the first climb. Tap **Q/E** to bank left or right and tap the opposite key to level the wings. **6** gives finer control of pitch and rudder. Use **Save As** to keep your own edits.
- **Read the propeller instruments.** In flight, the upper-left panel shows airspeed, the lower wing and bank angle, and shaft speed. **FIXED** means the wheels stay down. Press **M** to see where the plane would go if you cut power. [How to read the climb](examples/wren-trainer.md#read-the-climb)
- **Radial placement.** Click a hull wall to attach a side part. On tapered or rounded walls, the mount follows the local slope. Try a pair of **Side ringsail** packs on the walls of **Friendship 7**, then move them lower. Use Rotate to adjust their angle relative to the wall. You can also attach to a tank or booster already mounted on the side. Outboard mounts inherit the parent group’s symmetry, one per host at the same local angle. The mint preview shows every copy, along with the proposed mass, thrust and stages. A translucent red preview means the hulls overlap. Clicking leaves the part in hand. Move it or change symmetry and try again. A side tank has its own top and bottom nodes. Add an engine to one copy and the others receive matching engines. Select any copy to edit the group. The yellow wheel shows one slice per copy. You can change the count while holding a part. The smaller dial shows a hexagon when snapping is on and a circle for free placement. Removing a mount removes its attached stack in the same undo step.
- **Contact welds.** Placing, moving or resizing a part welds newly touching rigid faces together. Pulling them apart releases the seam. A local weld can bridge 11 mm, including the 10 mm gap under a radial mounting shoe. Moving surfaces and release planes stay clear. The weld stiffens the connection and conducts heat. Removing a structural weld leaves the original mount and the shared fuel volume intact.
- **Manual links.** **L** and **V** start with **Symmetry on** and use the copies already attached to the vehicle. Hover over a second strut fitting, a removal marker or a weld row to see the matching copies. Click **Symmetry on** in the footer to switch to **Single copy**, or hold **Option/Alt** as you click for one edit. If a fitting has no matching surface or a seam is blocked, the group edit stops. Choose **Single copy** for a valid individual connection.
- **Weld (V).** Press **V** to inspect installed welds and adjacent tank walls. **Find contacts** adds unselected touching faces, including previously removed seams. Click a marker or list row to set every matching seam to the same state, even across pages. **Reset** restores the installed welds. If the craft has no welds, the preview selects all eligible rows. Otherwise it starts with the installed set. Use **Clear all** to remove existing welds. **Enter** commits the whole set in one undo step. **Esc** cancels. Right-drag to orbit. Red marks protect separation planes. Moving faces apart releases their weld. Parking a branch keeps its internal welds and releases those across the cut. To see a four-seam example, run `cargo run -- --capture target/weld-preview.png bay --welds`.
- **Welding tapered tanks.** Match a narrowing tank to a widening one so their facing walls run parallel. A single touching rim can form a local weld. A long seam needs matching slopes. To see the two sloping seams on the [example](examples/tapered-weld.craft), run `cargo run --locked -- --capture target/tapered.png bay --craft examples/tapered-weld.craft --welds`.
- **Strut (L).** Choose **Rigid strut** in **Structural** or press **L**. The fixed skin of an aileron wing accepts anchors. Keep clear of the moving trailing edge. Click a fixed surface on one part, then a point on another at least 10 cm away. Each fitting faces outward from its own surface. The rod connects the raised sockets. Right-drag to orbit between clicks. Adding or removing matching struts takes one undo step. The limit is 64 struts per craft. **Esc** cancels the first point, **Z** undoes an edit, **Y** redoes it and **Done** returns to assembly. Click the **×** halfway along a strut to remove it. Moving a part carries its anchors along. Picking up a branch carries struts that connect members of the branch. Struts that cross the cut come off. Undo restores them.
- **Launch stands.** Choose **Structural → Launch stand** and click a fixed surface. The green lines show the support. Click a fitting’s **×** to remove it or press **Esc** to finish. Choose **Auto stands** to fit up to four supports near the bottom of a rocket or under the fuselage of an aircraft. Turning Auto off leaves the manual stands in place. Both settings are saved with the design. On the pad or runway the hull waits one foot (0.3048 m) above grade. Launch releases the supports together. They add no flight mass.
- **Strut clearance.** An amber line warns when a shaft touches another strut or a third part. Check the warning before placing the second end, or hover over the **×** on an installed strut to identify what it touches. You can still place and fly the brace. This check uses the stationary assembly and skips the two mounting parts.
- **Bracing a booster.** A rigid strut starts to yield at **200 kN in compression** or **2 MN in tension** under pure axial load. Bending and shear can overload the rod or its fittings sooner. A strut across a separator releases with it. The struts on the departing stage stay attached. These braces add no mass, fuel route or collision shape. To inspect the [four-strut example](examples/struts.craft), run `cargo run --locked -- --capture target/rigid-struts.png bay --struts`.
- **Separate a vertical stack.** Choose **Stack separator** under **Coupling** and place it between stages. Right-click the ring or its staging icon to set **Diameter**, **Explosive charge** and **Reinforcement**. The ring fits a round socket on placement. Set the charge to **0 g** for a passive release or increase it for a faster push. A stronger ring adds mass. Match the full diameter on both sides to benefit from the reinforced fittings. The ring leaves with the lower stage. [Sizing and ratings](design/hardware.md#vertical-stack-separator)
- **Drop stages.** Pick up a tank or booster and click the blue socket on a **PSLV rail** or **PSLV spring** from **Coupling**. To add a rail under existing side hardware, pick up the fitting and **Ctrl**-click the gold marker on one copy. The rail releases passively. The spring gives the departing hardware an outward push. Directly mounted side parts stay with the core.
- **Staging.** The bottom row fires first. Drag engines, decouplers and parachutes to the row that should activate them. Drag a number to swap two rows. **+** on a row inserts a blank row below it. **+** in the header inserts one above stage 0. **−** merges a row into the next activation, or into stage 1 when removing stage 0. Blank rows you add take one Space press. If damage, a break or fuel depletion disables the last action in a pending stage, that row disappears immediately. The next stage waits for your input. Scroll over the list to reach more rows. **Reset** restores automatic staging. Edits support undo, redo and save.
- **Separate booster pairs.** Place four radial decouplers with 4× symmetry and mount boosters. Select one and click **Split into pairs**. The first number on each side icon identifies the group and the second shows the copy count. Hover over an icon to highlight all matching parts in blue. A bright outline remains visible through other parts. Add a stage between ignition and release, then drag one pair’s decoupler icon there. Leave both engine icons in the ignition row. Each Space press now drops one pair. **Unlink symmetry** can further separate a pair into singles.
- **Part settings.** Right-click a part in the bay or its staging icon. You can also select it and click **Configure**. In either the VAB or SPH, drag the title bar to move the window. Set tank fills independently, adjust the thrust limiter or switch a decoupler from **Block flow** to **Crossfeed**. Mass, Δv, TWR and the balance markers update as you drag. Each slider drag takes one undo. Moving the window leaves the undo history intact. **Esc** cancels a drag or closes the panel. **Reset** restores that part’s defaults.
- **Engine ratings.** Hover over a motor in the picker to compare specific impulse in seconds at one atmosphere and in vacuum. Flight samples each motor’s curve at the current static pressure. At the same throttle, propellant flow stays constant and thrust scales with specific impulse. Detached motors use the pressure at their own location.
- **Engine role.** When the part settings offer **Role**, choose **Main** for throttle alone, **RCS** for reaction control or **Shared** to use the same motor for both. The limiter applies to the total. RCS-only motors are excluded from the main-engine Δv calculation.
- **Symmetry.** A linked edit affects all copies. Splitting an outboard group also splits its supporting group and attached branches. Use **Split into pairs** or **Unlink symmetry** on the selection before changing a single feed or booster independently. Every physical copy carries its own propellant in flight.
- **Fuel routing.** Stack and radial decouplers start with crossfeed off. An open decoupler shares liquid fuel and oxidizer in both directions until release. Stock bipropellant engines use family-specific oxidizer-to-fuel ratios. Fuel-only thrusters draw no oxidizer. [Custom engines](#design-a-liquid-rocket-engine) use the selected propellant’s ratio. Higher priorities drain first, then tanks on earlier drops. Equal tanks share the draw. A leftover resource still adds weight.
- **Side boosters.** **PSOM-XL** and **P120C** carry their own solid charge. After ignition they keep burning through separation until that charge runs out. To make a liquid booster, mount a liquid tank on a side rail and attach a liquid engine to its bottom node. Each branch carries its own supply. A custom sequence preserves throttle across events. Automatic stack breaks cut the upper stage’s throttle.
- **Δv.** Use **VAC** or **SEA** next to the total to compare vacuum and sea-level performance. The selection updates thrust, TWR, stage and total Δv, and placement previews. Each estimate holds pressure constant throughout the burn. Flight uses current pressure for the remaining Δv and burn-time estimates. The estimate burns at full power, accounting for individual cutoffs. It advances on exhaustion or when the next detachable supply empties. A release takes effect before ignition in the same row. Staging early leaves unspent propellant with that branch. Flight recalculates the remaining rows from the surviving tanks.
- **Place (B).** While holding a part, **W/S** and **A/D** turn it 90° around X and Z. **Q/E** turn it 15° around Y. Once you aim at a socket or wall, rotations keep the attachment point fixed. Hold **Shift** for 5° local rotations. **Space** clears the pending rotations.
- **Translate (T) and Rotate (G).** Click a part, then drag either end of a colored axis or trace a rotation ring around its attachment point. The root turns about its center. Press **R** or click **Axes** to switch both tools between **Relative** (the selected part’s axes) and **Absolute** (the building’s fixed axes, with Y up). The grips follow the bay camera in perspective. With an axis pointing straight at you, drag up to pull it closer. For a ring seen edge-on, drag along its visible arc. The view stays fixed during a drag. Children and symmetry copies follow the edit. The inspector has −/+ buttons and **Reset pose**. Rotation also accepts QWEASD. Steps are 10 cm or 15°, with 1 cm or 1° adjustments while holding **Shift** or with snap off. Use **Escape** to cancel and return to Place. Offset is limited to 10 m per axis. These tools permit clipping and gaps without disconnecting the attachment. Check the thrust direction before launch.
- **Park and reuse.** In Place mode, click a part, then click clear space to leave it grey in the bay. Click it again and choose a socket or wall to reattach. To restart an empty stack with a parked part, click its green socket. A parked mount carries its attachments. One grey representative stands for linked copies. Parked hardware stays in the save and undo history and is excluded from launch, staging and vehicle totals. Press Delete or click the catalog to discard a held part.
- **Move or remove a branch.** Click a part to pick up its branch, including the stack extending away from the root and all its side mounts. **Delete**, **Backspace** and the inspector’s **Remove** take the same branch from a selection. Removing the root clears the assembled vehicle and leaves parked spares in place.
- **Splice a stack.** Hold **Ctrl** during pickup or removal of a selected stack member to take just that piece and its mounts. The neighbours must fit together without a new overlap. Once you have picked something up, changing Ctrl leaves the held group intact. Click to place, press **Delete** to discard it, or press **Esc** to cancel.
- **Keep links when moving parts.** Pick up a whole side group to keep each copy’s internal struts and welds. Only one copy appears while parked. A cut through a side stack stops if it would lose a link specific to one copy. Select the group and use **Split into pairs** or **Unlink symmetry** before trying again.
- **Duplicate an assembly.** **Option-click** or **Alt-click** a part in Place mode to carry a copy of its entire subtree. Click to attach or park it. Escape or a catalog click discards the copy. For an instant grey spare beside the original, select a part and click **Copy** or press **Ctrl+D**. A stack part brings its side mounts and the branch extending away from the root. Copying the root brings the entire craft. A rail brings its payload. Move the copy into position or keep it as a spare.
- **Ignition loads.** Choose **Debug → Ignition Loads** in either hangar. Press **U** inside Debug to toggle the overlay. Hover a circle for a mount, a diamond for a weld or a square for a strut. The strut readout gives axial force in kN and labels compression **push** and tension **pull**. Opposing blue arrows mark a gap between neighbouring tank walls. The arrows meet and turn amber when the walls bear on one another. Inspect the gap or compression at each end of the common span and the total normal force. When the readout says **LOOP**, the selected link is gold and blue lines trace an alternate route through the craft. It can still overload, and a weld does not create a fuel line. The arrow buttons cycle through connections, including overlapping ones. The display starts on the first predicted failure, or the connection closest to yield, and updates after edits. **IF HELD** estimates how long each initial load would take to jam an actuator or break a connection. Only the earliest result before the first propellant source changes is shown. Flex, fuel use or steering can change the loads in flight. It shows separate fitting and wall loads, total force and torque. The estimate assumes first ignition with the current fuel, full throttle, no pad support, no air and no steering. The panel never blocks launch.
- **Balance.** Toggle **M** for the wet center of mass and **J** for the thrust line at ignition. The yellow marker includes all attached fuel. The blue arrow starts at the thrust-weighted center of firing engines and follows their combined direction. An unpowered first row has no arrow. Both update during placement and transform previews.
- **Clearance.** There is no fixed part count. Larger designs take more time to check and simulate. The bay checks hull overlap before accepting a group. Leave space for fins.

### Protect a payload with a fairing

In the VAB, choose **Load → Examples → [Payload Fairing](examples/payload-fairing.craft)**. Right-click the shell or its staging icon. **Payload cutaway** reveals the capsule and upper stage. Set **Diameter**, **Barrel length** and **Nose length**, then turn off the cutaway to inspect the fit. To build your own, insert one **Fairing** from **Aerodynamics** on the center stack below the payload. Put the payload separator above the ring. The editor flags parts that would poke through the shell and keeps the design editable.

- **Clamshell** releases one full-length panel per side. **Segmented** splits each side into a barrel panel and a nose panel. Choose **2–6 sides** and set **Ejection force** from 1% to 100% to control how fast the pieces spread.
- **Staged** adds a release row after ignition in automatic staging. On the sample rocket, press **Space** to launch, again to shed the shell and once more to separate the upper stage. Drag the fairing icon to change the order.
- **Manual only** leaves release off the staging list. Click **JETTISON** or press **Shift+J** in flight. This also works as an early override in staged mode. Open the shell before separating the payload.

On [Saturn V](examples/saturn-v.craft), open **Payload cutaway** to see Eagle and its folded legs. The 1 m spacer between the fairing base and the lander separator lifts the folded feet clear of the curved shoulder. The saved sequence releases all four panels at first-stage separation and retains throttle across manual stage changes. Resetting to automatic staging gives the fairing its own release step.

The 90 kg base stays with its stage. In **Wind**, compare stage 02 with 01 on the sample to see the load and heating shift from the shell to the payload. The cutaway changes only the editor view.

### Design a liquid rocket engine

In either hangar, right-click an installed engine or its staging icon and choose **Design engine**. Try the **5 × F-1** cluster on Saturn V or place a **Merlin 1D** from **Engines**. Choose a fuel to see dry mass and both full-throttle flow rates. The oxygen-to-fuel ratio (O/F) is kilograms of liquid oxygen per kilogram of fuel.

| Fuel | Oxygen per kg of fuel | Fuel share of total mass |
|---|---:|---:|
| Kerosene | 2.27 kg | 30.6% |
| Methane | 3.40 kg | 22.7% |
| Hydrogen | 5.50 kg | 15.4% |

Mixed tanks automatically divide their mass capacity according to the summed
fuel and oxidizer mass flows of connected main engines at build time, including
their limiters. A network with only dual-resource reaction engines uses those
engines.
Without connected dual-resource engines, a tank uses its surveyed ratio when
available, then the default 45% LF and 55% Ox by mass. The fill sliders apply
to each compartment independently. Single-resource tanks keep their selected
contents. The game treats liquid fuel as one shared resource and keeps the same
total tank capacity in kilograms for all fuels.

Each engine draws its own mixture. Throttling engines separately or releasing a stage can leave excess fuel or oxygen. That excess still weighs something, and the engine stops as soon as either resource runs out.

Drag the blue points on the cross-section to change throat and exit diameters. The sliders also set chamber pressure, bell length and curvature. The throat stays fixed when you shorten the bell. The exit moves up, shortening the engine and its shroud. The overall length includes the mount. At zero curvature the bell is a straight cone. A larger throat passes more propellant. A wider exit expands the exhaust farther, which can improve vacuum performance but cost thrust in air.

On clusters, **Bell gap** estimates the smallest clearance between neighbouring bells as they steer. The percentage is the gimbal limit. An amber negative gap flags possible contact. Narrow the exit, shorten the bell or choose **Limit to** to try a smaller steering range. **Reset limit** returns to the installed setting. This [clearance check](design/engine-model.md#cluster-steering-clearance) covers only the bells on this mount. You can still apply the draft with a warning.

The solid curves show your draft. Use **<** and **>** below the graphs to compare it with another liquid rocket engine, including a [local import](tools/ksp/README.md). The dashed curves and the kg/s reading beside the name follow that engine. **Stock** returns the comparison to the original mount. Changing the comparison leaves your draft and the vehicle untouched.

- **Pressure** plots thrust in kN and specific impulse in seconds from vacuum to one atmosphere. Hover over either graph to read both values. **Vacuum** and **1 atm** select an endpoint.
- **10 s burn** plots steady thrust and accumulated impulse in kN·s at the selected pressure. This test assumes full throttle and enough propellant for ten seconds. Both views show the whole engine, including every bell, before its thrust limiter.

**Apply** or **Enter** updates all linked copies together. **Esc** discards the draft. **Z** undoes an applied change. Reopen **Edit engine** and choose **Restore stock** to keep the limiter, role and gimbal settings while returning to the original ratings and geometry. Save the craft to keep its custom engine settings.

The [approximation](src/craft/engine.rs) uses choked flow, an ideal gas expansion and estimated losses from divergence and flow separation. The [dry mass estimate](design/engine-model.md) includes the curved bell surface, chamber pressure, throat area, feed hardware and number of bells. The mount sets the maximum gimbal angle. The same pressure response drives stage estimates, fuel use, flight and released engines. Imported models, air-breathing engines, boosters and reaction jets keep their catalogue curves.

### Check landing gear travel

In **Ground → Landing gear**, use **Kestrel gear** for a reinforced single tyre, **Mammoth gear** for large fixed twins or **Condor gear** for retractable twins. Fit one mirrored pair ahead of the centre of mass and another behind it. Check that the tyres touch before the belly or propeller. On the runway, positive throttle releases the brakes and idle applies them. Use **Menu → Debug → Structural Loads** to check the front mounts under braking.

Press **H** or click **Legs** to unfold the gear on the current assembly. **[** and **]** switch between stage layouts. Drag the time slider, press **Space** to pause or play and **G** to reverse. **P** toggles the dotted paths of the feet and wheels facing you. Amber dots show the part of the path beyond the travel limit.

At full extension, **Support footprint** shows the stage from above. Fixed wheels show it immediately. In the Plane Hangar the view uses the runway seating angle, with the nose up the screen. In the VAB the craft stands upright. Blue dots mark the feet or tyres touching level ground. Hollow circles mark raised ones. The gold mass marker should sit inside the outline. A positive margin is the distance to the orange tipping edge. A negative margin shows how far the mass line has crossed that edge. Edge labels give the stage part number and a letter for each foot or tyre on it. Press **F** or tap **Dry tanks** to compare without propellant. This preview checks static balance only. It cannot predict gear strength or a safe touchdown.

The preview pauses at first contact. **Show limit** returns to that position. **Edit part** selects the obstructing copy with the Translate tool. **Esc** returns to the bay. This check uses the unloaded shape and leaves the design alone. In flight, a powered joint can move a foot, wheel or obstacle. The gear checks the remaining stroke in its current direction after each joint movement, stage separation or change to the contact shapes. A blocked actuator continues when its path clears. Elastic flex can still change the actual gap.

Fit **Swift gear** for a single runway wheel or **Condor gear** for a heavy twin. The axle swings through 103° about a bearing just inside the skin. Leave room towards the tail for the folded wheel. Rotate the mount 180° about its outward axis to fold towards the nose. The travel check assumes space inside the host and checks the tyre, axle and strut against neighbours and moving gear. Runway starts require full extension. Pad launches start with gear stowed. In the wind tunnel, **G** compares drag and heating with the wheels up and down. Fixed wheels stay extended.

In the [wheel clearance example](examples/wheel-fit.craft) the tyre clears the small tank at both ends of its travel but catches the inner wall at 0.659 s. Choose **Edit part** and move the tank farther out, then press **H** to check again. To see first contact, run `cargo run -- --capture target/wheel.png bay --craft examples/wheel-fit.craft --legs 2.4`.

For a repeatable example use [this lander with a side tank](examples/gear-fit.craft). The feet stop 1.42 s into a 2.4 s stroke. Switch to stage 00 to see them clear the tank after separation. To render the contact, run `cargo run -- --capture target/legs.png bay --blocked-legs 2.4`.

In the VAB, choose **Load → Examples → [Reach Gear](examples/reach-gear.craft)** and **Debug → Earth orbit**. Press **G** with the ram at **0%**. The legs stop against the side tank and the panel reads **BLOCK**. Click **100%** on **Reach** below the gear controls. The feet finish deploying as the tank moves away.

Wait for Reach to finish, then click **0%**. Once the ram returns, press **G** to raise the feet. This time they catch on the other side of the tank. Set Reach to **100%** again and watch the legs finish folding. Pressing **G** at either stop reverses the command.

## Compare aerodynamic loads

Choose **Aerodynamics** for stock parts such as the **Skyhawk wing**, **Cub rudder**, **Archer stabilator** and **S-IC fin**. Their sizes and initial control settings follow their stock presets.

For planform experiments, open the hangar and choose **Load → Examples → Dove Jet** to load the [Dove Jet](examples/ducted-jet.craft). Right-click a wing or stabilator panel and change **Span** (0.25–12 m), **Root chord** at the base (0.20–6 m), **Tip chord** (0–6 m) or **Sweep** (−60° to +60°). Positive sweep moves the tip aft. Equal chords with zero sweep give a rectangle. Set the tip chord to zero for a triangle.

Choose **Fixed** for a rigid wing, **Movable** to rotate the whole panel, or **Aileron** to hinge the outer trailing edge for pitch and roll. For a separate panel choose **Aileron** from Aerodynamics. Aim at the rear 30% of a fixed wing to follow its trailing edge. Hold **Option / Alt** to place on the skin instead. Right-click the new control to shape it or adjust its span. Ailerons work with stock and custom sections. Use **Q/E** in flight. A mirrored pair moves in opposite directions while the main wings stay put.

**Hinge travel** checks each copy from neutral to 15° in both directions. Use **−** and **+** beside the stage name to inspect a different layout. Hover over either direction to see its first contact. In the [hinge clearance example](examples/hinge-fit.craft), the second elevon reaches the PSLV rail at −6.55° on the pad. Choose **Stage 00** to see the full travel once the rail is gone.

The preview moves one panel at a time against stationary neighbours with the gear stowed. It checks the space occupied by the panel's contact boxes, including the skin thickness. An uncertain result shows how far the check reached. The warning leaves the controls and launch sequence unchanged.

For a turboprop runway flight, follow the [Caravan pusher walkthrough](examples/caravan-pusher.md).

Linked copies change together. Area and dry mass are shown per panel. Stock sections keep the preset thickness. Changing the section preserves mass per square metre. **Reset** restores the starting preset. The craft file stores panel geometry and gimbal settings. See the [planform model](benchmarks/air/README.md#configurable-wing-planforms) for the effect on lift, drag and torque.

### Design an airfoil

Right-click a placed wing or control surface and choose **Design airfoil**. Start with **Symmetric**, **Cambered** or **Thin wedge**. Drag a blue upper point or green lower point up or down. Use the slider and **− / +** for fine changes. Each step is 0.1% of the local chord. **Flip** reverses the camber. The gold dashed line shows the mean of the two surfaces.

- **Angle sweep** compares lift and drag from −24° to +24° at a fixed Mach number. Set Mach 0.30, choose **Cambered** and move over zero incidence to see the lift from camber.
- **Mach sweep** holds the angle fixed. Compare the thin wedge with the cambered section near Mach 2. Solid lines show the draft, dashed lines show the stock section on the same planform and red shading marks predicted stall.

The [lift model](benchmarks/air/README.md#custom-wing-sections) changes automatically with the airflow across the leading edge. Sweep can keep that flow subsonic even above Mach 1. **Pitch Cm** measures how strongly the section tends to turn nose up or down about the displayed chord position. The reference moves from 25% to 50% chord as flow across the edge becomes supersonic. Try **Flip** on a cambered section at zero incidence. Even at Mach 2 a cambered section can produce a pitch moment with no lift.

The plots estimate one panel in straight flow. After applying, use **Wind → Loads → Pitch moment** to check how the whole aircraft trims.

**Apply** or **Enter** updates all linked copies in one edit. **Esc** cancels. **Z** undoes an applied edit. **Edit airfoil → Restore stock** keeps the planform and control setting. Save the design to keep your section.

### Optimize a Mach range

In **Design airfoil → Optimize**, set **Min Mach** and **Max Mach** between 0.05 and 5.00 and the angle from 1° to 8°. Pick a goal and click **Run search**. Try Mach 0.20–0.60 at 2°, then raise the upper limit first and try Mach 1.80–3.00 at the same angle.

- **Panel L/D** quickly searches for the best average lift-to-drag ratio of this panel alone. The dashed line shows your starting draft.
- **Aircraft L/D** is available on attached wings. It tests each shape on a copy of the whole aircraft with linked panels installed. It uses your launch configuration at 10 km with the fuel you loaded, gear up and controls neutral. The angle applies to the aircraft. The search runs in the background. Use **Stop search** or edit the section to cancel. A result must beat the aircraft currently in the hangar, shown by the dashed line.

Both searches check the endpoints and every 0.05 Mach in between. Candidates must produce positive lift without stalling at every sample and reach at least 6% chord thickness at 25% or 50% chord. Hover over the graph to compare the solid result with its reference. Changing the target, switching goals or choosing **Revert** restores your starting draft. Dragging a point makes the edited section your next starting draft.

Choose **Apply + Wind** to install the section and compare the complete aircraft. The tunnel opens near the middle of the shaded target range at your design angle. The dashed curve shows the aircraft before installation, including its original stock sections if applicable. Drag **Aircraft L/D** to sample a speed or use the Mach slider to go beyond the graph. **Mean L/D change** shows gains and losses below, within and above the target over the speeds plotted. The **Change** row shows lift, drag and pitch moment for the installed aircraft minus the previous aircraft at the cursor speed. Negative drag change saves drag. Positive pitch change turns the nose up. A section can improve its own L/D while reducing aircraft lift and increasing the need for trim.

**Apply** followed by **N** gives the same comparison. The graph disappears on stages without that wing. It stays available until the next assembly edit, undo or reload. Craft files save the finished shape. The range and comparison are temporary editor settings.

### Test the whole vehicle

Press **N** or click **Wind** beside the balance controls. The wind tunnel uses the current craft and the same cold-skin forces and heat input as flight. Switch stage layouts with **[** and **]**. Pick **Ascent**, **Sonic** or **Entry**, or drag a slider and scroll over it for fine changes. **G** tests the endpoints of the landing gear stroke.

- **Loads** plots the selected force, moment or heat input against angle of attack. Drag the plot to change the angle.
- **Mach** holds the angle fixed while you drag the speed plot. Drag divided by dynamic pressure gives drag area in m². The gold band highlights Mach 0.8–1.2. Switch the scale to reach Mach 10. Above Mach 1 the dashed [Mach angle](https://www.grc.nasa.gov/www/k-12/airplane/machang.html) guide shows a slice through the ideal cone of a small disturbance at the tip. Actual shock locations depend on the shape. With a Needle, Swift or liquid-fuel fuselage, hover along the lower plot to compare the nominal hull area with the area including wings. The axial area penalty at Mach 1.05 contributes to the total drag.
- **Frame** applies the selected air loads and fuel level to the free-flight structure. Check the most heavily loaded connection, pin a part to see its displacement and rotation, then try a different **Frame** gauge in the assembly. Arrows enlarge the deflection of each part center. The bars reach 100% at first yield. This static test excludes engine thrust, vibration and accumulated damage.

Try **Spear Mach 2** in the hangar. In **Wind → Frame**, leave the gear up, altitude at 10 km and fuel at 100%. Set 3° angle of attack and Mach 2. The main wing fitting reaches 86% of yield. Return to assembly and lighten the 4.5 m **Spar fuselage** under the wings from 175% to 50% **Frame**. Repeat the test. This saves 398 kg, but the wall now exceeds first yield. At Mach 1.05 the lighter structure stays below yield. [Compare the three frame settings](tracker/42.md#spear-frame-tuning).

Open **Wind** on the Dove Jet in the hangar and drag **Pitch command** through zero. The **Archer stabilator** panels pivot with the command while the **Skyhawk wing** panels keep their incidence.

To try both kinds of control together, choose **Load → Examples → [Dove Jet Roll](examples/aileron-jet.craft)**. Press **N**, set **Angle of attack** to zero and select **Roll moment**. Drag **Roll command** from −100% to +100% and watch the bank torque reverse. Pin a **Skyhawk wing** to see its aileron angle. **Roll angle** changes the plane of the airflow test.

In flight, engine gimbals turn at up to 120°/s and control surfaces at up to 360°/s. A 5° gimbal and a 15° fin each take about 42 milliseconds to reach full travel from neutral. Releasing the controls returns them at the same speed. With SAS on, the controller can steer them through neutral to brake a turn. The wind tunnel shows the settled angle.

Right-click a steering engine in flight. **Tilt / target** shows the nozzle angle and its commanded angle, both measured from the mount. **Gimbal** shows the turn left in amber, including changes of direction. For example, one tick into a reversal from +5° to −5°, the tilt is 3° and the nozzle still has 8° to turn. Staging or loading a flight clears the command until the next steering step.

Right-click a control surface in flight to see its signed deflection. **Target** shows the angle requested on the last steering step. **Hinge** shows the travel left in amber and turns green at the target. Both readings clear after staging or loading until the next step. **DATA** shows the first four control angles and the largest deflection across all working controls. **STALL** appears automatically when a wing or fin stalls.

Select a measurement in **Air Loads** to plot it for angles from −30° to +30°. Drag the graph to sample an angle. Red shading marks predicted fin stall. **Part forces** draws a vector at each physical part. **Heating** scales the markers by heat input. Click a copy to pin it, use the arrows to cycle through all parts, and click **x** to clear the pin. Right-drag to orbit. **N** or **Esc** returns to assembly without changing the craft.

The display assumes steady flow over the undeformed shape, a 288 K skin and a uniform fraction of the selected stage's starting propellant. The moving streaks show air direction only. The graph describes the game model. It does not establish real-world aerodynamic or thermal accuracy. Use `target/release/astral-explorers --capture target/tunnel.png bay --wind` for a still frame.

Run `cargo run --release --example wind_tunnel > target/wind.csv` for the default design or add `-- path/to/design.craft` before the redirection. The [exporter](examples/wind_tunnel.rs) samples each stage layout at 10 km over Earth, with its starting propellant, stationary controls and a 288 K skin. It sweeps Mach 0.3, 0.8, 1, 1.2, 2 and 5 at −20° to +20° in 2° steps. Stage indices count down to zero.

Positive incidence tilts the nose toward local +X. A negative pitch slope near zero indicates a restoring response in this plane. The derivative uses ±0.05°. Multiply Reynolds number per metre by the chord in metres. Absorbed power is the instantaneous rate on a cold vehicle. Each row is marked as a game extrapolation. The fin and heating curves have no matched flight or tunnel calibration.

## Follow the craft

Press **P** or click **Pause** in solo flight. In the pilot view, press **7** or tap **Step 1 tick** beside **Resume** to advance once and stay paused. The pause controls show fractional seconds so you can see short steps. Each press runs one ordinary 1× tick (up to 1/60 s), including any earlier stop. Release the key and press it again for another tick. **P** resumes normal flight.

For slow motion, press **9** or tap **Slow 0.1×** above **Resume**. It requests about six ordinary ticks per second and stays paused between them. Short collision steps or a busy computer can make it slower. Press **9** again or tap **Stop 0.1×** to hold the scene. **7** stops slow motion and steps once. **P** resumes normal flight. Opening help, the map or the menu, losing focus or changing warp also stops slow motion. A saved flight always reopens with slow motion off.

If the impact flash blocks your view, press **8** or tap **Hide flashes** above **Step 1 tick**. You can rotate the camera, zoom and step with the flashes hidden. Press **8** again or tap **Show flashes** to restore the effect at the current instant. Resuming flight also restores flashes.

Select **1×** first if warp is set higher, even when a limit has slowed it to 1×. Finish or cancel a trip to a maneuver node before stepping. At the node, resume normally and pause again. A wreck can still move while debris, leaks or another ship keep the simulation running. Stepping stops when the ordinary clock would stop. The menu, map, help, EVA, debug camera and LAN sessions have no step control.

Right-drag or use the **arrow keys** to orbit the craft, even while paused. Left-dragging open space also works. Scroll or hold **+** or **−** to change distance. Hold **Option** on macOS or **Alt** on other keyboards while zooming to change the field of view instead. Middle-drag to look off center. Double-click the middle button to recenter the lens and restore its 60° field of view. **C** or **backtick** resets the flight camera to Auto.

Press **V** or click the camera name to cycle modes. As the frame changes, the view keeps its bearing while the horizon rolls into place.

- **Auto** uses the local horizon near the ground and frames both craft during a close rendezvous. A bound orbit switches to Orbital when periapsis is above zero altitude and pressure there is below 0.01 atmospheres. On an escape trajectory, the switch happens above half the body’s radius in altitude.
- **Free** keeps the local horizon level.
- **Orbital** keeps a fixed direction in space with north up. Manually selecting it below 2 km above terrain takes you to Chase.
- **Chase** follows the target or the heading of the velocity shown on the navball. Without a target, it stops tracking heading at low speed or during nearly vertical motion.
- **Locked** follows the craft’s attitude, including roll.

The camera follows the center of mass and eases toward the remaining vehicle after separation. A ring marks the craft at planetary distances. The flight and map cameras keep separate settings.

## Fly the debug camera

At the space center or in flight, press **Esc → Debug → Free Cam**, then close the menu. You start at the same position, orientation and zoom, including when you open Debug from the flight map. The **Free** option in the **V** cycle still follows the craft. In Free Cam the movement keys control the camera and **P** still pauses or resumes a solo flight.

- **W/S** fly forward and back, **A/D** strafe, **X/Z** move up and down, and **Q/E** roll left and right. These directions turn with the camera.
- Drag with either mouse button to keep the point you grab under the pointer. The **arrow keys** turn the view too. Click **First Person** to look around by moving the mouse without holding a button. **Esc** releases the mouse and leaves Free Cam on.
- Starting speed follows your zoom. You travel about a quarter of the visible height at the original focus each second. Scroll or hold **+** or **−** to adjust it. Hold **Shift** for 10× speed or **Ctrl** for one tenth. For a crash site, press **1** for 1 m/s. **2**, **3** and **4** set 1 km/s, 1,000 km/s and 1 AU/s.
- **M** shows or hides craft and celestial orbits without moving the camera. In this map, **J** releases the mouse and opens **Jump**. Pick a world, use **[** or **]** to cycle through them, or choose **System** for the whole solar system. Each jump frames the destination and resets speed for its scale.
- On a touchscreen, drag to look and hold the bottom buttons to fly, roll or change speed. Choose **Exit Free Cam** to return to the usual view.

## Fly Split Ridge

The [fork in the ridge](benchmarks/terrain/split-ridge/README.md) is 5 km east and 5 km south of the space center. Leave the runway heading east. Circle over the port until you can clear both shoulders at 1,200 m above sea level, then turn southeast. Approach from the northwest and follow the gully left of the middle spur for the lower pass, or take the higher right branch. The saddles are about 810 and 840 m above sea level. Watch the altimeter for clearance above the rising ground.

To scout with [Free Cam](#fly-the-debug-camera), press **C** at the space center to reset the view before you enter. Hold **↑** for about 0.2 seconds to level the view, then **→** for about 2.4 seconds to face southeast. Press **2** for 1 km/s. Hold **X** for about a second to rise, then **W** for five seconds. Hold **Ctrl** to slow down at the fork. Drag to aim into either branch.

## Read the instruments

Press **Esc** at the space center or in flight to open the pause menu. **World** at the center and **Flight** in the cockpit contain the actions for that location. **Graphics** controls clouds, terrain, exhaust and heat lighting, heat distortion and UI scale. **Debug** holds the two force overlays, frame statistics and Free Cam. You can set the overlays and statistics before launch at the space center. Press **Esc** to close the menu.

**Exhaust & heat lighting** lets flames, incandescent parts and explosion flashes light the hull, pad and nearby ground. It defaults to on. Set `ASTRAL_EXPLORERS_LOCAL_LIGHTS=off` to start with it disabled, including for captures.

**Heat distortion** bends the background around hot exhaust in air. It defaults to on and needs an extra scene-color texture and a second render pass when active. At high resolution or on bandwidth-limited GPUs, try switching this off first. Use `ASTRAL_EXPLORERS_HEAT_DISTORTION=off` to disable it at startup.

**Terrain** controls how far away you can see fine surface detail in flight, on the map and on Rover Track. Choose **Low** (1.2°), **Medium** (0.8°), **High** (0.5°, the default) or **Ultra** (0.35°). For startup or captures use `ASTRAL_EXPLORERS_TERRAIN=0.35 cargo run --release`. Cloud quality is independent.

To set the starting cloud quality, use `ASTRAL_EXPLORERS_CLOUDS=fast cargo run --release`. The values `off`, `fast`, `balanced` and `high` also work with [captures and frame profiling](benchmarks/frame/README.md).

Interactive rendering runs without a software FPS cap or display synchronization. Actual throughput depends on the GPU and available drawables. Hidden windows stop requesting frames. Physics runs on a dedicated 60 Hz clock, including when drawing slows or the window is hidden. In solo flight, use **P** or the flight menu to pause. Losing keyboard focus releases the stick and throttle keys. Keyboard and instrument commands are applied in order. Each frame uses the most recent completed state for the vehicle, debris, map and gauges. Headless missions and single-frame captures use the same tick logic with explicit durations.

The **Frame Stats** panel appears beside the warp clock in flight and on the map. **FRAME** and **PHYS STEP** show the average, p95, p99 and maximum in milliseconds. FPS and frame times use the last 120 intervals between render callbacks. Physics times use the last 120 individual simulation ticks on this machine, including substeps. The panel refreshes about four times a second. If no physics step ran since the last refresh, the physics column shows dashes and starts fresh when stepping resumes.

The fixed amber sight on the **navball** shows the nose. The green velocity symbol is a circle with a dot for prograde or a cross for retrograde. Blue is sky, brown is ground and the red meridian points north. Click the speed display to cycle through automatic, orbital, surface and available target references. A green light marks automatic selection.

In **Auto**, the navball switches to **Orbit** above about 102 km on Earth and back to **Surface** below about 98 km. Between those altitudes it keeps the last automatic choice. The 180 km Earth shortcut starts in **Orbit**. Near a high summit, Auto also returns to **Surface** below 950 m of local clearance and waits for 1 km before switching back.

On other worlds the switch to **Orbit** happens at 80% of the modeled atmosphere's height or, on airless bodies, 1% of the radius with a 1 km minimum. The switch back to **Surface** happens at 95% of that altitude. On the Moon that works out to 17.37 km up and 16.51 km down. All heights are measured from the body's reference radius.

The **SAS** switch sits above the direction buttons in both views. Hover over a symbol to see its name. Green holds prograde or retrograde, pink holds normal or anti-normal and cyan holds radial out or in. These directions follow the selected speed reference. **UP** points along the local vertical even on a steep climb. Selecting a direction takes control from the mission pilot and leaves the throttle in your hands.

The gear panel beside the altimeter shows gear position and travel, tilt and lateral speed in flight and on the map. Click **Gear** or press **G** to toggle the landing legs and folding wheels.

The white **Stability** button holds the current nose direction and roll in inertial space. The blue **Maneuver** button points along the selected node’s planned velocity change. It lights up when selected and follows edits to the plan. Fly the burn yourself. The last direction stays available after node time so you can finish the burn. If the selected burn becomes unavailable, SAS switches to Stability. A grey button indicates there’s no reachable burn with a direction.

In flight, the readout below the warp controls shows the current orbit’s apoapsis, periapsis, inclination and period. A countdown appears for each apsis the unpowered forecast reaches before impact or a change of primary. Dashes mean there is no such event on this segment. Violet marks a change of sphere of influence. Red warns of predicted surface contact.

The **Maneuver** gauge sits to the right of the navball in both flight and map views. It shows the selected node, time to or since the node, and remaining velocity change. **Est. burn** assumes full throttle and no staging. **Start in** centers the burn on the node. **Late by** measures time since that suggested start. **Stage limit** means the current stage cannot supply the full impulse. Click the red **×** to delete the selected node.

The gauge starts tracking engine thrust one minute before the suggested start. The green arc drains as you burn toward the planned velocity change. Burning off-axis or overshooting can increase the remaining amount. **Burn left** estimates the remaining full-throttle time. The dashed map prediction applies the remaining velocity change at the node, or immediately if the node time has passed. The stored plan and steering cue stay unchanged. Editing or switching nodes or reloading a flight starts a fresh measurement.

The perspective map and flight instruments show a **coast with the engines cut now**. The coast starts in cyan, with later patches in violet. The maneuver plan uses amber dashes. When the map follows a parent body, segments around its children turn mint green. Planned segments keep their dashes. For example, the Earth view labels the lunar turning points **Moon Ap** and **Moon Pe**. Lines fade in the direction of travel. Behind a planet or moon, orbit lines and maneuver dashes drop to one fifth of their usual opacity and lose their outlines. Triangles mark apsides and a red cross marks predicted contact. An arrow pointing into a ring marks an encounter. An outward arrow marks escape. Each ring takes the incoming segment’s color. Hover to see the body and time of the crossing. The map first opens on **Self** and keeps the craft centered through burns, rotation and zoom. Press **M** twice to check flight and return to the same map view. **Trajectory** fits the forecast. Right-click any world and choose **Focus View** to center that body. A predicted impact during a guided flight may disappear as the pilot burns. The map includes no future pilot commands. In air it holds the current attitude, angular rate and fin setting constant.

**Parent Orbits** is the default. Focus on the Moon during a transfer from Earth and the Earth portion stays centered on Earth’s current position. The lunar portion stays centered on the Moon. A gap between the two shows how far Moon travels before the crossing. Matching arrows mark where the path stops and resumes. Hover either arrow to highlight both, or right-click either to pin the shared event. The flight itself is continuous.

Click **Parent Orbits** below the zoom controls to switch to **Rotating Frame**. The view uses the focused body’s orbital plane and orbital period. Earth and the Moon stay fixed relative to one another while you trace the transfer through the encounter marker. Click again to return to **Parent Orbits**. Flight saves remember this choice. Both views use the same predicted flight, burn times and velocities.

**Self** and **Trajectory** use the craft’s current primary. Focusing a maneuver uses the primary at the burn. To inspect the arrival, right-click Moon and choose **Focus View**. The camera fits the first predicted pass, including the maneuver preview and any capture orbit. Editing a burn keeps the zoom steady. Solid outlines mark a moving body’s predicted position at a crossing or impact.

In **Focus View**, the map panel shows the first future pass at the selected body. **PLAN** uses the orbit after the last planned burn in that pass. **COAST** shows the unpowered encounter when no burn affects it. **ENTRY** counts down to the change of primary. A predicted **IMPACT** takes its place. Select **Self** to return to the current orbit.

**Right-click** an **Ap** or **Pe** marker, its label or instrument row, an impact, an encounter or escape marker, or a point on the trajectory to pin its readout. Pinned readouts stay slightly grey, update as you fly and can be combined. Right-click the marker or the card again to unpin it. Right-click a **Closest Approach** row to keep the corresponding pair highlighted.

Hover the red **Impact** cross or its label to inspect the site at arrival. **Craft alt** and the land or liquid elevation beneath the craft use the same reference radius. Over liquid, the card also shows the bed elevation. Slope and **Floor spread** describe solid ground, including the bed. Spread is the difference between the highest and lowest of nine samples across a 10 m circle. **Shore** means the samples include both land and liquid. The survey can miss obstacles and narrow features between samples.

Hover **Ap** or **Pe** on any patch to read altitude and time to passage. Zooming out keeps a predicted periapsis at or above zero altitude visible together with its matching apoapsis. A lone apoapsis can still hide at small scales. Hover a map row to highlight the matching point if the path reaches it. A gold line joins a pair when its orbit has a fixed apsidal line in the selected frame. Perspective preserves this line even when the distances look unequal. Circular orbits have no unique apsidal direction. A burn or gravity transition ends the current segment. If atmospheric drag causes an impact before the planned low point, **Pe** still marks the maneuver’s geometric periapsis down to zero altitude. Its **CONIC ONLY** card shows the altitude without a countdown. The red cross marks predicted contact.

Right-drag or hold the **arrow keys** to orbit the current focus. You can also left-drag open space. Use the scroll wheel or hold **+** or **−** to zoom. These controls work while paused. In both views the arrows operate only the camera. Use **Shift** to raise throttle and **Ctrl** to lower it. A quick Shift tap takes effect on release. Both views wait 0.1 seconds for a shortcut such as **Shift+=** before applying a held Shift press.

Double-click a world, ship marker or maneuver node to center it. **Tab** cycles through your craft, reachable maneuver nodes, the target craft if present, and the worlds in orbital order. **Shift+Tab** goes back. Cycling past another node keeps the selected burn and steering cue. **Backtick** returns to your ship without resetting the viewing angles. Select **Self** to center your craft or **Trajectory** to fit its flight path.

Zoom out from even a very short arc to solar-system distances. When moon orbits become too small to resolve, the map hides their individual labels. A gold ring marks the planetary system containing the craft. The scale bar measures distance in the plane of the camera pivot. Click **Reset** to restore the default camera and follow your craft.

To watch an eclipse, focus the map on Earth or the Moon and turn toward its sunlit side. The largest visible globe shows the shadow crossing its surface. The first solar alignment comes about 10 days and 17 hours after the start of the simulation. The Moon passes through Earth's shadow about 25 days and 13 hours after the start. The [eclipse example](benchmarks/sky/eclipse.md) captures both events at full resolution.

For a first manual landing, let guidance handle transfer and most braking. Click **Pilot** to take over once the descent is stable. Deploy the gear early, level the feet and aim for less than 6 m/s down and 4 m/s across. Rotation adds to the speed of each contact point. A single foot can strike hard while the center is moving slowly. The pilot is tuned for an equatorial launch and may miss after a late takeover or a substantial design change.

## Plan a maneuver

1. Open the map with **M**. Press **P** to plan with the clock stopped. Click a trajectory to place a node, or click an **Ap** or **Pe** marker or label to snap to that event.
2. Drag the numbered center along the incoming path to change the burn time. Pull the green handles for prograde or retrograde, pink for normal or anti-normal, and blue for radial out or in. Hold a handle away from where you grabbed it to keep adding velocity, even while paused. Pull farther for faster changes. Return to the starting point to stop, push through it to reverse, or release to keep the new value. The six symbols match the navball. The handles follow the orbit in 3D and spread apart when viewed end-on. The left panel also accepts horizontal drags, scrolling and **−** / **+** adjustments at the selected step size in seconds or m/s.
3. Click the dashed path to plan another burn. Select a node by its number or the panel arrows. **N** toggles a close view of the selected maneuver. **Right-click the numbered center** to switch the handles to **−1 orbit**, **+1 orbit** and **Delete**. Right-click again or click away to dismiss. A shift keeps the burn components and uses the incoming orbit’s period. A grey button means the shift would enter the past, cross another burn or leave the available uninterrupted vacuum orbit. **Remove** and the **Delete** key also work.
4. Choose **Warp to Burn** to pause at the start shown on the **Maneuver** gauge, half the estimated full-throttle burn time before the node. The game uses the estimate at the moment you click. The button is grey if the node is outside the forecast, the current stage cannot finish the burn, the start has passed or the gauge shows **Burn left**. **Warp to Node** pauses at the node itself and also works for a time marker.
5. Both choices cut throttle, disarm RCS, release the mission pilot and use the fastest rate the fleet allows, up to **1,000,000×**. **Cancel Warp**, **Space** or an edit to the plan interrupts the trip. At arrival, press **P** or **Space** to resume at 1×. The blue navball cue shows the planned burn direction. You apply throttle yourself.

Planning changes neither fuel nor velocity. The preview applies instantaneous velocity changes, while actual burns take time and require manual steering and throttle. Fly the nodes in order. Warping directly to a later node skips any earlier burns. Forecasts stop at impact, four changes of primary or the simulation work limit.

## Scale and simulation

The [world catalog](src/system.rs) uses real mean radii, masses and orbital distances. Earth has a 6,371 km radius, a modeled atmosphere up to 150 km and an equatorial speed of about 465 m/s. The Moon has a 1,737 km radius and orbits 384,400 km from Earth's centre. Earth’s equator, the Moon’s orbit and Earth’s orbit around the Sun share a plane, so an eastward launch can reach the Moon without a plane change. The orbits are circular. The [terrain atlas](content/terrain/README.md) covers all 21 solid worlds. It combines elevation surveys, shape models, estimates from photographs and procedural detail. Clouds and ring bands are procedural. See [world scale and sources](design/worlds.md) for the physical inputs and gameplay assumptions.

The simulation advances three-dimensional unpowered vacuum coasts from a fixed Kepler epoch and switches to a moving primary at a sphere crossing. Atmospheric drag uses co-rotating air. Burns and drag use numerical integration. The vehicle stores angular momentum in inertial coordinates. Steering, SAS and the mission pilot share limited wheel and engine torque. Fuel depletion and staging change the center of mass and body-axis moments of inertia. Off-center thrust produces torque. Each part contributes a rotated cylindrical inertia tensor. The attitude controller, ground impulses, structural loads and separation all account for products of inertia.

Each part samples its own air-relative velocity, including spin. Axial pressure and transverse flow act independently. Drag rises around Mach 1 and levels off in hypersonic flow. The game uses an authored temperature profile and pressure multipliers. `Flight::air_data` reports center-of-mass Mach, dynamic pressure, incidence, temperature and Reynolds number per metre in air. Live flight and trajectory previews use the same atmosphere and force law. Adjacent axial faces shield one another over the area they share. An offset tank exposes a shoulder, shifting pressure and heating to the uncovered area. Flex and separation refresh that exposure. In crossflow, nearby columns can shelter different parts of the same sidewall. Each overlap counts once at the strongest local shielding. The uncovered area sets the remaining load and its center of pressure. The tapered pod and booster noses have lower drag than blunt exposed faces. Side area, uncovered shoulders, deployed gear and exposed engine bases still contribute. Each separately mounted wing or fin samples local airspeed and incidence at two stations along its span. Control surfaces turn up to 15° in either direction. Lift falls and drag rises as flow separates. In atmospheric flight the strip below the altimeter shows **Mach**, dynamic pressure **Q** in kPa and **AOA**, the total angle between nose and local air-relative velocity. Reduce incidence or control throw to recover from a stall. The fins have no authority in vacuum. The coefficients are game tuning, with immediate stall and recovery.

Each firing rocket bell produces a main flame and a surrounding shock envelope. The envelope widens as ambient pressure falls. Mach diamonds appear when the nozzle exit pressure differs from the surrounding air. They fade downstream and disappear in very thin air. In vacuum, the short bright region near the bell opens into a dimmer fan. The Saturn V’s F-1 engines leave a turbulent orange plume, Merlins have a narrower pale core and the hydrogen upper stage burns faint blue. Dry jet engines leave a short, nearly transparent wake. Thrust, nozzle direction and local pressure come from the simulation. The visible colors and spread are approximations.

With **DATA** on, **HOTTEST PART** reports the hottest region on any surviving part in kelvin. From 450 K the label changes to **HEAT** and names the part. At 80% of its limit the reading turns amber. With DATA off, an urgent **HEAT** warning names the part closest to burnout. Right-click a part in external flight to inspect **Peak / limit** and **Conductivity** in W/(m K). When its hottest and coolest regions differ by at least 1 K, **Min / mean** also shows the coolest region and the part average.

Each part has eight regions that rotate with the hardware. Entering nose first heats the forward half. A half roll in a crosswind exposes the opposite side. Above 800 K the hot surface begins to glow, shifting from dull red through orange to white. A shield can glow while the rest of the capsule stays dark. A burned-out part stays darkened as it cools.

Each exposed surface absorbs some of its local drag work. The fraction rises in thin air and at narrow leading edges, falls as the skin approaches its local airflow recovery temperature and never exceeds 40%. Sheltered surfaces receive no direct heating. Heat spreads through the part and across its fittings according to their conductivity. Hot spots cool by radiation and atmospheric convection.

A single region reaching its limit can burn out the part. The red strip tracks irreversible heat damage on the worst surviving part. Released hardware keeps its temperature distribution and accumulated damage. It continues to heat, cool and exchange energy across surviving connections, even after further breaks. `Flight::part_heat` and `Debris::part_heat` read the individual stores in current physical order. **BURNED OUT** identifies the failed part. Its engines stop, failed tanks stop feeding engines and burn or vent their contents, gear sticks and fin servos return to neutral. Intact equipment stays usable. If the last capsule fails, the vehicle continues under physics with no pilot input. These limits and heating rates are tuned for gameplay.

The **Structure** miniature shows your current craft in Pilot view, including changes after staging and breakup. Click its header or press the semicolon key to fold or reopen it. High loads, damage, fin and heat warnings keep it open. **DATA** also opens it while detailed readings are on. Circles mark mounts, squares mark struts and diamonds mark welds. A connection turns amber at 75% of yield. A second red ring marks yield or overload. A pink underline marks permanent wear and a slash marks a jam. The heading changes to **Vehicle Damage** when a part is damaged or lost. The loss count and last fracture appear separately from the surviving parts.

Drag inside the miniature to turn the model left, right, up or down, even while paused. **Reset** in its header restores the original angle and fits the whole craft. Right-drag and scroll still control the flight camera.

New damage brings the affected part or connection into close-up, then the view pulls back to the angle you chose. Pause to hold the close-up. In a solo flight at 1×, press **7** to advance one tick at a time. Dragging takes over the angle and starts the pullback when flight time advances. A high load alone leaves the view still.

**Live** shows the selected connection’s current load as a percentage of yield. **Wear** stays after unloading. The display follows the highest live load unless you select a connection or the view follows a newly damaged joint. Hover or tap a marker to inspect it. Press **[** or **]** or tap the left or right half of the reading to cycle through mounts, struts and welds. Tap empty glass to clear your selection. If more damage rows are available, click a row or press **N** to see the next group. Try `--capture wren.png runway --craft examples/wren-trainer.craft 4` and `--capture impact.png nose 0.12`. Add `--data` for the full readings.

Choose **Menu → Debug → Structural Loads** to see live connections in flight. Circles mark mounts, diamonds mark welds and squares at the midpoints of braces mark struts. Hover a strut to see the axial push or pull. Green changes to amber at 75% of yield and red at 100%. The gold ring follows the most heavily loaded joint. When all joints are below yield it gives priority to the tank pair carrying the most compression. Hover the opposing arrows to inspect a gap or contact. **LOOP** traces an alternate structural route in blue while it survives. Hover over a connection to inspect its fitting, wall, force, torque and damage. **JAM MARGIN** shows remaining permanent travel before seizure. A red slash marks a jammed engine or gear mount, even after unloading. The graph keeps 12 seconds of peak readings sampled from visible flight frames. The red line marks yield. Pause to inspect the craft or use `cargo run --release -- --capture target/loads.png flight 42 --loads` to reproduce the view.

With **Structural Loads** on, amber squares mark permanently deformed parts of the active craft. Hover one or click **Next** to move the brackets. The **Crush** panel shows how much shorter and narrower that part became and, for custom engines with integral fins, how many fins bent or folded. On the **Debug** tab, **3** toggles structural loads and **4** toggles air forces.

Choose **Menu → Debug → Aero Forces** to see red drag arrows and blue lift arrows. Arrow lengths use a shared square-root scale for the visible frame. A dot in a circle points toward you and a cross points away. The panel shows net forces until you hover over a part center to inspect that part. Lift includes all force perpendicular to airspeed. You can combine the overlays. With **Structural Loads** on, short lines connect the offset drag arrows to the part centers. Add `--aero` to the capture command above to show both.

**Drag area** divides drag by the dynamic pressure at the mass center. **L/D** uses the magnitudes of the selected lift and drag. In a bank this includes sideways force, while the wind tunnel measures signed lift in the chosen plane. Above Mach 1 the gold dashes trace the outline of an ideal Mach cone from the tip. Turn the camera to see it side-on. Looking along the cone or zooming far out hides the outline. **Cone** gives its half-angle. [Actual shocks depend on the shape](#test-the-whole-vehicle).

**JOINT** shows the most heavily loaded attachment and its percentage of yield. The red strip records accumulated joint damage. Axial force, shear, bending and twist come from the location of engines, air loads and steering, the current fuel distribution and the craft’s spin. The simulation also solves for bending, twist, stretch and shear in the walls on both sides of a seam. `Flight::deflection` reports the motion of each physical part relative to the bulk craft. These positions drive ground clearance, contact, inertia, air loads and nozzle directions. Ideal delta-v uses the design alignment. A detached stage inherits its shape, spin, local vibration and remaining impact loads. Its walls and attachments keep responding to thrust, spin, air and contact. A second break can leave several independently moving pieces, each with its own share of fuel and any engines it can still feed. A heavy load can leave a permanent bend in a fitting or shell. **JAMMED** means the deformation has seized a mechanism. Seized landing gear stays in its current position. A seized liquid feed shuts that engine off without consuming or removing the fuel. A burning solid motor has no such valve. A worse overload can break the connection. Welds share loads, conduct heat and leave fuel circuits unchanged. An engine can lose access to a tank through a broken mount even when the tank stays attached. A broken seam sheds hardware only when every path to the rest of the craft is gone. Each disconnected group becomes a separate body. `Flight::cut_energy` records the strain energy dissipated at the opened connections. The remaining vehicle keeps moving, with the mass, fuel, thrust and contact shapes of the hardware still attached. `Flight::attachment_loads` and `Debris::attachment_loads` report the current elastic force, couple, wear and fractions of wall and fitting yield at each socket. The separate **LOAD** gauge measures acceleration in g. After a hard touch, the load enters the struck part over a 25 ms response time. While it travels through the vehicle, the simulation resolves bending inertia, damping, crew exposure and material limits at up to 1.042 ms per internal step. The contact solver changes bulk momentum once. The 25 ms duration is a gameplay estimate. When a vibrating part touches the ground or another vehicle, the solver uses the local velocity at each contact. The points on a component share one vibration amplitude during the impulse. Contact can draw from the existing internal kinetic energy. New loads enter through the finite pulse. The contact's actual mechanical loss limits how much work that pulse can do on the frame. Each vehicle receives half the loss at a mutual impact. A part's damage rating measures the severity of that same impact. `Flight::pending_work` and `Debris::pending_work` report the remaining pulse energy in joules.

**Crew strain** appears at lower right when acceleration at a capsule builds up over time. This includes turning, spin and the landing pulse. The crew shares one meter, driven by the most heavily loaded capsule. Above 5.5 g, strain rises with the square of the excess. A 40 g jolt lasting 25 ms uses about 30% of the meter. A steady 10 g fills it in about five seconds. These are game settings.

At 100% the crew blacks out. The stick returns to neutral and manual flight controls lock until strain falls to 25%. Existing guidance, SAS and throttle settings continue. **X** still cuts throttle. Strain decreases below 5.5 g, including while parked. A blackout never ends the flight. During EVA the pilot carries accumulated strain into the suit. Drag, opening loads and impacts act on the wearer. While holding onto a moving capsule, the pilot feels its acceleration. Uncrewed hardware has no pilot to black out.

The altimeter measures clearance to the lowest part or foot. The map propagates the center of mass and checks the footprint with the current attitude held fixed. In live flight the hull rotates during approach. Contact impulses act at the hull or foot, including friction and surface rotation. Damage starts above 6 m/s of closing speed for deployed feet, 2 m/s for bare hardware and 4 m/s for sliding. The work absorbed by each part determines the damage. A tilted craft can rock or fall. A landing needs stable support and 0.15 seconds of low motion at zero thrust. The pilot cuts power on contact. For a manual landing, press **X**.

A hard landing can buckle a rocket while leaving it in one piece. A straight engine-first hit can flatten the bell and then fold the tanks above it. The stack gets shorter as it slows down. Engine mounts and interstage fittings can also buckle or bend sideways. A crumpled engine can stay attached with its thrust disabled. A hard pull can still tear off the mount. Legs can collapse independently. Try `--capture landing.png crumple 0.05 --camera auto 1.22` for a 20 m/s impact. Use 0 and 0.35 seconds to compare the intact and settled rocket.

For a nose-first crash, run `cargo run --release --frozen -- --capture target/nose.png nose 0.12`. The capsule hits at 32 m/s. Its nose flattens and the tanks below it fold in sequence. A tank that runs out of travel ruptures. The contents determine whether it flashes, vents or simply stays crushed. Compare `nose 0` with `nose 1.6` for the intact stack and settled wreck. Add `--loads` to inspect permanent shortening.

For a side impact, run `cargo run --release --frozen -- --capture target/broadside.png broadside`. The eight-part stack hits the pad sideways at 16 m/s. Compare `broadside 0`, `broadside 0.10` and `broadside 10` to see the tank wall buckle. Omit the time for the ten-second view. Add `--camera auto 1.4` for a wider shot.

For custom engines with integral fins, a red cross on the flight panel marks a folded fin, a slash marks a locked servo and a solid red tape shows a stall. An amber line below a tape shows a partial fold. Hover a bent or folded fin to see the percentage of its folding travel used.

A damaged engine loses thrust in proportion to the damage. At 100% it stops firing. Each physical copy has its own condition, which persists through staging. Damaged hardware retains its dry mass until a mount breaks or the stage separates. Loss of the last command pod, total destruction or thermal failure disables pilot controls. The camera keeps following the remaining hardware. Running engines keep their command until they lose fuel or function, and the wreck can collide, break up and settle. Reset is always manual.

**Leaking tanks** lose liquid fuel and oxidizer in their remaining proportions. The leak rate rises with the square of the greater of impact or heat damage. At 50% damage a full tank drains in a minute. A solid charge stays in place until rupture. This also applies to released stages.

**Tank rupture** cuts the feed immediately. A hit taking a tank from less than 35% impact damage to 100% detonates its remaining usable mixture or solid charge. A tank that fails progressively or overheats burns more gently, emptying a full tank in 1.2 seconds at 1×. Unmatched liquids vent. Empty tanks cannot explode. Nearby hardware can be pushed, damaged or set off in turn. Direct ejecta reach up to 7 m in vacuum. Air adds a pressure pulse out to 16 m at sea level. Intervening hulls reduce the effect. These are gameplay distances measured from the tank center to the receiving surface.

**Visible damage** includes a pale jet at a leak, sparks behind metal sliding on pavement or rock, and tumbling fragments at a broken fitting or crushed part. Burning tanks trail flame. Detonations and high-energy impacts open with a bright, rapidly expanding spherical flash. The fireball follows and rises into smoke in air. In vacuum it expands and fades without smoke. The particles are cosmetic and the simulation tracks the surviving hardware.

To compare failures after a release build, capture a full tank hitting the pad at 34 m/s and a tank skidding across it at 25 m/s. The last two frames show the same skid at different times.

```sh
target/release/astral-explorers --capture target/crash.png crash 0.2
target/release/astral-explorers --capture target/scrape.png scrape 0.2
target/release/astral-explorers --capture target/burn.png scrape 1.23
```

**At rest**, craft and debris stay fixed to the rotating surface. A hull can rest on its side, on other hardware or afloat. Gear is optional. A collision, loss of support or a change to the ground beneath the hull wakes it. A floating tank also wakes when it loses mass. Time, electricity, cooling and leaks continue. A landed ship can use time warp up to **1,000,000×** when the rest of the fleet allows it.

The **LANDED** indicator appears at the top of the altimeter. Camera framing and flight controls stay the same. Open **Data** for touchdown speed and peak load.

Choose **Pilot** to resume a parked craft. Steering, thrust, moving the gear or staging resumes physics immediately. **Shift** or a drag on the throttle eases in power. **Z** commands full thrust. A heavy vehicle can burn fuel without lifting off. A pilot program can wait through touchdown and fire the engines later.

**Landing gear.** Press **G** while resting on the engine bell to raise the craft onto its feet. The motor slows under load. **EXT** and **RET** show travel direction and the lamp goes green at full extension. **HOLD** means the motor has stalled under the load. Use thrust to take some weight off the feet or press **G** to reverse. **BLOCK** means another part limits extension. All rings share the command. Press **G** to fold back or separate the obstruction to let the legs continue. The freed part still has to move out of the way. **JAM** indicates damage. On retraction the legs lower the craft toward its hull before folding clear. A slope or unstable load can still tip it. A foot can also push another craft. The four feet share the ring’s torque, so a heavy neighbour slows the drive. Released hardware keeps its last command. Before ignition the launch stand holds the stack upright and lets the legs move freely. Other craft can advance the shared clock while you wait.

Earth’s equatorial launch site sits on a fictional island in the Gulf of Guinea. Its local hills blend into the mapped seafloor. Regional rainfall and latitude shape deserts, savannas, plains, forests and tundra. Glaciers cover both poles. Ice over the ocean is visual and leaves the water physics unchanged. Trees are scenery with no collision. Nearby trees use simple meshes. At a distance the renderer selects one of eight baked views for each of four tree types. Farther out, only the canopy color baked into the ground remains.

On the Moon, laser altimetry supplies the large basins. Smaller craters add raised rims and lower floors. Flight and map views share the same rotating terrain. The renderer caches patches on demand and uses filtered maps for distant terrain. The [source notes](content/terrain/README.md) explain where relief is estimated and how to rebuild the offline data.

A vehicle carries bulk momentum as a rigid body while individual parts flex and yield. Metal moves each part of the cached model with the simulated attachment, including rotating fins and exhaust. The altimeter and impact forecast follow the terrain. Landing and debris contact use the local slope under each craft. Oceans provide buoyancy above a solid seabed. Orbital altitudes and atmospheric density still use the reference radius.

**Detached hardware** keeps flying. Each connected branch becomes one rigid body, including during a first ignition that drops a stage. It inherits the spin and velocity of its mount, then follows its own trajectory. Ground impacts can dent, bounce or topple it. Once still, it follows the rotating surface through time warp. Released hardware can strike the pilot, the wreck or another detached piece. A hot stage can push the craft ahead of it. Off-center strikes spin both bodies, and hard hits damage the actual parts in contact. Close approaches use swept part shapes even offscreen and at high warp. An impact interrupts time warp. For quiet coasts the game checks curved paths ahead of the clock. It reuses a clear interval only while every orbit and enclosing radius still matches. If there are too many close approaches to resolve in one update, warp stops at the last checked time. A stack can settle on a discarded stage and wake when its support moves. The map still draws isolated paths.

**Engines after separation.** A running liquid engine keeps the throttle setting at the instant of separation, including any thrust limiter. It can draw only from tanks that went with it, using the same fuel priorities and mixture as before. Losing the last fuel or oxidizer source cuts thrust immediately. Engines still waiting for ignition remain off. Press **X** before staging to drop a liquid stage with its engines off. Pressing it afterward affects only the controlled craft. Solid boosters keep burning even at zero throttle. Impact damage can still reduce thrust or destroy an engine.

For a 3D snapshot of the suspension course, run `cargo run -- --capture target/range.png track 2.78 ramp`. Choose `steps`, `slick`, `ramp` or `pair` after the elapsed seconds. The rover starts at rest and drives straight ahead under full throttle. Use `track 20 slalom` for a complete drive and stop, or `track 3 slalom-miss` to drive straight past the first gate. For a [restart check](benchmarks/restart/README.md#track-rendering), append `--save target/track-run` to capture a neutral input boundary. Run `cargo run -- --capture target/resumed.png track resume target/track-run` to render that checkpoint in a fresh process. Append `--menu` to either capture to see the pause menu.

Inspect the [first stage over Earth](benchmarks/frame/FORMAT.md#first-stage-over-earth) without a GPU, or replay that frame in the desktop build.

To [record your own frame](benchmarks/frame/FORMAT.md#desktop-capture-and-replay), set `ASTRAL_EXPLORERS_RECORD_FRAME=target/scene.kfr` on a capture. Add `ASTRAL_EXPLORERS_PANEL=1` for 3456 × 2234. Recreate the image with `target/release/astral-explorers --replay-frame target/scene.kfr target/replay.png`. The record includes final terrain, poses and UI. Use the same build for image comparisons.

Capture the system with `target/release/astral-explorers --capture target/system.png map 0 --focus-body system`. Substitute a world name for `system` to center it. Use `target/release/astral-explorers --capture target/neptune.png orbit Neptune 1` for a view from orbit or `target/release/astral-explorers --capture target/orbits.png bay --orbits` for the destination picker.

To inspect a surface without instruments or atmosphere, try `target/release/astral-explorers --capture target/mars.png terrain Mars -5 -93 42`. The [terrain camera](content/terrain/README.md#inspect-a-globe) accepts latitude, east longitude, light angle and zoom. [Search the source maps](content/terrain/archives.md#search-the-collections-together) with `python3 -B tools/terrain/find.py Mars --limit 3`.

Run `cargo run --release -- --mission` to fly without a window. To render a single desktop frame, use `target/release/astral-explorers --capture target/transfer.png map 1800` after a release build. To compare a direct impact with a planned flyby, use `target/release/astral-explorers --capture target/flyby.png map 2000 --node 2400 15 0 0 --focus-body Moon`. To compare both transfer views, use `map 2000 0 0 0.01 --node 2400 15 0 0 --focus-body Moon` and repeat with `--rotating-frame`. For a fast atmospheric return use `target/release/astral-explorers --capture target/entry.png entry 52`. This starts the capsule 86 km over Earth with 7,600 m/s eastward and 660 m/s downward airspeed and SAS set to retrograde. Try `entry 25 --camera free 3` for the heat shield and plasma trail or `transonic --craft examples/survey-plane.craft 0 --camera free 1.5` for condensation along the leading edges. Plasma brightness responds to the estimated recovery temperature and the aerodynamic power left in the gas. On Earth, Mach and dynamic pressure control the visibility of condensation. The white sheets follow the exposed hull and sweep back more sharply as speed increases. Neither effect applies an extra force.

For a wider view of the exhaust trail, try `--capture target/trail.png flight 74 --camera free 0.46` or use `flight --craft DESIGN.craft` to fly a custom vehicle. In Earth's cold upper atmosphere, water-rich exhaust can leave wisps of ice. Solid motors also leave pale smoke in warmer air. Watch the trail spread and drift after cutoff. The game estimates moisture and wind for these visuals and retains up to about 45 seconds of particles during flight. The [architecture](ARCHITECTURE.md), [coordinates](design/coordinates.md), [simulation rules](design/simulation.md), [validation plan](design/validation.md) and [work plan](WORK_PLAN.md) describe longer-term targets.

## Run the offline simulation check

`make headless` runs the library tests and flies the [Saturn stack](examples/headless.rs) from Earth to the Moon in both debug and release builds. The pilot starts on the pad at 60 Hz and uses the flight governor’s time warp on coasts. The check requires touchdown below 2 m/s with fuel remaining and identical stage, primary and landing reports from both profiles.

Use Rust and Cargo 1.95.0 with the dependencies from `Cargo.lock` already cached. On a new machine, run `cargo fetch --locked` while connected. The [Makefile](Makefile) checks the exact installed tool versions before running Cargo with `--frozen --no-default-features`. This skips the desktop executable and all native graphics dependencies. The regular app build keeps its default features.

Read `target/headless/manifest.txt` for the source revision, toolchain, input checksums and mission results. Use `CARGO_TARGET_DIR=target/fresh make headless` with an empty directory for a clean build. To run only the scene, use `cargo run --frozen --no-default-features --release --example headless`.

The [restart check](benchmarks/restart/README.md) also runs under `make headless`. It tests incompatible units and a worker capacity failure, then compares a fresh process with 20 uninterrupted steps of a rigid scene. See `target/headless/restart.txt` for the saved epoch, impact cursor and recovery time.

The [mission replay](benchmarks/mission/README.md) checks a guided landing, formation flight, two impacts and an avoidance burn. Run `cargo run --frozen --release --no-default-features --example mission_replay -- target/mission` to record and replay all five cases across four display schedules and one to eight workers. Add `--cpu` on macOS, Linux or Windows to write per-tick elapsed and thread CPU times. To record a [KMR command stream](benchmarks/mission/FORMAT.md) for a test or debugging session, start with `Session::recorded`. Ordinary flights use `Session::new`.

Large breakups use up to four physics threads by default. Set `ASTRAL_PHYSICS_THREADS=1` to run serially or choose a different maximum up to the available CPU count. The pool is shared across flights. Compare [Saturn V crashes](tracker/23.md#parallel-debris-advancement) with `cargo run --frozen --release --no-default-features --example saturn_crash -- parked 500 181`. Use wall time for parallel runs. A calling thread's CPU clock excludes work on other threads. Add `--trace` before `parked` to compare per-tick state with the same binary.

## Edit Metal shaders during play

From the repository root, start a development build with
`ASTRAL_EXPLORERS_SHADER_DIR="$PWD/native" cargo run --frozen --features dev-shaders`.
Save your changes to the Metal sources, then press **Command–Option–R**
or choose **Reload Shaders** in the application menu. The window subtitle
reports progress. Failed builds leave the current view in place and
write details to the terminal. Fix the source and reload again.

The renderer builds the complete shader set and the five procedural
textures in the background. A new set takes effect at a frame boundary.
After an edit, the development renderer refreshes the sky every frame
because the edited code can read new inputs. Use the normal release
build for frame timings. See the [reload checks](benchmarks/frame/README.md#live-shader-replacement)
for binding restrictions, memory measurements and test coverage.

## Import KSP parts locally

If you own KSP 1, the [local converter](tools/ksp/README.md) reads stock and installed expansion parts, models, textures and editor thumbnails. It requires Python 3.11 or newer with Pillow. Use your installation path in place of the Steam default below.

```sh
python3.14 -B tools/import_ksp.py "$HOME/Library/Application Support/Steam/steamapps/common/Kerbal Space Program"
cargo build --locked --release
ASTRAL_KSP_PARTS="$PWD/target/ksp/parts.toml" target/release/astral-explorers
```

The assembly catalogue, staging list and drag cursor show the matching KSP thumbnail. When the installation lacks an image, the game renders a preview from the part's mesh and textures. Re-run the converter to pick up newly available artwork and relaunch. Check `target/ksp/report.json` for details about skipped parts and simplified features. Keep converted files and KFR captures with imported hardware private.

Build once. At launch, `ASTRAL_KSP_PARTS` selects an optional local catalogue. Leave it unset for stock parts alone. The game appends local parts to the assembly tabs and loads meshes and textures on demand. After a new import, relaunch the same executable. Recordings that use local hardware require the same manifests. Stock recordings work with either selection.

## Add a part

Add a `[[parts]]` record to make a part available in the assembly catalogue. Use `[[scenario_parts]]` for hardware loaded through a scenario or craft file. Restart the game after editing the manifest. This short tank can mount on a wall, hold fuel and accept stack attachments. [Stock manifest](content/parts.toml)

```toml
[[parts]]
name = "ShortTank"
code = "T"
profile = { shape = "tank" }
height = 0.85
width = 1.25
flex = 0.8
label = "T-11"
title = "T-11 tank"
kind = "Fuel / nodes + surface"
dry = 250
fuel = 1100
impact = 175_000
heat_limit = 850
heat_conductivity = 150
```

Set `heat_conductivity` in W/(m K) from 0 to 1,000,000. Larger values spread heat faster through the hardware and its joints. Zero insulates the regions from one another and from other parts. Radiation and atmospheric exchange still apply. If omitted, the [profile defaults](src/craft/catalog/spec.rs) range from 6 for pods, noses and boosters to 150 for tanks and adapters. `heat_limit` sets the local failure temperature in kelvin.

For a motor, set `thrust` in newtons and `isp` in seconds at vacuum. Add pressure keys in ascending order. The first key must match the vacuum rating. The stock Merlin 1D curve gives about 932 kN in vacuum and 845 kN at sea level.

```toml
thrust = 931897
isp = 311
isp_curve = [[0, 311], [1, 282], [10.7, 0.001]]
```

Each key holds pressure in atmospheres and Isp in seconds. Append incoming and outgoing slopes in seconds per atmosphere to specify both tangents. The game interpolates with cubic Hermite curves, estimates missing slopes from neighboring keys and holds the last rating above the final pressure. A single `isp` gives constant performance. With only `isp` and `isp_sea_level`, performance varies linearly between the two. The built-in motors use authored ratings. The importer reads the full `atmosphereCurve` from each supported engine.

On a radial module without a canopy, `beam_energy` sets the thermal energy available over a one-second pulse in joules. Unabsorbed energy escapes. The visual strip follows the line from the positive Z face to the receiver.

On a rail or inline separator, `ejection_energy` sets the one-use charge in joules. On the adjustable separator this is the rating at the default 20 g charge. Leave it at zero for passive separation. The simulation reserves 0.25% at each end for structural response and shares the rest across the motion and rotation of all bodies in that activation. Any unused structural credit dissipates.

Set `crush_depth` in metres for the available shell travel. The native pod permits up to 0.75 m at its nose. A tank must retain over half its length.

Set `mount_crush` in metres for extra travel in a part’s primary fitting. This value defaults to zero and cannot exceed a quarter of the smaller of the part’s width and height. An ordinary inline coupling has at least 6% of its radius in folding travel and carries the same axial load as the adjoining shell. It starts folding at twice the yield load under a short impact and tolerates twice as much travel in compression as in shear. Separators, deploying gear and radial mounts use the smaller fitting rating and start folding at three times yield when configured. Pull-out and extra welds have their own limits.

Set `mount_strength` on a lifting panel, runway wheel or inline separator to scale the yield load of the fitting and the local wall around it. It defaults to `1.0` and must be finite and positive. A panel uses its preset's rating at the root. A wheel uses its rating at the radial mount. Each separator face gets its rating when the mating part spans the full ring. A narrower socket keeps the ordinary rating for its diameter. [Saturn V](design/hardware.md#saturn-lunar-stack) uses reinforced fin roots and interstage rings.

Set `flex` to change how far this part's shell deforms under the same force or torque. The value must be finite and positive. The default is `1.0`. Stock lifting panels use `0.01` to represent a spar inside the thin profile. With `0.8`, the shell contributes 20% less elastic motion in compression, shear, bending and twist. Width and length still matter. The neighboring part and the fitting contribute their own motion. This setting leaves yield and impact ratings unchanged, although greater travel can reach a deflection limit sooner. The assembly step bakes each part's contribution into its connections.

Use a unique name starting with an uppercase ASCII letter and a permanent code. A quoted ASCII character uses its byte value, so `"1"` is code 49. You can also use an integer from 0 to 65535. Never reuse a retired code. Codes `0xFE`, `0xFF`, `0xFF01`, `0xFF02` and `0xFF03` belong to the `[[test_parts]]` fixtures. Order controls the assembly tiles. The picker shows three parts per row and scrolls when the list exceeds the available height. Reordering preserves saved designs.

By default the assembly bay groups a part by its primary function. To choose a tab explicitly, set `category = "electrical"` or use one of `pods`, `fuel_tanks`, `engines`, `control`, `structural`, `coupling`, `aerodynamics`, `ground` or `utility`. This setting only affects the picker.

The [loader](src/craft/catalog/load.rs) reads and validates both manifests once at launch. It rejects unknown fields, duplicate names or codes, missing preset identities and invalid [ratings and dimensions](src/craft/catalog/spec.rs). Keep the names and codes of [built-in presets](src/craft/catalog.rs) stable. Additional entries only need TOML. Running flights and recordings keep their original catalogue until exit.

The checkout executable reads `content/parts.toml` from the project, preferring `content/parts.toml` beside the executable if present. `make app` copies the stock catalogue into the signed bundle’s `Contents/Resources`. To try another file with either executable, set `ASTRAL_STOCK_PARTS` to its path at launch. For example, run `ASTRAL_STOCK_PARTS="$PWD/content/parts.toml" "target/Astral Explorers.app/Contents/MacOS/astral-explorers"`. Leave the signed bundle intact.

The game checks dimensions, propellant, engine ratings, heat limits and impact energy. Set `gimbal_degrees` in the motor’s [part definition](content/parts.toml) to its maximum angle from the mount axis, from 0 to 90°. Omitting it gives a fixed nozzle. A valve under reaction control keeps its installed direction while the jet mixer varies its output. Profiles supply the attachment rules, mesh and collision shape. Procedural pods, landing legs and side boosters have fixed dimensions. Imported meshes use measured dimensions. New shapes and new kinds of behavior need Rust support.

Each craft stores a two-byte handle per part type. The editor and flight setup index shared immutable definitions directly. Fill levels, throttle limits, poses and damage stay with the hardware. Run `cargo test` for the stock and test-only parts, and `cargo run --release --example parts_perf` to [measure startup, lookup, assembly, flight setup and guided ticks](benchmarks/parts/README.md).

## Development builds

`cargo build --locked` and `cargo test --locked` use optimized development code with source locations for backtraces. For full type and local variable information in a debugger, run `CARGO_PROFILE_DEV_DEBUG=2 cargo build --locked` or `CARGO_PROFILE_TEST_DEBUG=2 cargo test --locked --no-run`.

For quick playtesting, run `cargo run --locked --profile play`. This keeps the release optimization level, enables incremental compilation and limits link-time optimization to each crate. Use `--release` for performance measurements and distribution.

For the shortest optimized rebuilds, `CARGO_PROFILE_PLAY_LTO=off cargo run --locked --profile play` disables link-time optimization entirely. This [more than doubled the CPU time for a mission](tracker/00.md#desktop-compilation).

## Engineering conventions

- Encode invariants in Rust types and validate user data before committing it. Use `Result` for recoverable input and resource failures. Prefer compact error types and box large error payloads when they would inflate common return paths. Fail fast for broken internal invariants with no valid recovery.
- Minimize allocations and copies. Reuse working storage and prefer direct ownership or disjoint output slices for concurrent work. Consider lock-free queues, native primitives and specialized schedulers where measurement justifies them. Document ordering, lifetimes, progress and reclamation for concurrent structures.
- Keep unsafe code behind small safe interfaces. Document why each operation is sound, including ownership, synchronization, aliasing, alignment and callback lifetimes where relevant. Evaluate libraries selectively on fit, cost and maintenance.
- Rely on the type checker and focused checks of meaningful behavior. Keep expensive benchmarks and extended validation runs separate from normal development. Work in the project directory without routine ZIP exports.

## What the player should be able to do

Design a ridiculous vehicle, understand why it flies or falls apart, change it, then fly it to another world with friends. Take inspiration from Kerbal Space Program's accessibility, scale of play and mix of construction and piloting. A fast, fun game comes first. Spend realism where it changes a design decision or a player's experience.

- The initial prototype is private and intended for personal use among owners of the reference game. Defer extensive content balancing. Use scaled worlds with configurable radii, gravity and atmospheres. Tune fuel budgets, ascent times, landing speeds and payload fractions in free flight. Use original part definitions, simple meshes, procedural terrain and placeholder textures. Leave out borrowed names, artwork, text, secrets and distinctive layouts. Review and replace temporary material before wider release.
- Support familiar construction, staging, piloting, attitude control, map planning and time warp workflows with an original interface. Make load paths, damage, control authority and warp limitations understandable.
- Start with configurable tanks, propulsion, attitude jets, command, power, structural members, couplers, lifting surfaces and landing hardware. Extend the set for mechanisms, weapons and water. These are functional test categories, not a finished catalogue.

## Performance is a feature

- The prototype uses Rust and Cargo. The [language review](research/L-INDEX.md) considered C, Zig, Odin, Rust and alternatives independently of local installations. Expect most changes to come from AI coding agents, especially Astra and Sol.
- Expect to implement much of the game and simulation from scratch. Use a major library when it fits the design and demonstrates excellent performance on relevant workloads. A general-purpose game engine would require a critical, demonstrated need. Studying a simulator creates no obligation to depend on it.
- Favor clear units, checkable interfaces, reproducible tests, fast iteration and measured results. Consider dynamic linking for development. Allow asset and physics reload where practical while preserving release performance.
- **Core requirements are fast physics and correct patched-conic projection during unforced spaceflight.** During a coast the map and the simulation must follow the same conic, including under time warp. Advancing time alone must not perturb it. At a change of primary, patch position and velocity at the event time.
- Specialized simulation modes are an optimization idea. Compare a simple implementation against separate paths for quiet spaceflight, air, stationary land, water, and interactions between or within craft. Keep special cases only where the speedup covers the complexity and transitions remain correct. A shared solver is fine if it meets the goals.
- Consider baking work at asset import, part customization and assembly time. A custom part should cost the same to simulate as an equivalent standard one. When caching, define dependencies, dirty regions, invalidation on damage or changes and a correct fallback during rebuilds. Keep live quantities such as fuel mass, actuator state and immersion separate.
- Measure latency distributions, throughput, memory, build and rebake costs in representative scenes. Scale with active work. Use data-oriented layout, SIMD, parallel batches, sleeping and GPU compute where end-to-end measurements justify them. Count synchronization, transfers, competing graphics load and bad frames.
- Use [frame-relative positions](design/coordinates.md). Keep craft origins, bulk velocities and orbital calculations in CPU `f64`. Use `f32` for local part positions, relative velocities and routine contact and structural work. Refine sensitive results on the CPU. Send only local or camera-relative `f32` coordinates to the GPU.
- The original MVP uses native Metal on macOS; a Vulkan renderer now consumes the same frame data on Linux and Windows. Aim for distinctive terrain, atmospheric scattering from ground to space, and beautiful orbital vistas. Budget frame time for them. Investigate GPU culling, caching, levels of detail and platform-specific techniques. Keep authoritative terrain and collision queries independent of visual detail.

## Simulation goals

1. **Orbits and time.** Start with patched conics. Require conic stepping only while coasting on an unchanged orbit. During thrust or other trajectory-changing forces, ordinary numerical integration is fine. At cutoff, derive a fresh conic from the actual state once coasting resumes. A change in physics tick frequency must not perturb an unforced orbit. Resolve thrust, sphere-of-influence changes, atmosphere entry and possible impacts at the right time, including under warp. Leave room for selected multi-body effects such as Lagrange regions later.
2. **Air, land and water.** Evaluate Ferram Aerospace Research and alternatives for geometry-sensitive drag, lift, stability, shielding, stall and heating. Keep resting craft stable and account for planetary rotation. Investigate buoyancy, drag, partial immersion and shoreline contact at a gameplay scale.
3. **Between craft.** Detect fast crossings even between samples. Consider swept bounding spheres or capsules for screening, then a time-aware shape test. Avoid tunneling, false hits at different arrival times, and glitches with close-fitting parts. Cover docking, sliding and sustained contact as well as dramatic impacts.
4. **Within craft.** Investigate stiff load paths through a graph of parts and welds, including loops. Both parts and connections can strain, yield, bend permanently, lose function and fail at distinct thresholds. Make fragmentation, changing mass and load redistribution explicit. A tree of weak hinges and binary part destruction is inadequate. Prioritize this investigation early.
5. **Mechanisms.** Support hinges, motors, pistons, wheels and terrain contact. Investigate whether a motor driving a compliant ring works well enough as a tire. A group of independently simulated units can share control without becoming welded. Test a motor turning a grippy wheel, a carriage sliding on a guide, and assemblies with deliberately small clearances.
6. **Damage and energy.** Fast impacts, conditional tank failures and game explosives can deposit heat, impulse and structural shock. Distinguish a pressure disturbance in air from expanding ejecta or gas and transmission through connected solids in vacuum. Include projectile and thermal weapons such as lasers, with plasma optional. Simple, legible part damage is enough. Bound secondary effects and debris costs.
7. **Multiplayer.** Study Luna Multiplayer's treatment of warp. Preserve meaningful time acceleration and a single agreed outcome for interactions. Perfect seamlessness can wait. Specify authority, joining, docking, separation and recovery from lag.
8. **Stretch goals.** Local impact craters and later construction of surface buildings or factories. Avoid commitments that would require simulating every terrain cell or building every step.

## Construction and control

- Make placement and symmetry straightforward. The physical topology is a graph. Offer weld suggestions or an explicit multi-weld tool so adjacent tank columns can be joined all along their length. Preview connections, allow undo and preserve intentional clearances and moving joints.
- Parameterize parts. Once baked, a user-designed part should use the same runtime data path as a stock one. Custom wing sections and nozzle profiles use this path.
- Provide strong defaults for stability assistance, translation, attitude hold, reaction control and main thrust. Allow any suitable engine to serve in either role. Provide programmable control with clear limits and reproducible inputs, including control of multiple associated units.

## Longer-term prototype requirements

The guided mission is the baseline regression. Follow the [work plan](WORK_PLAN.md) for priorities and milestone exit checks. [Conductor tickets](.conductor/tasks/) track outstanding work, one JSON file per slice. The [tracker guide](tracker/README.md#find-work) explains how to find ready work, read the ticket format and record verification. The [task logs](tracker/README.md#tasks) preserve results by work-plan ID. For example, [task 32](tracker/32.md) covers pilot controls, trajectories and warp.

1. Target **60 fps at the MacBook Pro's native resolution**. The reference M3 Max panel reports 3456 × 2234. Budget 5 ms for physics per displayed frame at 1×. Exercise a 500-part player craft, ten nearby 50-part craft and 1,000 distant coasters. Stress at 2,000 active parts. Qualify the prototype on Metal; Vulkan has independent cross-platform qualification and performance checks.
2. Tracked craft and substantial debris remain eligible for collision offscreen and under warp. The intercept solver decides whether fixed tracks can plausibly meet. Refine only possible encounters. Slow or stop warp before an unresolved encounter. Cosmetic fragments can be dropped.
3. Use moving primaries and directional sphere-of-influence changes. Preserve vacuum coasts without decay. Keep attitude and spin active as needed. Defer multi-body gravity, tides and Lagrange regions.
4. High warp on clear coasts or stable ground, limited acceleration in powered or atmospheric flight and automatic slowdown near interactions. Start with two to four pilots sharing a timeline and private forecasts. Defer independently committed timelines.
5. Physically consequential bending and clearance changes matter. Distinguish sustained loads from short impacts. Defer fatigue, detailed buckling and intrapart cracks.
6. Preview explicit batch welds. Keep mechanical links, resources, collision rules and control separate. Support self-contact, closed mechanisms, suspension and guides down to 2 mm side clearance. Start with rigid grippy wheels. Evaluate ring tires against traversal and traction.
7. Test relative speed of 20 km/s, rotating shapes and thin obstacles. This speed is a test point, not a cap. A geometric tangent with zero closing speed gives no impact kick. Docking requires compatible aligned ports and consent.
8. Update fuel mass, center of mass, inertia, resource availability and actuator limits. Share an engine's physical limit between roles. Bound programs and expose achievable control. Defer slosh and detailed plumbing.
9. Include shape, shielding, drag, lift, stall, transonic behavior, reentry heating, per-part heat, radiation and conduction. Start with still air in the rotating frame. Defer weather, wind and detailed flow simulation.
10. Include slopes, stable parking, rotating ground, calm water, buoyancy, drag, splashdown and simultaneous shoreline contact. Defer **flooding**, waves, craters and factories.
11. Retain gameplay-scale projectile and thermal weapons, conditional tank failures, explosions, atmospheric pressure, vacuum gas or ejecta and structural transmission. Defer plasma. The supplied physics review left these specific effects unvalidated.
12. Reproduce the same build with the same accepted input trace. Use authoritative snapshots and numerical tolerances across machines.

## Evidence and next work

The [original six-worker plan](research/tasks.md) and its two assignment documents are historical. The [language synthesis](research/L-INDEX.md) and [physics synthesis](research/P-INDEX.md) link to the 12 reports and their independent checks. Use the [work plan](WORK_PLAN.md) for current sequencing and exit criteria. Treat proposed budgets and test outcomes separately from measured performance.

## iOS / iPadOS development build (experimental)

The native mobile host reuses the existing Metal renderer and Rust UI through
one UIKit window scene. It requires **iOS/iPadOS 17+**, a compatible
Apple4-or-newer Metal GPU, full Xcode, Python
3.11+, the pinned Rust compiler, and a complete checkout of `content/art`.
This is a development port, **not yet a device-qualified release or App Store
package**. Desktop builds continue to use the existing AppKit or SDL/Vulkan
host. The mobile host does not expose desktop capture/profiling CLI modes.

On an Apple Silicon Mac with the iOS simulator SDK installed:

```sh
rustup target add aarch64-apple-ios-sim
make ios-app
xcrun simctl list devices booted
xcrun simctl install booted 'target/ios/aarch64-apple-ios-sim/Astral Explorers.app'
xcrun simctl launch booted local.astralexplorers
```

Boot a simulator in Xcode first. The simulator uses single-sample Metal
rendering, full threadgroups and array views of the weather cube maps.
Physical devices use the Apple4+ rendering path. On Intel use
`IOS_TARGET=x86_64-apple-ios make ios-app` and its corresponding output path.
Choose a new `IOS_APP` path for subsequent builds (or remove only the old
generated app bundle). Bundling refuses existing output and incomplete mapped
art rather than installing an old or partially populated bundle. There is no
automatic Apple account, profile, or signing setup. The script builds for the
selected SDK/architecture and ad-hoc signs simulator output.

For a development iPhone/iPad, install Rust's device target
(`rustup target add aarch64-apple-ios`) and provide your own existing development
signing identity, matching provisioning profile and entitlement plist. Use
your registered bundle identifier and a fresh output path:

```sh
python3 tools/ios_app.py --target aarch64-apple-ios \
  --output 'target/ios/device/Astral Explorers.app' \
  --identifier com.example.astralexplorers \
  --identity 'Apple Development: …' \
  --profile /path/to/embedded.mobileprovision \
  --entitlements /path/to/matching-entitlements.plist
```

Install the resulting signed application on a paired development-enabled
device with Xcode's Devices and Simulators or its `devicectl` tooling. Actual
developer team membership, code signing, installation and device execution
must be verified locally. This script does not create or alter credentials.

The app uses a safe-area-constrained drawable. The **Keyboard** button opens
or dismisses a native on-screen keyboard for the existing text fields.
A docked keyboard reduces the drawable height; touch coordinates remain
logical points relative to the drawable, independent of Retina pixel scale.
On resize, background or cancellation, captured contacts are reset. The
mobile renderer stops drawing while inactive and schedules its last committed
GPU work before returning control to the system. The app uses the sandboxed
Application Support/Astral Explorers directory for its writable data and
bundles stock content read-only. It does not request background execution.
iPad multitasking size changes and all supported orientations use the same
safe-area rule.

On **iPhone and iPad**, spread two fingers to zoom in and pinch them
together to zoom out in construction, flight, the in-flight map and the
Tracking Station map. Start both fingers in the scene. A finger that
starts on a control stays with that control.

In the **VAB** and **Plane Hangar (SPH)**, drag two fingers together to
pan. Drag one finger on empty space to orbit. With the placement tool
selected, drag a part from the catalogue or the craft and lift to drop
it. Drop on a compatible attachment point to connect, or in clear space
to park a group. Drag the root to move the whole vehicle. Dropping a
held part on the catalogue grid removes it from the design. Quick-tap
a placed part or its staging icon to open the part menu.

One finger orbits the **Tracking Station** map and **Space Center**
overview. In the overview, slide two fingers up to zoom in or down to
zoom out. Desktop keyboard and mouse controls are unchanged.

In **Flight**, drag the lower-left [joystick](design/touch-joystick.md)
up to pitch the nose up, down to pitch down, and left or right to yaw.
Small movements give fine control. Lift your finger to center the stick.
With stability assist off, the ship can keep rotating after release.
Use a second finger to drag **THR** next to the navball or tap **Ignite**
or **Stage** while steering. Opening the map, help or menu, pausing, or
leaving the app releases the stick. Touch down again to resume steering.

Full small-screen layout, external keyboard/pointer support,
device GPU execution, performance, audio interruptions, LAN permissions and
background game/session behavior remain to be tested.

References: [Apple MTKView](https://developer.apple.com/documentation/metalkit/mtkview),
[UIKit scenes](https://developer.apple.com/documentation/uikit/transitioning-to-the-uikit-scene-based-life-cycle),
[safe areas](https://developer.apple.com/documentation/uikit/uiview/safearealayoutguide),
[keyboard layout guide](https://developer.apple.com/documentation/uikit/adjusting-your-layout-with-keyboard-layout-guide),
[Metal background preparation](https://developer.apple.com/documentation/metal/preparing-your-metal-app-to-run-in-the-background),
[Metal feature tables](https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf),
[Metal Simulator limitations](https://developer.apple.com/documentation/metal/developing-metal-apps-that-run-in-simulator),
[Application Support](https://developer.apple.com/documentation/foundation/url/applicationsupportdirectory),
and [running on simulated or physical devices](https://developer.apple.com/documentation/xcode/running-your-app-on-simulated-or-physical-devices).
