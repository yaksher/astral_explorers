//! Cache the local editor art separately from the assembled vehicle. Only
//! visible pages go to Metal or a frame recording, once per distinct part.
use crate::part_preview::{PHASES, Preview, Scratch};
use astral_explorers::{
    craft::Part,
    render::{MAX_THUMBNAILS, THUMBNAIL_BYTES, Thumbnail},
};
use std::{collections::HashMap, fs::File, io::Read, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Static(Part),
    Mesh(Part, u16),
}

#[derive(Default)]
pub(crate) struct Thumbnails {
    cache: HashMap<Part, Option<Vec<u8>>>,
    pages: Vec<Page>,
    visible: Vec<Page>,
    previews: HashMap<Part, Option<Preview>>,
    scratch: Scratch,
    hover: Option<(Part, f32)>,
    hover_seen: bool,
    attempted: Vec<Part>,
    capture_age: Option<f32>,
    pub draws: Vec<Thumbnail>,
    pub pixels: Vec<u8>,
    pub revision: u64,
}

fn read_icon(path: &Path) -> Option<Vec<u8>> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() != THUMBNAIL_BYTES as u64 {
        return None;
    }
    let mut bytes = vec![0; THUMBNAIL_BYTES];
    File::open(path).ok()?.read_exact(&mut bytes).ok()?;
    bytes.chunks_exact(4).any(|p| p[3] > 0).then_some(bytes)
}

fn load(part: Part) -> Option<Vec<u8>> {
    let spec = part.spec();
    let mut bytes = if !spec.thumbnail.is_empty()
        && let Some(bytes) = read_icon(Path::new(&*spec.thumbnail))
    {
        bytes
    } else {
        crate::vehicle::render_thumbnail(Path::new(&*spec.model))?
    };
    // Premultiply before filtering and generating mipmaps so transparent
    // texels don't leave a dark fringe around a small silhouette.
    for [r, g, b, a] in bytes.as_chunks_mut::<4>().0 {
        for channel in [r, g, b] {
            *channel = ((u16::from(*channel) * u16::from(*a) + 127) / 255) as u8;
        }
    }
    Some(bytes)
}

impl Thumbnails {
    pub fn begin(&mut self) {
        self.draws.clear();
        self.visible.clear();
        self.hover_seen = false;
        self.attempted.clear();
    }

    pub fn push(&mut self, part: Part, x: f32, y: f32, size: f32, before: usize) -> bool {
        if self.draws.len() >= MAX_THUMBNAILS {
            return false;
        }
        if self.cache.len() >= MAX_THUMBNAILS && !self.cache.contains_key(&part) {
            self.cache
                .retain(|p, _| self.visible.contains(&Page::Static(*p)));
        }
        if self
            .cache
            .entry(part)
            .or_insert_with(|| load(part))
            .is_none()
        {
            return false;
        }
        self.draw_page(Page::Static(part), x, y, size, before);
        true
    }

    pub(crate) fn capture_hover_age(&mut self, seconds: f32) {
        self.capture_age = Some(seconds);
    }

    pub(crate) fn push_preview(
        &mut self,
        part: Part,
        x: f32,
        y: f32,
        size: f32,
        before: usize,
        hover_time: Option<f32>,
    ) -> bool {
        if self.draws.len() >= MAX_THUMBNAILS {
            return false;
        }
        let phase = if let Some(time) = hover_time {
            let start = match self.hover {
                Some((p, start)) if p == part && time >= start => start,
                _ => time,
            };
            self.hover = Some((part, start));
            self.hover_seen = true;
            (self.capture_age.unwrap_or((time - start).max(0.)) * 20.)
                .floor()
                .rem_euclid(PHASES as f32) as u16
        } else {
            0
        };
        if !self.attempted.contains(&part) {
            self.attempted.push(part);
        }
        if !self.previews.contains_key(&part) {
            // A large imported catalogue must not grow a second vehicle-sized
            // texture cache without bound. Over-budget tiles retain their
            // existing static fallback instead of allocating animation data.
            const LIMIT: usize = 64 << 20;
            let used = self
                .previews
                .values()
                .flatten()
                .map(Preview::cache_bytes)
                .sum::<usize>();
            let preview = if used < LIMIT {
                Preview::new(part, &mut self.scratch)
                    .filter(|preview| preview.cache_bytes() <= LIMIT - used)
            } else {
                None
            };
            self.previews.insert(part, preview);
        }
        let Some(preview) = self.previews.get_mut(&part).and_then(Option::as_mut) else {
            return false;
        };
        let phase = if preview.animate(phase, &mut self.scratch) {
            phase
        } else {
            0
        };
        self.draw_page(Page::Mesh(part, phase), x, y, size, before);
        true
    }

