//! All platform pointers stay inside this module. AppKit drives the event loop on
//! the main thread. Metal copies our slices synchronously before returning.
mod flag;
#[path = "glyph_layout.rs"]
mod glyph_layout;
#[path = "local_lights.rs"]
mod local_lights;
mod terrain_maps;
use astral_explorers::render::{
    Draw, Effect, Glyph, Header, Portrait, RecordedFrame, THUMBNAIL_BYTES, Thumbnail,
};
pub use astral_explorers::render::{Scene, Shape as Vertex};
pub(crate) use flag::yex_flag;
use glyph_layout::GlyphLayout;
use std::{
    ffi::{CString, c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::OnceLock,
};
pub const LEFT: usize = 128;
pub const RIGHT: usize = 129;
pub const UP: usize = 130;
pub const DOWN: usize = 131;
pub const SHIFT: usize = 132;
pub const CONTROL: usize = 133;
/// Edge for a period press with Option held at key-down.
pub const OPTION_PERIOD: usize = 134;
pub const OPTION_CLICK: usize = 135;
pub const SHIFT_TAB: usize = 136;
pub const DOUBLE_CLICK: usize = 137;
pub const ALT: usize = 138;
pub const MIDDLE: usize = 139;
pub const MIDDLE_DOUBLE_CLICK: usize = 140;
/// Additional edges sampled with the ordinary key at key-down.
pub const ALT_A: usize = 141;
pub const ALT_R: usize = 142;
pub const CONTROL_DELETE: usize = 149;

// Logical points, in the same top-left-origin safe-area viewport as mx/my.
pub const TOUCH_DOWN: u32 = 0;
pub const TOUCH_MOVE: u32 = 1;
pub const TOUCH_UP: u32 = 2;
pub const TOUCH_CANCEL: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchEvent {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub phase: u32,
    pub _reserved: u32,
}
#[cfg(target_os = "ios")]
#[repr(C)]
#[derive(Clone, Default)]
pub(crate) struct TouchBatch {
    pointer_id: u64,
    count: u32,
    cancelled: u32,
    events: [TouchEvent; 32],
}

#[derive(Clone)]
#[repr(C)]
pub struct Input {
    pub width: f32,
    pub height: f32,
    pub dt: f32,
    pub mx: f32,
    pub my: f32,
    pub scroll: f32,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub right_down: bool,
    pub right_pressed: bool,
    pub press_control: bool,
    pub keys: [u8; 256],
    pub hits: [u8; 256],
    /// Input-only callback on loss of keyboard focus. No drawable needed.
    pub focus_lost: bool,
    pub pilot_changed: bool,
    pub pilot_path: [u8; 1024],
    /// Ordered address edits: 1 replaces the field, 2 rejects a paste/overflow.
    pub address_edits: [u8; 16],
    /// Ordered UTF-8 edits this frame, zero-padded. Control bytes are
    /// select all (1), left/right (2/6), backspace (8), return (13),
    /// escape (27) and forward delete (127).
    pub text_edits: [u8; 256],
    /// Relative pointer motion since the last frame. Positive values point
    /// right and down, as for the UI pointer.
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub mouse_captured: bool,
    #[cfg(target_os = "ios")]
    pub(crate) touch: TouchBatch,
}
impl Input {
    pub fn touches(&self) -> &[TouchEvent] {
        #[cfg(target_os = "ios")]
        {
            &self.touch.events[..(self.touch.count as usize).min(self.touch.events.len())]
        }
        #[cfg(not(target_os = "ios"))]
        {
            &[]
        }
    }
    pub fn touches_cancelled(&self) -> bool {
        #[cfg(target_os = "ios")]
        {
            self.touch.cancelled != 0 || self.focus_lost
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.focus_lost
        }
    }
    pub fn touch_pointer_id(&self) -> Option<u64> {
        #[cfg(target_os = "ios")]
        {
            (self.touch.pointer_id != 0).then_some(self.touch.pointer_id)
        }
        #[cfg(not(target_os = "ios"))]
        {
            None
        }
    }
    // Suppressing input must also terminate any captured gesture.
    pub fn clear_touches(&mut self) {
        #[cfg(target_os = "ios")]
        {
            self.touch.count = 0;
            self.touch.pointer_id = 0;
            self.touch.cancelled = 1;
        }
    }
    pub fn pilot_file(&self) -> Option<&std::path::Path> {
        use std::ffi::CStr;
        if self.pilot_path[0] == 0 {
            return None;
        }
        let path = CStr::from_bytes_until_nul(&self.pilot_path).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            Some(std::path::Path::new(std::ffi::OsStr::from_bytes(
                path.to_bytes(),
            )))
        }
        #[cfg(windows)]
        {
            Some(std::path::Path::new(path.to_str().ok()?))
        }
    }
}
pub struct Text {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: u32,
    pub font: u32,
    pub text: String,
}

