# Solar station

The [station craft](solar-station.craft) uses two **Columbus lab** modules, an **IDA-2 port**, a **Station ORU**, a **Power module**, a **Voyager bus** and four **Solar wing** panels. The lab sections share a diameter. Each lab carries a pair of opposite wings. This is a game assembly of surveyed hardware, with no propulsion.

In the VAB, choose **Load → Examples**, select **Solar Station** and press **Enter**. **Tab** switches to Saved. Saving creates a local copy. Press **I** to enter Earth orbit. The docking port can be armed with **H**. The Voyager bus supplies command and draws 120 W. Each lab draws 2 kW for its own lights and circulation. Each wing produces about 2.5 kW near Earth in sunlight. The power module supplies 110 W continuously, leaving about **+5.99 kW NET** in sunlight and **−4.01 kW NET** in eclipse. The ORU stores 12 kWh.

Coast through Earth's shadow using the time-warp controls. Watch **SOLAR** disappear and the battery lose about 80 kJ every 20 seconds. On return to sunlight, generation resumes and the battery recharges. Repeat for several orbits. Press **M** to view the orbit.

## Visit the station

For the live lesson, open **Jets → K · Rendezvous → 5 · Station**, then
press **Enter**. The Mercury visitor starts 1.5 m from the port at 0.075 m/s
closing speed. Coast for about 20 seconds and watch the port and power status
on the target card. The station runs its own power bus.

Press **H** to release, then **H** again to request arming for another
approach. Separation adds about 0.2 m/s of relative speed. A simulation test
used 10% throttle for one second, four seconds after release, to return under
power. Your manual throttle timing may differ. Watch the gap, closing speed
and offset, and keep the faces aligned.

The **4 · Dock** practice uses a passive target. With **5 · Station**,
compatible **Copy pilot here** and **Swap designs** retain the live setup.
**Load Jets**, **Reset target**, or an incompatible assembly edit returns to
**Slow** and keeps both designs.

For a reproducible view, run `cargo run --frozen -- --capture target/solar-station-bay.png bay --craft examples/solar-station.craft` or replace the final mode with `orbit Earth 0 --craft examples/solar-station.craft`.
