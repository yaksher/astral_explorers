# MarCO-inspired probe

The [probe design](marco-probe.craft) pairs the **MarCO core** with a fixed **Solar deck**, an **ASCENT tank** and four **GR-1** reaction jets. MarCO supplies the probe-bus reference. The Sojourner-inspired deck and GPIM-inspired jets are game kit parts. The tank starts with 9 kg of liquid fuel. [Civilian hardware guide](../design/hardware-guide.md) · [Propellant families](../design/propellants.md)

Copy `marco-probe.craft` into the game's design folder, choose **Load** in the VAB and select the probe. The platform-specific design locations are in the [README](../README.md#space-center-and-persistent-world). From the repository root, you can also preview the design with `cargo run --locked -- --capture target/marco-bay.png bay --craft examples/marco-probe.craft`.

1. Press **I** in the VAB to start in Earth orbit. The lower-right **BAT** readout starts at **172.8/172.8 kJ**. The core gives **35 W** and the deck adds **37.15 W** in full sunlight at Earth's distance from the Sun. The probe draws **12 W** for command, leaving about **+60.2 W NET** in sunlight. One EC is one kilojoule.
2. Keep RCS armed, press **Y** to select **MOVE FIRST** and hold **L** for a short rightward pulse. A full input shows **JET LIMIT** because the two firing jets supply about **2.2 N** together. The offset deck lets the probe turn during the pulse. Release **L** and press **R** to disarm the jets before coasting.
3. Coast through Earth's shadow and watch the battery discharge while the probe stays responsive. Generation resumes as the craft returns to sunlight. The panels assume perfect tracking and generate less power farther from the Sun according to the inverse-square law. [Spacecraft power controls](../README.md#power-a-spacecraft)