impl Input {
    /// Select a control path at the host boundary, including on idle frames.
    /// Another touch backend can supply a contact slice here with no UI changes.
    pub(crate) fn controls(&self) -> crate::controls::Controls<'_> {
        use crate::controls::{Controls, Touches};
        if cfg!(target_os = "ios") {
            Controls::Touch(Touches {
                events: self.touches(),
                primary: self.touch_pointer_id(),
                cancelled: self.touches_cancelled(),
            })
        } else {
            Controls::KeyboardMouse
        }
    }
}

pub struct Frame {
    pub capture_mouse: bool,
    pub vertices: Vec<Vertex>,
    pub thumbnails: crate::thumbnails::Thumbnails,
    pub portrait: Option<Portrait>,
    pub portrait_draws: Vec<Draw>,
    pub texts: Vec<Text>,
    pub active_labels: usize,
    pub scene: Scene,
    pub model: crate::spatial::Model,
    pub effects: Vec<Effect>,
    pub graphics: crate::graphics::Graphics,
    pub terrain: crate::landscape::Landscape,
    pub terrain_quality: crate::terrain_quality::TerrainQuality,
}
impl Frame {
    /// Filter the completed visual list before both lighting and sprites.
    /// Keep the original packet budget and order for every other effect.
    pub(crate) fn hide_flashes(&mut self) {
        self.effects.retain(|e| !local_lights::flash(e));
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            capture_mouse: false,
            vertices: Vec::new(),
            thumbnails: Default::default(),
            portrait: None,
            portrait_draws: Vec::new(),
            texts: Vec::new(),
            active_labels: 0,
            scene: [0.; 92],
            model: Default::default(),
            effects: Vec::new(),
            graphics: Default::default(),
            terrain: Default::default(),
            terrain_quality: Default::default(),
        }
    }
}
#[repr(C)]
struct Packet {
    vertices: *const Vertex,
    count: usize,
    letters: *const Glyph,
    letter_count: usize,
    scene: Scene,
    model: *const crate::vehicle::Vertex,
    indices: *const u32,
    model_count: usize,
    index_count: usize,
    active_count: usize,
    revision: u64,
    debris: *const crate::spatial::DebrisDraw,
    debris_count: usize,
    terrain: *const crate::landscape::Vertex,
    patch_count: usize,
    flex: *const [f32; 8],
    flex_count: usize,
    trees: *const crate::landscape::Tree,
    sprites: *const crate::landscape::Tree,
    tree_count: usize,
    sprite_count: usize,
    effects: *const Effect,
    effect_count: usize,
    albedo: *const u8,
    albedo_count: usize,
    albedo_revision: u64,
    thumbnails: *const Thumbnail,
    thumbnail_count: usize,
    thumbnail_pixels: *const u8,
    thumbnail_pages: usize,
    thumbnail_revision: u64,
    scenery_revision: u64,
    portrait: *const Portrait,
    portrait_draws: *const Draw,
    portrait_count: usize,
    lights: local_lights::Lighting,
    // Window request only. Recorded frames never take control of a cursor.
    capture_mouse: bool,
}
// Keep the packet, vertex strides and event layout checked at build time.
const _: () = {
    assert!(size_of::<Surface>() == 16);
    assert!(std::mem::offset_of!(Surface, viewport) == 8);
    assert!(size_of::<TouchEvent>() == 24);
    #[cfg(not(target_os = "ios"))]
    assert!(size_of::<Input>() == 1852);
    #[cfg(target_os = "ios")]
    {
        assert!(size_of::<Input>() == 2640);
        assert!(std::mem::offset_of!(Input, touch) == 1856);
        assert!(size_of::<TouchBatch>() == 784);
    }
    assert!(std::mem::offset_of!(Input, text_edits) == 1584);
    assert!(std::mem::offset_of!(Input, mouse_dx) == 1840);
    assert!(std::mem::offset_of!(Input, mouse_captured) == 1848);
    assert!(std::mem::offset_of!(Input, address_edits) == 1568);
    assert!(std::mem::offset_of!(Input, pilot_path) == 544);
    assert!(size_of::<Packet>() == 1048);
    assert!(std::mem::offset_of!(Packet, capture_mouse) == 1040);
    assert!(std::mem::offset_of!(Packet, lights) == 640);
    assert!(std::mem::offset_of!(Packet, portrait) == 616);
    assert!(std::mem::offset_of!(Packet, scenery_revision) == 608);
    assert!(std::mem::offset_of!(Packet, thumbnails) == 568);
    assert!(size_of::<Thumbnail>() == 20);
    assert!(size_of::<Portrait>() == 20);
    assert!(std::mem::offset_of!(Portrait, before) == 16);
    assert!(std::mem::offset_of!(Thumbnail, before) == 12);
    assert!(THUMBNAIL_BYTES == 128 * 128 * 4);
    assert!(std::mem::offset_of!(Packet, albedo) == 544);
    assert!(astral_explorers::render::ALBEDO_BYTES == 512 * 512 * 4);
    assert!(std::mem::offset_of!(Packet, effects) == 528);
    assert!(size_of::<Effect>() == 56);
    assert!(std::mem::offset_of!(Packet, trees) == 496);
    assert!(size_of::<crate::landscape::Tree>() == 32);
    assert!(std::mem::offset_of!(Packet, flex) == 480);
    assert!(std::mem::offset_of!(Packet, terrain) == 464);
    assert!(size_of::<crate::landscape::Vertex>() == 32);
    assert!(crate::landscape::COUNT == 81);
    assert!(std::mem::offset_of!(Packet, debris) == 448);
    assert!(size_of::<crate::spatial::DebrisDraw>() == 64);
    assert!(size_of::<crate::vehicle::Vertex>() == 40);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, pos) == 0);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, normal) == 12);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, color) == 24);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, part) == 28);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, logical) == 32);
    assert!(std::mem::offset_of!(crate::vehicle::Vertex, slot) == 36);
    assert!(std::mem::offset_of!(Packet, model) == 400);
    assert!(size_of::<Vertex>() == 12);
    assert!(std::mem::offset_of!(Vertex, color) == 8);
    assert!(size_of::<Glyph>() == 20);
    assert!(std::mem::offset_of!(Glyph, u) == 8);
    assert!(std::mem::offset_of!(Glyph, color) == 16);
    assert!(std::mem::offset_of!(Input, keys) == 30);
    assert!(std::mem::offset_of!(Input, focus_lost) == 542);
    assert!(std::mem::offset_of!(Packet, scene) == 32);
};
static ADVANCE: OnceLock<[f32; 384]> = OnceLock::new();