    fn draw_page(&mut self, key: Page, x: f32, y: f32, size: f32, before: usize) {
        let page = self
            .visible
            .iter()
            .position(|&p| p == key)
            .unwrap_or_else(|| {
                self.visible.push(key);
                self.visible.len() - 1
            });
        self.draws.push(Thumbnail {
            x,
            y,
            size,
            before: before as u32,
            page: page as u32,
        });
    }

    pub fn finish(&mut self) {
        if !self.hover_seen {
            self.hover = None;
        }
        // A page change retires geometry and textures that cannot be drawn.
        self.previews
            .retain(|part, _| self.attempted.contains(part));
        if self.visible == self.pages {
            return;
        }
        self.pixels.clear();
        self.pixels.reserve(self.visible.len() * THUMBNAIL_BYTES);
        for page in &self.visible {
            let pixels = match page {
                Page::Static(part) => self.cache[part].as_ref().unwrap(),
                Page::Mesh(part, phase) => {
                    let p = self.previews[part].as_ref().unwrap();
                    if *phase == 0 { &p.default } else { &p.moving }
                }
            };
            self.pixels.extend_from_slice(pixels);
        }
        std::mem::swap(&mut self.pages, &mut self.visible);
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{
        parts,
        stock::{Core, Tank},
    };

    #[test]
    fn unchanged_art_reuses_pages_even_when_moved_and_scrolling_replaces_them() {
        let mut art = Thumbnails::default();
        art.cache.insert(Core, Some(vec![17; THUMBNAIL_BYTES]));
        art.cache.insert(Tank, Some(vec![44; THUMBNAIL_BYTES]));
        for x in [0., 10.] {
            art.begin();
            assert!(art.push(Core, x, 0., 42., 6));
            assert!(art.push(Tank, 80., 0., 42., 9));
            assert!(art.push(Core, 120., 16., 24., 9));
            art.finish();
            assert_eq!(art.draws[0].x, x);
            assert_eq!(art.draws[2].page, 0);
            assert_eq!(art.draws[2].before, 9);
            assert_eq!(art.pixels.len(), 2 * THUMBNAIL_BYTES);
            assert_eq!(art.revision, 1);
        }
        art.begin();
        assert!(art.push(Tank, 0., 0., 42., 3));
        art.finish();
        assert_eq!(art.revision, 2);
        assert_eq!(art.draws[0].page, 0);
        assert_eq!(art.pixels, vec![44; THUMBNAIL_BYTES]);
        art.begin();
        art.finish();
        assert!(art.draws.is_empty() && art.pixels.is_empty());
    }

    #[test]
    fn preview_cache_retires_unseen_parts_and_reuses_default_pages() {
        let mut art = Thumbnails::default();
        for _ in 0..2 {
            art.begin();
            assert!(art.push_preview(Core, 0., 0., 42., 0, None));
            assert!(art.push_preview(Tank, 50., 0., 42., 1, None));
            art.finish();
            assert_eq!(art.previews.len(), 2);
            assert_eq!(art.revision, 1);
        }
        art.begin();
        assert!(art.push_preview(Tank, 50., 0., 42., 0, None));
        art.finish();
        assert_eq!(art.previews.len(), 1);
        assert_eq!(art.revision, 2);
        art.begin();
        art.finish();
        assert!(art.previews.is_empty() && art.pixels.is_empty());
    }

    #[test]
    #[ignore = "requires a locally converted part catalogue"]
    fn installed_thumbnail_coverage() {
        let (mut imported, mut rendered) = (0, 0);
        for &part in parts().iter().filter(|p| !p.spec().model.is_empty()) {
            let spec = part.spec();
            let pixels = load(part).expect(&spec.name);
            assert_eq!(pixels.len(), THUMBNAIL_BYTES);
            if spec.thumbnail.is_empty() {
                rendered += 1;
            } else {
                let source = read_icon(Path::new(&*spec.thumbnail)).unwrap();
                assert!(
                    pixels
                        .iter()
                        .skip(3)
                        .step_by(4)
                        .eq(source.iter().skip(3).step_by(4))
                );
                imported += 1;
            }
            let mut coverage = 0;
            for (i, &[r, g, b, a]) in pixels.as_chunks::<4>().0.iter().enumerate() {
                assert!(r <= a && g <= a && b <= a);
                if a > 0 {
                    assert!((4..124).contains(&(i % 128)) && (4..124).contains(&(i / 128)));
                    coverage += 1;
                }
            }
            assert!(coverage > 0, "{}", spec.name);
        }
        assert!(imported + rendered > 0);
        eprintln!("{imported} imported thumbnails, {rendered} mesh previews");
    }
}
