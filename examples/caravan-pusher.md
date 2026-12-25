# Caravan pusher

In the **Plane Hangar**, choose **Load → Examples**, select
**Caravan Pusher** and press **Enter**. **Tab** switches to Saved. Saving
creates a local copy of the [craft](caravan-pusher.craft). This experimental PT6A pusher uses a
0.9 m aft socket and carries 2% liquid fuel in the forward tank section.

Choose **Runway** or press **Enter**, then press **Z** for full throttle.
Leave the stick neutral until airborne. Listen to the engine and watch
runway clearance as speed builds. Avoid pitching up sharply near the ground
because the tail can strike the runway. At about 19 seconds the example
reaches roughly 27 m altitude.

For a repeatable view, run

```sh
mkdir -p target/overhaul
target/debug/astral-explorers --capture target/overhaul/guide-pusher.png runway --craft examples/caravan-pusher.craft 19 --camera free 1.65
```
