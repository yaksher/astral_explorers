# Ion probe power demonstration

The [two-piece probe](ion-probe.craft) combines a **MarCO core** and an **NSTAR unit**. The core’s small solar deck and battery power the xenon drive. This game assembly demonstrates a hybrid power supply.

In the VAB, choose **Load → Examples**, select **Ion Probe** and press **Enter**. **Tab** switches to Saved. Saving creates a local copy. Right-click each part to inspect its ratings. Press **I** to start in Earth orbit. Press **Z** for full throttle and **X** to cut it. Watch **BAT**, **NET** and **SOLAR** on the lower-right HUD.

In sunlight near Earth, the core generates about 35 W and draws 12 W for command. The drive requests 2.5 kW for 92 mN of thrust. After five seconds at full throttle the battery falls from 172.8 to about 160.4 kJ. After about 70 seconds it empties. At 80 seconds the remaining solar power sustains command and about 0.85 mN of thrust. In eclipse the deck supplies no power, so an empty battery also leaves the probe without command until sunlight returns.
