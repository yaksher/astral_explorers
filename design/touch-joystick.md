# Generic touch joystick

This is an independent vector-input UI widget. It has no vehicle, control,
physics, key, stage, throttle, or simulation bindings. The neutral preview
constructs no game session; it consists only of shape primitives.

## Touch ownership and coordinates

`astral_explorers::touch_joystick::Joystick` is fixed-size state, with at
most one owned `u64` contact ID. Its `Layout` places a fixed circular
control in the lower-left or lower-right safe corner. The visible size and
the circular acquisition area agree. A small/invalid available rectangle
hides the control rather than placing part of the target outside it. The
radius is clamped to 44–76 logical points, leaving a 12-point margin on all
sides. A viewport that is already the safe-area drawable uses zero insets.

Feed ordered native events in the same top-left logical points as the
layout. The numeric phases accepted by `handle_raw` are down (0), move (1),
up (2), cancel (3). On a down inside the circular target, if the stick is
unowned, it acquires that ID. Moves stay with that owner even outside the
target; another finger cannot steal it or be promoted on release. Down
outside the circle is not claimed. Axes are a Cartesian unit disk,
+X right, +Y up, with a radial 14% deadzone by default and a continuous
linear remap of the remaining radius. The knob visually follows the
clamped displacement, including motion inside the deadzone.

A router can offer an eligible contact to the joystick before other
recognizers, but it must not offer a down already owned by a modal/other UI.
If the widget returns true, that event belongs to the stick. Record the
exclusion at down-time and retain it through the terminal event (even
though `owner()` clears on up/cancel). If a native host mirrors a touch
into a mouse-compatible pointer, suppress the matching owned pointer as
well. Unrelated events remain available to other UI and camera gestures.
A layout change (rotation, resize or changed insets/corner) cancels the
current contact, returning its old ID; keep that ID excluded from new
gestures until its physical terminal event. Focus loss, overflow, screen
transition or a touch-batch cancellation must call `cancel()` and clear
the enclosing router's gesture state; do not synthesize new downs from
existing moves. Cancellation and release return exact zero axes.
An invalid coordinate or phase on the owning touch produces neutral axes
and retains the ID until a valid terminal event or global cancellation.

The host may call the pure widget with pointer-like test data. For the
current native touch boundary, the shape of the adapter is simply:

```rust,ignore
if touch_lifecycle_cancelled {
    stick.cancel();
    // Cancel the other recognizers; do not promote queued old touches.
} else {
    for event in ordered_touches {
        if /* routing grants the initial Down, or already owned */ {
            let consumed = stick.handle_raw(event.id, event.x, event.y, event.phase);
            // Keep exact-ID ownership and suppress a corresponding mirrored
            // pointer on consumed events, including terminal events.
        }
    }
}
```

There is no per-frame event allocation or internal event queue. This is the
widget contract only; a live iOS/iPadOS view still needs the routing and
lifecycle adapter, and a caller decides when it is visible.

## Drawing

`Joystick::paint` emits a bounded stream of ordinary disks, rings and
lines in straight RGBA, using the same ink/cool-blue palette as the app.
The idle/held state is indicated by knob position, an active ring and a
connector line, not by color alone. The painter is given host logical
points; with the desktop `draw::Canvas` scaling convention, divide X/Y,
radius and stroke width by `Canvas::scale` when passing geometry to the
Canvas, which applies that scale internally. A renderer may map the three
primitives to its existing circle, ring and line methods. The UI overlay
requires no new texture or glyph atlas.

The neutral preview example tessellates the same primitives into a
shape-only KFR record for ordinary native replay and provides an SVG
contact sheet of the same state/geometry. It includes phone portrait,
landscape and tablet safe-inset layouts, active drag, and a cancellation
fixture. The cancelled KFR is exactly equal to the idle record; the two
archived states differ in real emitted geometry.

```sh
cargo test --locked --no-default-features --lib touch_joystick
cargo test --locked --no-default-features --example touch_joystick_preview
cargo run --locked --no-default-features --example touch_joystick_preview -- target/touch-widget
```

Open `target/touch-widget/joystick.svg` or, on a compatible native CLI,
replay any of the `*.kfr` records. These are neutral shape-only previews,
not active gameplay nor proof of an iPhone/iPad-native rendering path.