// Both native atlases hold ASCII. Decode other labels by scalar so the
// fallback occupies the same glyphs in measurement, layout, and the cache.
fn atlas_bytes(text: &str) -> impl Iterator<Item = u8> + '_ {
    let (ascii, unicode) = if text.is_ascii() {
        (text, "")
    } else {
        ("", text)
    };
    ascii.bytes().chain(unicode.chars().map(|c| match c {
        ' '..='~' => c as u8,
        '×' => b'x',
        '·' => b'|',
        '−' | '–' | '—' => b'-',
        '\u{a0}' | '\u{202f}' => b' ',
        _ => b'?',
    }))
}

fn glyph(b: u8, font: u32) -> usize {
    (font * 128) as usize
        + if (32..127).contains(&b) {
            b as usize
        } else {
            63
        }
}
pub fn measure(text: &str, size: f32, font: u32) -> f32 {
    let a = ADVANCE.get().expect("initialized font atlas");
    atlas_bytes(text).map(|b| a[glyph(b, font)]).sum::<f32>() * size / 48.
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Surface {
    pixels: [u32; 2],
    viewport: [f32; 2],
}
impl Surface {
    fn new(w: u32, h: u32) -> Self {
        Self {
            pixels: [w, h],
            viewport: [w as f32, h as f32],
        }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, PartialEq)]
enum Output {
    Window = 0,
    Capture = 1,
    Replay = 2,
}

struct Host<F> {
    draw: Option<F>,
    frame: Frame,
    glyphs: Vec<Glyph>,
    glyph_layout: GlyphLayout,
    #[cfg(feature = "civilian-profile")]
    glyph_probe: Option<glyph_layout::GlyphProbe>,
    panic: Option<Box<dyn std::any::Any + Send>>,
}
impl<F: FnMut(&Input, &mut Frame)> Host<F> {
    fn new(draw: Option<F>) -> Self {
        Self {
            frame: Frame::default(),
            draw,
            glyphs: Vec::new(),
            glyph_layout: GlyphLayout::default(),
            #[cfg(feature = "civilian-profile")]
            glyph_probe: glyph_layout::GlyphProbe::requested(),
            panic: None,
        }
    }

    fn draw(&mut self, input: &Input) -> Packet {
        let Some(draw) = &mut self.draw else {
            return self.packet();
        };
        self.frame.vertices.clear();
        self.frame.thumbnails.begin();
        self.frame.effects.clear();
        self.frame.capture_mouse = false;
        draw(input, &mut self.frame);
        self.frame.thumbnails.finish();
        // The native atlas advances are initialized once for this process.
        let labels = &self.frame.texts[..self.frame.active_labels];
        let adv = ADVANCE.get().unwrap();
        #[cfg(feature = "civilian-profile")]
        if let Some(probe) = &mut self.glyph_probe {
            probe.populate(&mut self.glyph_layout, labels, adv, &mut self.glyphs);
            return self.packet();
        }
        self.glyph_layout.populate(labels, adv, &mut self.glyphs);
        self.packet()
    }

    fn packet(&self) -> Packet {
        Packet {
            vertices: self.frame.vertices.as_ptr(),
            count: self.frame.vertices.len(),
            letters: self.glyphs.as_ptr(),
            letter_count: self.glyphs.len(),
            scene: self.frame.scene,
            model: self.frame.model.mesh.vertices.as_ptr(),
            indices: self.frame.model.mesh.indices.as_ptr(),
            model_count: self.frame.model.mesh.vertices.len(),
            index_count: self.frame.model.mesh.indices.len(),
            active_count: self.frame.model.active_count,
            revision: self.frame.model.revision,
            debris: self.frame.model.draws.as_ptr(),
            debris_count: self.frame.model.draws.len(),
            terrain: self.frame.terrain.vertices.as_ptr(),
            patch_count: self.frame.terrain.vertices.len() / crate::landscape::COUNT,
            flex: self.frame.model.flex.as_ptr(),
            flex_count: self.frame.model.active_flex,
            trees: self.frame.terrain.trees.models.as_ptr(),
            sprites: self.frame.terrain.trees.sprites.as_ptr(),
            tree_count: self.frame.terrain.trees.models.len(),
            sprite_count: self.frame.terrain.trees.sprites.len(),
            effects: self.frame.effects.as_ptr(),
            effect_count: self.frame.effects.len(),
            albedo: self.frame.model.mesh.imports.pixels.as_ptr(),
            albedo_count: self.frame.model.mesh.imports.pixels.len()
                / astral_explorers::render::ALBEDO_BYTES,
            albedo_revision: self.frame.model.mesh.imports.revision,
            thumbnails: self.frame.thumbnails.draws.as_ptr(),
            thumbnail_count: self.frame.thumbnails.draws.len(),
            thumbnail_pixels: self.frame.thumbnails.pixels.as_ptr(),
            thumbnail_pages: self.frame.thumbnails.pixels.len() / THUMBNAIL_BYTES,
            thumbnail_revision: self.frame.thumbnails.revision,
            scenery_revision: self.frame.terrain.output_revision(),
            portrait: self
                .frame
                .portrait
                .as_ref()
                .map_or(std::ptr::null(), std::ptr::from_ref),
            portrait_draws: self.frame.portrait_draws.as_ptr(),
            portrait_count: self.frame.portrait_draws.len(),
            lights: local_lights::collect(&self.frame.scene, &self.frame.effects),
            capture_mouse: self.frame.capture_mouse,
        }
    }

    // Consume the last completed capture once, outside the measured
    // callbacks. Transfer ownership of the resident arrays without copying.
    fn into_record(self, surface: Surface) -> RecordedFrame {
        let count = self.frame.model.active_count;
        let model = self.frame.model;
        let land = self.frame.terrain;
        RecordedFrame {
            header: Header {
                pixels: surface.pixels,
                viewport: surface.viewport,
                revision: model.revision,
                active_count: count.try_into().expect("index count"),
                active_flex: model.active_flex.try_into().expect("member count"),
                scene: self.frame.scene,
            },
            shapes: self.frame.vertices,
            glyphs: self.glyphs,
            vertices: model.mesh.vertices,
            indices: model.mesh.indices,
            poses: model.flex,
            draws: model.draws,
            terrain: land.vertices,
            trees: land.trees.models,
            sprites: land.trees.sprites,
            effects: self.frame.effects,
            albedo: model.mesh.imports.pixels,
            thumbnails: self.frame.thumbnails.draws,
            thumbnail_pixels: self.frame.thumbnails.pixels,
            portraits: self.frame.portrait.into_iter().collect(),
            portrait_draws: self.frame.portrait_draws,
        }
    }
}

impl Host<fn(&Input, &mut Frame)> {
    fn from_record(record: RecordedFrame) -> Self {
        let mut host = Self::new(None);
        let h = record.header;
        host.frame.vertices = record.shapes;
        host.frame.thumbnails.draws = record.thumbnails;
        host.frame.thumbnails.pixels = record.thumbnail_pixels;
        host.frame.portrait = record.portraits.first().copied();
        host.frame.portrait_draws = record.portrait_draws;
        host.glyphs = record.glyphs;
        host.frame.scene = h.scene;
        host.frame.effects = record.effects;
        let model = &mut host.frame.model;
        model.mesh.vertices = record.vertices;
        model.mesh.indices = record.indices;
        model.mesh.imports.pixels = record.albedo;
        model.revision = h.revision;
        model.active_count = h.active_count as usize;
        model.active_flex = h.active_flex as usize;
        model.flex = record.poses;
        model.draws = record.draws;
        let land = &mut host.frame.terrain;
        land.vertices = record.terrain;
        land.trees.models = record.trees;
        land.trees.sprites = record.sprites;
        host
    }
}
type Callback = extern "C" fn(*mut c_void, *const Input, *mut Packet, *const [f32; 384]) -> bool;
pub(crate) fn lan_address() -> std::net::Ipv4Addr {
    // SAFETY: the adapter returns a host-order integer by value. All
    // interface pointers stay in the call and are freed before return.
    let addr = std::net::Ipv4Addr::from(unsafe { kl_lan_address() });
    if addr.is_private() || addr.is_link_local() {
        addr
    } else {
        std::net::Ipv4Addr::LOCALHOST
    }
}

// SAFETY: native/host.m mirrors these repr(C) records and uses the macOS C ABI.
// kl_run_with_assets is synchronous and calls the callback serially on the invoking thread.
unsafe extern "C" {
    fn kl_frame_worker();
    fn kl_lan_address() -> u32;
    #[cfg(test)]
    fn kl_resident_bytes() -> u64;
    fn kl_run_with_assets(
        host: *mut c_void,
        cb: Callback,
        name: *const c_char,
        surface: *mut Surface,
        mode: Output,
        assets: *const terrain_maps::Assets,
    ) -> bool;
}
pub(crate) fn frame_worker() {
    // SAFETY: only changes scheduling for the calling thread. No data crosses the ABI.
    unsafe { kl_frame_worker() }
}

#[cfg(test)]
pub fn resident_bytes() -> u64 {
    // SAFETY: the host reads its own Mach task without borrowing Rust data.
    unsafe { kl_resident_bytes() }
}

extern "C" fn callback<F: FnMut(&Input, &mut Frame)>(
    ptr: *mut c_void,
    i: *const Input,
    out: *mut Packet,
    adv: *const [f32; 384],
) -> bool {
    // SAFETY: kl_run_with_assets holds the unique borrow of this exact Host<F> for the call.
    // The main-thread delegate prevents re-entry. No code outside this module
    // can obtain this private callback. All passed records are disjoint.
    let h = unsafe { &mut *ptr.cast::<Host<F>>() };
    if h.panic.is_some() {
        return false;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the renderer owns an initialized 384-element metrics table
        // and a valid immutable Input for the duration of this callback.
        ADVANCE.get_or_init(|| unsafe { *adv });
        // SAFETY: i points to a live C Input. No reference escapes draw().
        h.draw(unsafe { &*i })
    }));
    match result {
        Ok(packet) => {
            // SAFETY: the host supplies one aligned writable Packet. It copies
            // the uploaded slices before the next callback or the destruction of Host.
            unsafe { out.write(packet) }
            true
        }
        Err(e) => {
            h.panic = Some(e);
            false
        }
    }
}
#[cfg(all(test, metal_host))]
#[path = "metal_contract.rs"]
mod metal_contract;

