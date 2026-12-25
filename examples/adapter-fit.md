# Adjustable adapter fit

[Adapter fit](adapter-fit.craft) combines the Mercury Friendship 7 command
capsule, a resized dry Artemis launch vehicle stage adapter, a Falcon 9
first-stage tank and the nine-Merlin pack. The capsule's 1.905 m base rounds to
1.91 m on the adapter's centimetre grid. The tank and engine are 3.70 m wide.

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
faces. Drag either diameter away from its tick, then drag back close to it
and release. The value snaps to the matching face. Hold **Shift** while
dragging for a free slide, then release Shift near the tick to restore
snapping. Try each row, close the panel, and press **Z** to undo the last drag.
