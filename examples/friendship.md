# Friendship 7 recovery

The [two-part design](friendship.craft) puts the **Single ringsail** above **Friendship 7**. In the VAB, choose **Load → Examples**, select **Friendship 7** and press **Enter**. **Tab** switches to Saved. Saving creates a local copy. The capsule and its pack use the stock Mercury-inspired models. [Civilian hardware guide](../design/hardware-guide.md)

On a flight with this recovery assembly, press **Space** when the parachute row is next to arm it. The pack waits for descent, at least 0.65 atm of pressure and dynamic pressure no higher than 12 kPa. Below about 3 km over the surface it takes six seconds to reach full diameter. Leave room for the canopy to open and slow the capsule.

Run the built-in drop capture from the repository root. It starts at 480 m above Earth's reference radius and 90 m/s downward, with the ringsail armed. At eight seconds the preview shows **PARACHUTE 100% OPEN**.

```sh
cargo run --locked -- --capture target/friendship-chute.png chute --craft examples/friendship.craft 8
```

The headless offshore run starts from the same altitude and descent speed over deep water. The ringsail opened at about 6 seconds, the capsule entered the water at 40.8 seconds at 7.37 m/s, and the status settled to **Afloat** at about 56.1 seconds. Both parts and pilot control survived. Repeat the simulation with:

```sh
RUSTC_WRAPPER= cargo test --frozen --lib friendship_example_deploys_and_splashes_down -- --nocapture
```