#[cfg(metal_host)]
const SHADER: &str = concat!(
    include_str!("../native/atmosphere.metal"),
    "\n",
    include_str!("../native/clouds.metal"),
    "\n",
    include_str!("../native/sky.metal"),
    "\n",
    include_str!("../native/scenery.metal"),
    "\n",
    include_str!("../native/navball.metal"),
    "\n",
    include_str!("../native/pipeline.metal"),
    "\n",
    include_str!("../native/terrain.metal"),
    "\n",
    include_str!("../native/trees.metal"),
    "\n",
    include_str!("../native/effects.metal")
);

#[cfg(not(metal_host))]
const SHADER: &str = "";

// Resolve what can be resolved before an output is created. Comparing
// metadata alone misses a future slot reached through a symlinked parent.
fn prospective_path(path: &std::path::Path, depth: usize) -> Option<std::path::PathBuf> {
    if depth == 0 {
        return None;
    }
    if let Ok(resolved) = path.canonicalize() {
        return Some(resolved);
    }
    if let Ok(target) = std::fs::read_link(path) {
        let target = if target.is_absolute() {
            target
        } else {
            path.parent()?.join(target)
        };
        return prospective_path(&target, depth - 1);
    }
    // If a future directory contains a parent step, resolve its prefix
    // first rather than assuming the unresolved lexical path is unique.
    if matches!(
        path.components().next_back(),
        Some(std::path::Component::ParentDir)
    ) {
        let mut parent = prospective_path(path.parent()?, depth - 1)?;
        parent.pop();
        return Some(parent);
    }
    let name = path.file_name()?;
    let parent = path.parent()?;
    let parent = if parent.as_os_str().is_empty() {
        std::path::Path::new(".")
    } else {
        parent
    };
    Some(prospective_path(parent, depth - 1)?.join(name))
}

