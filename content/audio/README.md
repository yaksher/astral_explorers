# Flight sound layers

These original effects were generated with OpenAI Sound for Astral Explorers. The game embeds the edited clips in the desktop binary. Each file contains headerless mono signed 16-bit little-endian PCM at 24 kHz. Keep the ends of one-shots at zero so playback can interpolate the last frame cleanly.

- `strike` and `fragments` split the initial metal strike from the loose pieces in the same take. The mixer can ring a panel without breaking it.
- `blast` contains the first 1.38 seconds of a tank explosion after trimming the lead-in. The mixer supplies the initial crack and a separate atmospheric rumble.
- `exhaust` loops five seconds of steady rocket thrust with a 700 ms equal-power crossfade across the join. [The rocket voice](../../src/sound/rocket.rs) changes the playback rate as chamber pressure builds.

The clips are downmixed, band-limited, resampled and faded offline. Pitch, envelope, level, stereo position and cabin filtering run in [the game mixer](../../src/sound.rs). To audition a layer on its own, use `ffplay -f s16le -ar 24000 -ch_layout mono content/audio/strike.s16le`.
