# Adjustable adapter fit

[Adapter fit](adapter-fit.craft) is a four-part stack with a 1.25 m capsule,
a dry adapter, a 3.70 m tank and a nine-Merlin engine pack. The adapter joins
the capsule to the tank with independently fitted faces.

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

Right-click the adapter between the capsule and tank. The top and bottom
diameter rows should both say **Matched**. Amber ticks mark the neighboring
faces. Drag either diameter away from its tick, then drag back close to it
and release. The value snaps to the matching face. Hold **Shift** while
dragging for a free slide, then release Shift near the tick to restore
snapping. Try each row, close the panel, and press **Z** to undo the last drag.