fn same_file(a: impl AsRef<std::path::Path>, b: impl AsRef<std::path::Path>) -> bool {
    let (a, b) = (a.as_ref(), b.as_ref());
    if a == b {
        return true;
    }
    if let (Some(a), Some(b)) = (prospective_path(a, 64), prospective_path(b, 64))
        && (a == b
            || cfg!(windows)
                && a.as_os_str()
                    .as_encoded_bytes()
                    .eq_ignore_ascii_case(b.as_os_str().as_encoded_bytes()))
    {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((a.metadata(), b.metadata()), (Ok(l),Ok(r)) if l.dev() == r.dev() && l.ino() == r.ino())
    }
    #[cfg(windows)]
    {
        same_file::is_same_file(a, b).unwrap_or(false)
    }
}

pub(crate) fn protect_capture_input(file: &std::path::Path, png: &str) -> Result<(), &'static str> {
    if same_file(file, png)
        || std::env::var_os("ASTRAL_EXPLORERS_RECORD_FRAME").is_some_and(|p| same_file(file, p))
    {
        return Err("Choose separate paths for flight data and capture outputs");
    }
    Ok(())
}

fn invoke<F: FnMut(&Input, &mut Frame)>(
    name: &str,
    mut surface: Surface,
    mode: Output,
    mut host: Host<F>,
) -> bool {
    let record = (mode == Output::Capture)
        .then(|| std::env::var_os("ASTRAL_EXPLORERS_RECORD_FRAME"))
        .flatten();
    if record.as_deref().is_some_and(|path| same_file(path, name)) {
        eprintln!("Choose separate paths for the PNG and frame record");
        return false;
    }
    let Ok(title) = CString::new(name) else {
        return false;
    };
    let code = CString::new(SHADER).unwrap();
    let assets = terrain_maps::Assets::new(code.as_ptr());
    // SAFETY: host, surface, assets and both strings live until kl_run_with_assets returns.
    // All pixels are static. The GPU receives copies, never Rust refs.
    // callback<F> agrees with the concrete type hidden behind the context.
    let ok = unsafe {
        kl_run_with_assets(
            (&raw mut host).cast(),
            callback::<F>,
            title.as_ptr(),
            &mut surface,
            mode,
            &assets,
        )
    };
    if let Some(panic) = host.panic.take() {
        std::panic::resume_unwind(panic)
    }
    if ok && let Some(path) = record {
        // The PNG may not have existed before capture. Catch aliases
        // through symlinks or relative paths before opening the record.
        if same_file(&path, name) {
            eprintln!("Frame record would overwrite the PNG");
            return false;
        }
        if let Err(err) = host
            .into_record(surface)
            .encode()
            .and_then(|bytes| std::fs::write(path, bytes))
        {
            eprintln!("Could not save frame ({err})");
            return false;
        }
    }
    ok
}
pub fn run<F: FnMut(&Input, &mut Frame)>(title: &str, w: u32, h: u32, draw: F) {
    assert!(
        invoke(
            title,
            Surface::new(w, h),
            Output::Window,
            Host::new(Some(draw))
        ),
        "Desktop window initialization failed"
    )
}
pub fn screenshot<F: FnMut(&Input, &mut Frame)>(path: &str, w: u32, h: u32, draw: F) -> bool {
    invoke(
        path,
        Surface::new(w, h),
        Output::Capture,
        Host::new(Some(draw)),
    )
}

