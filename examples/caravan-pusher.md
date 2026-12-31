# Caravan pusher

In the **Plane Hangar**, choose **Load → Examples**, select
**Caravan Pusher** and press **Enter**. **Tab** switches to Saved. Saving
creates a local copy of the [craft](caravan-pusher.craft). This experimental PT6A pusher uses a
0.9 m aft socket and carries 2% liquid fuel in the forward tank section.

Choose **Runway** or press **Enter**, then press **Z** for full throttle.
Leave the stick neutral while the engine spins up and the wheels lift.
Pulling sharply near the ground can strike the tail. With the stock fuel
load, expect a metre of clearance about 15 seconds after **Z** and roughly
24 m at 19 seconds. A delay at idle is fine. Count from the throttle press.

For a steadier climb on a second flight, select **Stability** as the nose
first reaches 4° up (**TILT 86°**) after liftoff. Without it, pitch and
climb rate oscillate. Keep the forward tank at 2% for this exercise.
[The landing checks](../benchmarks/spaceplane/caravan.md) show why a
heavier version needs a different approach and more room to stop.

For a repeatable view, run

```sh
mkdir -p dist/caravan-guide
"${CARGO_TARGET_DIR:-target}/debug/astral-explorers" --capture dist/caravan-guide/guide-pusher.png runway --craft examples/caravan-pusher.craft 19 --camera free 1.65
```
