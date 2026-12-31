# Shrike and Peregrine

Try the **Shrike Ramjet** first. It gives you a longer powered climb. The
**Peregrine Scramjet** reaches nearly Mach 5, with less time to light the
engine before the air thins out.

Both are uncrewed, winged test vehicles. In the **VAB**, choose **Load →
Examples**, type **Shrike** or **Peregrine** and press **Enter**. Use
**Save As** to keep your own edits. Launch vertically on Earth. Neither
vehicle carries landing gear or a parachute.

## Fly the handover

1. Choose **Launch**. On the pad, select the white **Stability** button
   to take over from the Moon pilot. Press **Z** for full throttle and
   **Space** to start the rocket. Leave steering centred and use 1× speed.
   The air engine stays **STAGED** during the boost.
2. **Wait for THR to fall to zero.** The nine-engine booster has its own
   propellant. When it runs dry, the vehicle is still climbing fast.
   Releasing a burning booster can send it into the upper stage.
3. Press **Space** once to drop the empty booster, then **Z** to light
   the upper engine. Try to do both within a second or two of burnout.
   Watch the airspeed climb again. Shrike should show **FIRING**.
   On Peregrine, **AIR LIMITED** with positive thrust is normal. The
   ramps are delivering some of the requested flow. If you wait too
   long, the engine can lose thrust to thin air before it accelerates
   the vehicle.
4. To steer, press **6** for fine steering, then tap **S** or **W** for
   about a fifth of a second. Watch the swept surfaces move. Release the
   key and let Stability catch the new attitude. **DATA** shows heat and
   joint loads. **X** cuts the engine.
5. At full throttle the thrust fades as the vehicle climbs. Expect
   flameout around **35 km** on Shrike or **40 km** on Peregrine. Fuel
   left in the tank is normal. Use **Menu → Revert to VAB** to start
   another test.

| Stock flight | Rocket burnout | Start of air power | Powered climb |
| --- | --- | --- | --- |
| [Shrike Ramjet](shrike-ramjet.craft) | 23 s, 11.7 km | Mach 3.46 near 12.6 km | About 17 s |
| [Peregrine Scramjet](peregrine-scramjet.craft) | 33 s, 20.7 km | Mach 4.87 near 22 km | About 12 s |

These are approximate readings from centred controls, with half a second
from burnout to separation and another 0.4 seconds before full throttle.
Airspeed is relative to the rotating atmosphere. Heights are above sea level.

## Try an edit

Each stock upper stage draws liquid fuel from the round **Spar** section
and air from two forward-facing inlets. Keep both inlets above the
separator. They can feed the engine from anywhere on the attached vehicle.
The liquid fuel still needs a connected path. The stock upper tanks start
at 15% to keep the rocket light.

| Preset | Role | Suggested pair | Mach range | Static pressure (atm) |
| --- | --- | --- | --- | --- |
| Dart | Lower-speed ramjet | Cone | 1.0–4.4 | 0.012–1.2 |
| Lance | Higher-thrust ramjet on Shrike | Spike | 1.6–5.5 | 0.006–0.7 |
| Arrow | Lower-speed scramjet on Peregrine | Ramp | 3.8–7.4 | 0.003–0.32 |
| Meteor | Faster, heavier scramjet | Wedge | 4.8–9.0 | 0.0015–0.18 |

The limits apply together. Thrust falls away near the edges. More speed
alone cannot replace missing oxygen. A matching inlet may deliver only
part of the requested air during the climb.

To test this, remove the two Spike inlets on Shrike and fit two Ramp inlets
in their place using **2× radial** symmetry. The rocket works as before.
After staging, the Lance has fuel and speed but cannot use the air from
scramjet inlets. Undo the swap or reload the example to restore power.