pub fn replay(source: &str, out: &str) -> Result<(), &'static str> {
    if same_file(source, out) {
        return Err("Choose separate paths for the frame record and PNG");
    }
    let frame = RecordedFrame::load(source).map_err(|e| {
        eprintln!("Could not read frame ({e})");
        "Frame replay failed"
    })?;
    let surface = Surface {
        pixels: frame.header.pixels,
        viewport: frame.header.viewport,
    };
    invoke(out, surface, Output::Replay, Host::from_record(frame))
        .then_some(())
        .ok_or("Failed to render recorded frame")
}

/// Input fixture for exercising the UI without a window or native font metrics.
#[cfg(any(test, feature = "civilian-profile"))]
pub(crate) fn test_input() -> Input {
    ADVANCE.get_or_init(|| [24.; 384]);
    Input {
        width: 1340.,
        height: 850.,
        dt: 1. / 60.,
        mx: 0.,
        my: 0.,
        scroll: 0.,
        down: false,
        pressed: false,
        released: false,
        right_down: false,
        right_pressed: false,
        press_control: false,
        keys: [0; 256],
        hits: [0; 256],
        focus_lost: false,
        pilot_changed: false,
        pilot_path: [0; 1024],
        address_edits: [0; 16],
        text_edits: [0; 256],
        mouse_dx: 0.,
        mouse_dy: 0.,
        mouse_captured: false,
        #[cfg(target_os = "ios")]
        touch: TouchBatch::default(),
    }
}

