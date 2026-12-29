# Yaktoron Performance review

Open [index.html](index.html) directly in Chrome. The player starts paused.
Choose an expression to inspect it, or play the full eight-second clip
at 1× or 0.25×. Face and Full body share the same pose, time and camera
angle. Front and Three-quarter change the viewing angle. Reset camera
returns to the front face view. Space plays or pauses and the arrow keys
seek by 0.1 s outside form controls. All controls are reachable by Tab.

Select a swatch to inspect an exact base color. **Randomize pilot** draws
one of seven standard palettes with equal probability within their 99%
share and adds independent normal noise (σ = 0.05) to each normalized
sRGB channel. The remaining 1% use unmodified lime `#BADA55`. The selected
tone stays fixed while scrubbing or changing cameras. The first swatch
restores the original lilac.

Each palette includes a blush and a fingertip color. Their swatches show
the center of the cheek and the unshaded tip in sRGB. Randomizing the
skin keeps these two colors tied to the selected palette. Choose **Full
body** and **Three-quarter** to see the fingertips. The preview follows
the bare fingers and thumbs on both pairs of hands. In flight the same
accents appear on the glove tips. The original pearl spots, antenna
tips and toes keep their own markings.

The player uses the validated 30-toml-glb face export from
`/private/tmp/astral-30-toml-glb-a1de8060/target/30-toml-glb/after/face.glb`.
It decodes to 11,120,492 bytes with SHA-256
`0036ec8948a226074454f93bd87a7c5f43b1af8b158a2673049d365a71f10c29`.
The local asset contains the complete GLB as gzip and base64. The review
plays Performance on the actual exported skin and meshes with vertex
colours, seven position and normal morph targets, and 47 joints. It
interpolates translations and morph weights linearly and uses
shortest-path quaternion interpolation for rotations. Both antennae
move with the exported joint channels. Review lighting and the camera
are set by the player.

| Clip time | Review landmark |
|---|---|
| 0.90 s | Upper eye leads the glance |
| 1.70 s | Three eyes widen |
| 2.63 s | Full blink |
| 4.54 s | Lower eyes lead the sideways glance |
| 6.40 s | One-eye wink |

[Full blink](review/blink.jpg) · [One-eye wink](review/wink.jpg) ·
[Three-quarter full body](review/full-body.jpg) · [390 px face view](review/narrow.jpg)

The player uses WebGL 2 and the browser's gzip DecompressionStream.
Chrome was checked on an Apple M3 Max with ANGLE Metal. The browser
check observed only local file requests. Visual review of the character
remains open with the player.

## Reproduce the checks

From the sparse worktree root:

```sh
python3 -B Demos/yaktoron-face/pack.py \
  /private/tmp/astral-30-toml-glb-a1de8060/target/30-toml-glb/after/face.glb
/opt/homebrew/opt/node@18/bin/node Demos/yaktoron-face/test-rig.cjs
/opt/homebrew/opt/node@18/bin/node Demos/yaktoron-face/test-browser.cjs
```

`test-rig.cjs` verifies the decoded SHA-256, 153,904 triangles, animation
channels, landmark weight interpolation and motion in both antenna
joints. `test-browser.cjs` opens the local file with reduced motion
enabled and checks the paused start, replay, 1× and quarter speed,
scrubbing, keyboard seek, all five landmarks, camera reset,
and visible face and full-body bounds at desktop and 390 px widths.
It also checks eight distinct sets of skin, blush and fingertip colors,
the rare selection and the randomize button. With the pose and base
color fixed, changing each accent alone must change the rendered pixels
and preserve the silhouette. Restoring it must reproduce the first frame.
An optional output directory saves the four original views, eight face
previews and a full-body lime view. The browser check uses the installed
Chrome binary.
