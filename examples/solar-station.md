# Solar station

The [station craft](solar-station.craft) uses two **Columbus lab** modules, an **IDA-2 port**, a **Station ORU**, a **Power module**, a **Voyager bus** and four **Solar wing** panels. The lab sections share a diameter. Each lab carries a pair of opposite wings. This is a game assembly of surveyed hardware, with no propulsion.

Load the craft in the VAB and press **I** to enter Earth orbit. The docking port can be armed with **H**. The Voyager bus supplies command and draws 120 W. Each lab draws 2 kW for its own lights and circulation. Each wing produces about 2.5 kW near Earth in sunlight. The power module supplies 110 W continuously, leaving about **+5.99 kW NET** in sunlight and **−4.01 kW NET** in eclipse. The ORU stores 12 kWh.

Coast through Earth's shadow using the time-warp controls. Watch **SOLAR** disappear and the battery lose about 80 kJ every 20 seconds. On return to sunlight, generation resumes and the battery recharges. Repeat for several orbits. Press **M** to view the orbit.

For a reproducible view, run `cargo run --frozen -- --capture target/solar-station-bay.png bay --craft examples/solar-station.craft` or replace the final mode with `orbit Earth 0 --craft examples/solar-station.craft`.
