# MarCO-inspired probe

The [probe design](marco-probe.craft) pairs the **MarCO core** with a fixed **Solar deck**, an **ASCENT tank** and four **GR-1** reaction jets. MarCO supplies the probe-bus reference. The Sojourner-inspired deck and GPIM-inspired jets are game kit parts. The tank starts with 9 kg of liquid fuel. [Civilian hardware guide](../design/hardware-guide.md) · [Propellant families](../design/propellants.md)

Copy `marco-probe.craft` into the game's design folder, choose **Load** in the VAB and select the probe. The platform-specific design locations are in the [README](../README.md#space-center-and-persistent-world). From the repository root, you can also preview the design with `cargo run --locked -- --capture target/marco-bay.png bay --craft examples/marco-probe.craft`.

1. Press **I** in the VAB to start in Earth orbit. The power readout starts at **48 EC**. The core and deck together generate **1.635 EC/s** in sunlight, with the probe drawing **0.012 EC/s** for command.
2. Keep RCS armed, press **Y** to select **MOVE FIRST** and hold **L** for a short rightward pulse. Watch for **FIRING** and fuel flow. Two jets can deliver about **2.2 N** together. The offset deck lets the probe turn during the pulse. Release **L** and press **R** to disarm the jets before coasting.
3. Coast through Earth's shadow and watch the battery discharge while the probe stays responsive. Generation resumes as the craft returns to sunlight.
