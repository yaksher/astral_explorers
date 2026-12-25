# Adjustable adapter fit

[Adapter fit](adapter-fit.craft) combines the Mercury Friendship 7 command
capsule, a resized dry Artemis launch vehicle stage adapter, a Falcon 9
first-stage tank and the nine-Merlin pack. The capsule and the top of the adapter meet at exactly 1.905 m. The tank and engine are 3.70 m wide.

Preview it in the Metal bay from the repository root.

```sh
cargo run --locked -- --capture target/adapter-fit.png bay --craft examples/adapter-fit.craft
```

To edit and fly it, copy the craft into the game's design folder, then use
**VAB → Load** and select **Adapter fit**. On macOS the folder is
`~/Library/Application Support/Astral Explorers`. Other platforms use the
save locations listed in the [README](../README.md).

```sh
mkdir -p "$HOME/Library/Application Support/Astral Explorers"
cp -i examples/adapter-fit.craft "$HOME/Library/Application Support/Astral Explorers/Adapter fit.craft"
```

Right-click the LVSA between the capsule and tank. The top and bottom
diameter rows should both say **Matched**. Amber ticks mark the neighboring
faces. Drag either diameter away from its tick, then back close to it.
The normal 0.25 m grid snaps to a nearby face, including the capsule’s
exact 1.905 m diameter. Hold **Shift** for free movement in 0.001 m
steps and release Shift near the tick to restore snapping. The −/+ buttons nudge by 0.01 m, or
0.10 m with **Ctrl** held. Try each row, close the panel, and press **Z**
to undo the last drag.