#[test]
fn mouse_capture_requires_a_live_request_each_frame() {
    let mut host = Host::new(Some(|i: &Input, f: &mut Frame| {
        if i.pressed {
            f.capture_mouse = true;
        }
    }));
    let mut i = test_input();
    i.pressed = true;
    assert!(host.draw(&i).capture_mouse);
    assert!(!host.draw(&test_input()).capture_mouse);
    assert!(host.draw(&i).capture_mouse);
    let mut replay = Host::from_record(host.into_record(Surface::new(1280, 720)));
    assert!(!replay.draw(&i).capture_mouse);
}

#[test]
fn t08_replay_reuses_the_final_arrays_without_game_or_font_callbacks() {
    let surface = Surface {
        pixels: [3456, 2234],
        viewport: [1728., 1117.],
    };
    let mut game = crate::Game::default();
    game.scenarios();
    let mut host = Host::new(Some(|i: &Input, f: &mut Frame| game.render(i, f)));
    let mut i = test_input();
    [i.width, i.height] = surface.viewport;
    host.draw(&i);
    // Retain prior storage but capture only this screen's glyphs and draws.
    i.hits[13] = 1; // Rover Track
    host.draw(&i);
    i.hits.fill(0);
    let original = host.draw(&i);
    assert_eq!(original.debris_count, 9);
    assert!(original.patch_count > 0 && original.letter_count > 0);
    let record = host.into_record(surface);
    let bytes = record.encode().unwrap();
    let mut replay = Host::from_record(RecordedFrame::decode(&bytes).unwrap());
    let first = replay.draw(&test_input());
    assert_eq!(first.active_count, original.active_count);
    assert_eq!(first.revision, original.revision);
    assert_eq!(first.letter_count, original.letter_count);
    for _ in 0..3 {
        let next = replay.draw(&i);
        assert_eq!(next.model, first.model);
        assert_eq!(next.terrain, first.terrain);
        assert_eq!(next.letters, first.letters);
        assert_eq!(next.debris, first.debris);
    }
    let after = replay.into_record(surface);
    assert!(after == record);
    assert!(after.encode().unwrap() == bytes);
}

/// Native writable application data directory. macOS retains its existing path.
pub(crate) fn data_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    #[cfg(not(target_os = "ios"))]
    let env_path = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    #[cfg(target_os = "macos")]
    {
        env_path("HOME").map(|p| p.join("Library/Application Support/Astral Explorers"))
    }
    #[cfg(target_os = "ios")]
    {
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn kl_ios_data_path(out: *mut c_char, cap: usize) -> bool;
        }
        let mut bytes = [0u8; 4096];
        // SAFETY: native Foundation writes at most cap bytes and returns
        // success only for a NUL-terminated filesystem representation.
        if !unsafe { kl_ios_data_path(bytes.as_mut_ptr().cast(), bytes.len()) } {
            return None;
        }
        let path = std::ffi::CStr::from_bytes_until_nul(&bytes).ok()?;
        Some(PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes())))
    }
    #[cfg(target_os = "linux")]
    {
        env_path("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| env_path("HOME").map(|p| p.join(".local/share")))
            .map(|p| p.join("astral-explorers"))
    }
    #[cfg(target_os = "windows")]
    {
        env_path("LOCALAPPDATA").map(|p| p.join("Astral Explorers"))
    }
}

#[cfg(any(test, feature = "civilian-profile"))]
#[path = "../benchmarks/spaceplane/cpu.rs"]
pub(crate) mod civilian_cpu_profile;

#[cfg(test)]
#[path = "../benchmarks/spaceplane/acceptance.rs"]
mod survey_acceptance;

#[cfg(test)]
#[path = "../benchmarks/frame/mars-soil/views.rs"]
mod mars_soil;

#[test]
fn future_capture_output_aliases_are_recognized() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("astral-capture-paths-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let run = root.join("run");
    fs::create_dir(&run).unwrap();
    let slot = run.join("future/1.kms");
    assert!(same_file(&slot, root.join("run/../run/future/1.kms")));
    assert!(same_file(&slot, run.join("future/../future/1.kms")));
    assert!(!same_file(&slot, run.join("future/0.kms")));
    assert!(!slot.exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&run, root.join("alias")).unwrap();
        assert!(same_file(&slot, root.join("alias/future/1.kms")));
        std::os::unix::fs::symlink("run/future/1.kms", root.join("dangling")).unwrap();
        assert!(same_file(&slot, root.join("dangling")));
    }
    fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
pub(crate) fn test_record(game: &mut crate::Game, i: &Input) -> RecordedFrame {
    let mut host = Host::new(Some(|i: &Input, f: &mut Frame| game.render(i, f)));
    host.draw(i);
    host.into_record(Surface::new(i.width as u32, i.height as u32))
}
