//! Categories are organized by function, not by the order of the content
//! file. A row contains a single family. All parts and search keep the
//! flat catalogue order, including imported parts.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tile {
    Hardware(Part),
    Brace,
    Stand,
    Automatic,
}

impl Tile {
    const TOOLS: [Self; 3] = [Self::Brace, Self::Stand, Self::Automatic];

    fn label(self) -> &'static str {
        match self {
            Self::Hardware(p) => &p.spec().label,
            Self::Brace => "Rigid strut",
            Self::Stand => "Launch stand",
            Self::Automatic => "Auto stands",
        }
    }

    pub(super) fn help(self) -> &'static str {
        match self {
            Self::Hardware(_) => "Configure after placement",
            Self::Brace => "Join two fixed surfaces (L)",
            Self::Stand => "Fit a launch stand to the vehicle",
            Self::Automatic => "Toggle automatic launch stands",
        }
    }

    pub(super) fn draw_tool(self, g: &mut Canvas, b: Rect, hot: bool, automatic: bool) {
        tile_chrome(g, b, hot);
        let active = self == Self::Automatic && automatic;
        let color = if hot {
            GOLD
        } else if active {
            MINT
        } else {
            WHITE
        };
        if self == Self::Brace {
            let side = b.w.min(b.h - 18.) - 6.;
            if !g.f.thumbnails.push_strut(
                (b.cx() - side * 0.5) * g.scale,
                (b.y + 3.) * g.scale,
                side * g.scale,
                g.f.vertices.len(),
            ) {
                strut::icon(g, b.cx(), b.cy() - 6., color);
            }
        } else {
            // One tower and its yellow clamp for manual placement, a
            // mirrored pair for automatic placement.
            let pair = self == Self::Automatic;
            let bottom = b.bottom() - 21.;
            let top = b.y + 7.;
            let h = bottom - top;
            let x = b.cx() + if pair { 0. } else { 5. };
            let brace = if active { MINT } else { GOLD };
            g.rounded(rect(x - 6., top - 2., 12., h * 0.48), 3., STEEL);
            g.fill(rect(x - 4., top - 1., 3., h * 0.48 - 2.), WHITE);
            for dir in [-1., 1.].into_iter().take(if pair { 2 } else { 1 }) {
                let foot = x + dir * 17.;
                let head = top + h * 0.28;
                g.line((foot, head), (foot, bottom), 3., color);
                g.line((foot + dir * 6., bottom), (foot, head + 5.), 2., STEEL);
                g.line((foot, bottom - 5.), (x + dir * 6., head + 2.), 2., STEEL);
                g.line((foot, head), (x + dir * 4., head), 4., brace);
                g.fill(rect(foot - 7., bottom - 2., 14., 4.), brace);
            }
            if active {
                g.rounded(rect(b.right() - 13., b.y + 4., 9., 9.), 4., MINT);
            }
        }
        let width = crate::platform::measure(self.label(), 11., BOLD);
        let size = (11. * (b.w - 4.) / width).min(11.);
        g.center(
            b.cx(),
            b.bottom() - 10. - size * 0.6,
            size,
            color,
            BOLD,
            self.label(),
        );
    }
}

// The small numerical key orders families *within* each category. Sorting
// is stable, so the preset order within a family remains the author's.
fn family(tile: Tile) -> (u8, &'static str) {
    let Tile::Hardware(p) = tile else {
        return (1, "Bracing & stands");
    };
    let s = p.spec();
    match p.category() {
        Pods if s.probe => (2, "Probe cores"),
        Pods if matches!(
            p,
            Part::Tandem
                | Part::SwiftCockpit
                | Part::DoveFrontCabin
                | Part::AtrFrontCabin
                | Part::WrenCabin
        ) =>
        {
            (0, "Cockpits")
        }
        Pods => (1, "Command modules"),
        FuelTanks if s.liquid_only && s.name.ends_with("Fuselage") => (1, "Fuselages"),
        FuelTanks if s.liquid_only => (2, "Fuel only"),
        FuelTanks if s.monopropellant => (3, "Monopropellant"),
        FuelTanks => (0, "Propellant tanks"),
        Engines if s.prop_installation().is_some_and(|prop| prop.tractor) => (1, "Nose tractors"),
        Engines if s.prop_installation().is_some() => (2, "Aft pushers"),
        Engines if s.airbreathing => (0, "Jets"),
        Engines if s.ion_kw > 0. => (6, "Ion engines"),
        Engines if s.solid => (5, "Solid boosters"),
        Engines if p.motor() && s.nozzles().centers().len() > 1 => (4, "Engine clusters"),
        Engines => (3, "Liquid rockets"),
        Control if p.jet() => (0, "RCS thrusters"),
        Control if s.torque > 0. || s.roll_torque > 0. => (1, "Reaction wheels"),
        Control => (2, "Flight control"),
        Structural if p.box_member() || p == Part::Lattice => (0, "Trusses & panels"),
        Structural if p.bay() => (2, "Cargo bays"),
        Structural if p.adapter() || matches!(s.profile, Profile::Nose { .. }) => {
            (3, "Body & adapters")
        }
        Structural => (4, "Structure"),
        Coupling if p.docking_port() => (0, "Docking ports"),
        Coupling if p.rail() => (1, "Radial mounts"),
        Coupling => (2, "Separators"),
        Aerodynamics if s.control_surface => (1, "Control surfaces"),
        Aerodynamics if s.wing_area > 0. => (0, "Wings & fins"),
        Aerodynamics if matches!(s.profile, Profile::Nose { .. }) => (2, "Nose cones"),
        Aerodynamics if s.intake_kg_s > 0. => (3, "Air intakes"),
        Aerodynamics => (4, "Fairings & shields"),
        Ground if p.gear() => (2, "Landing legs"),
        Ground if s.hub_nm > 0. => (1, "Rover wheels"),
        Ground => (0, "Landing gear"),
        Electrical if p.leaves() > 1 => (1, "Folding arrays"),
        Electrical if s.solar > 0. => (0, "Fixed panels"),
        Electrical if s.generator > 0. => (3, "Generators"),
        Electrical => (2, "Batteries"),
        Utility if p.chute() => (0, "Recovery"),
        Utility if s.crew > 0 => (1, "Crew & habitats"),
        Utility if p.robotic() && !p.cannon() => (2, "Robotics"),
        Utility
            if s.ejection_energy > 0.
                || s.beam_energy > 0.
                || s.burst_energy > 0.
                || p.cannon() =>
        {
            (4, "Ordnance")
        }
        Utility => (3, "Payloads"),
    }
}

#[derive(Clone)]
struct Row {
    family: &'static str,
    count: usize,
    tiles: [Option<Tile>; COLUMNS],
}

#[derive(Default)]
pub(super) struct Sections {
    rows: Vec<Row>,
    count: usize,
}

impl Sections {
    pub(super) fn build(parts: &[Part], category: Category) -> Self {
        let mut tiles: Vec<_> = parts.iter().copied().map(Tile::Hardware).collect();
        if category == Group(Structural) {
            tiles.extend(Tile::TOOLS);
        }
        tiles.sort_by_key(|&tile| family(tile).0);
        let mut rows = Vec::new();
        for group in tiles.chunk_by(|&a, &b| family(a) == family(b)) {
            let (_, label) = family(group[0]);
            rows.extend(group.chunks(COLUMNS).map(|chunk| Row {
                family: label,
                count: group.len(),
                tiles: std::array::from_fn(|i| chunk.get(i).copied()),
            }));
        }
        Self {
            rows,
            count: tiles.len(),
        }
    }
}

pub(super) enum Listing<'a> {
    Grouped(&'a Sections),
    Flat(&'a [Part], [Option<Tile>; 3]),
}

impl FilterCache {
    pub(super) fn listing<'a>(
        &'a mut self,
        parts: &'a [Part],
        category: Category,
        query: &str,
    ) -> Listing<'a> {
        let stock = std::ptr::eq(parts, craft::parts());
        if stock && category != All && query.is_empty() {
            self.select(parts, category, query);
            return Listing::Grouped(&self.sections);
        }
        let mut extra = [None; 3];
        if stock && matches!(category, All | Group(Structural)) {
            let needle = NameQuery::new(query);
            for (slot, tool) in extra.iter_mut().zip(
                Tile::TOOLS
                    .into_iter()
                    .filter(|item| needle.in_name(item.label())),
            ) {
                *slot = Some(tool);
            }
        }
        Listing::Flat(self.select(parts, category, query), extra)
    }
}

impl Listing<'_> {
    pub(super) fn count(&self) -> usize {
        match self {
            Self::Grouped(s) => s.count,
            Self::Flat(parts, extra) => parts.len() + extra.iter().flatten().count(),
        }
    }

    // The scrollbar tracks complete rows. Count the empty cells at
    // family boundaries only when determining the extent of the grid.
    pub(super) fn slots(&self) -> usize {
        match self {
            Self::Grouped(s) => s.rows.len() * COLUMNS,
            Self::Flat(..) => self.count(),
        }
    }

    fn cell(&self, i: usize) -> Option<Tile> {
        match self {
            Self::Grouped(s) => s.rows.get(i / COLUMNS)?.tiles[i % COLUMNS],
            Self::Flat(parts, extra) if i >= parts.len() => {
                extra.get(i - parts.len()).copied().flatten()
            }
            Self::Flat(parts, _) => parts.get(i).copied().map(Tile::Hardware),
        }
    }

    /// Lay out the current page, repeating the first heading on a partial
    /// family. The exact same rectangles go to rendering and hit testing.
    pub(super) fn page(
        &self,
        g: &mut Canvas,
        grid: &Grid,
        first: usize,
        mut draw: impl FnMut(&mut Canvas, usize, Tile, Rect),
    ) {
        const HEADER: f32 = 21.;
        let start = first / COLUMNS;
        let count = grid
            .rows
            .min(self.slots().div_ceil(COLUMNS).saturating_sub(start));
        if count == 0 {
            return;
        }
        let header = |n: usize| -> Option<&Row> {
            let Self::Grouped(s) = self else {
                return None;
            };
            let row = &s.rows[n];
            (n == start || s.rows[n - 1].family != row.family).then_some(row)
        };
        let heads = (start..start + count)
            .filter(|&n| header(n).is_some())
            .count();
        let available = grid.pitch * grid.rows as f32 - HEADER * heads as f32;
        let pitch = (available / count as f32).min(grid.pitch);
        let mut y = grid.tile(0).y;
        for n in start..start + count {
            if let Some(row) = header(n) {
                let l = grid.tile(0).x;
                let r = grid.tile(COLUMNS - 1).right();
                g.fill(rect(l, y + 2., 3., 14.), MINT);
                g.txt(l + 8., y + 1., 12., WHITE, BOLD, row.family);
                let x = l + 16. + crate::platform::measure(row.family, 12., BOLD);
                g.fill(rect(x, y + 9., (r - 34. - x).max(0.), 1.), 0x758491aa);
                g.right(r - 3., y + 2., 11., MINT, MONO, row.count);
                y += HEADER;
            }
            for col in 0..COLUMNS {
                let i = n * COLUMNS + col;
                if let Some(tile) = self.cell(i) {
                    let mut b = grid.tile(col);
                    b.y = y;
                    b.h = pitch - GAP;
                    draw(g, i - first, tile, b);
                }
            }
            y += pitch;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    #[test]
    fn wren_parts_are_grouped_by_mount_and_command_role() {
        for (part, group) in [
            (Part::WrenCabin, "Cockpits"),
            (Part::WrenProp, "Nose tractors"),
            (Part::WrenProp180, "Nose tractors"),
            (Part::CaravanTurboprop, "Aft pushers"),
        ] {
            assert_eq!(family(Tile::Hardware(part)).1, group);
        }
    }

    #[test]
    fn heavy_wheels_can_be_picked_by_name_in_both_assembly_rooms() {
        for (part, group) in [
            (Part::KestrelGear, "Landing gear"),
            (Part::MammothGear, "Landing gear"),
            (Part::CondorGear, "Landing gear"),
            (Part::TrailWheel, "Rover wheels"),
            (Part::QuarryWheel, "Rover wheels"),
        ] {
            assert_eq!(family(Tile::Hardware(part)).1, group);
            for horizontal in [false, true] {
                let mut editor = Editor::with_design(Craft::empty(), "Wheel test", horizontal);
                editor.filter_parts(&part.spec().label).unwrap();
                editor.capture_category("Ground").unwrap();
                let b = tile(test_input().height, 0);
                let input = Input {
                    mx: b.cx(),
                    my: b.cy(),
                    pressed: true,
                    ..test_input()
                };
                editor.catalogue(
                    &mut Canvas::new(&mut Frame::default(), &input),
                    craft::parts(),
                    0.,
                );
                assert_eq!(editor.grip.unwrap().source, Source::New(part));
            }
        }
    }

    #[test]
    fn family_pages_account_for_every_part_and_stay_clear_of_controls() {
        let mut cache = FilterCache::default();
        for category in Category::tabs(craft::parts()).skip(1) {
            let listing = cache.listing(craft::parts(), category, "");
            let Listing::Grouped(groups) = &listing else {
                unreachable!()
            };
            let mut actual: Vec<_> = groups
                .rows
                .iter()
                .flat_map(|row| row.tiles)
                .flatten()
                .filter_map(|item| {
                    if let Tile::Hardware(p) = item {
                        Some(p.spec().code)
                    } else {
                        None
                    }
                })
                .collect();
            let mut expected: Vec<_> = craft::parts()
                .iter()
                .copied()
                .filter(|&p| category.includes(p))
                .map(|p| p.spec().code)
                .collect();
            expected.sort_unstable();
            actual.sort_unstable();
            assert_eq!(actual, expected, "{}", category.name());
            for h in [850., 1020., 1458.] {
                let grid = Grid::new(h, listing.slots());
                let last = groups.rows.len().saturating_sub(grid.rows);
                for first in [0, last / 2, last] {
                    let mut frame = Frame::default();
                    let input = Input {
                        height: h,
                        ..test_input()
                    };
                    let mut g = Canvas::new(&mut frame, &input);
                    listing.page(&mut g, &grid, first * COLUMNS, |_, _, _, b| {
                        assert!(b.h >= 54. && b.bottom() < bounds(h).bottom() - HELP);
                        assert!(b.x >= TAB_RAIL && b.right() < LEFT);
                    });
                    assert_eq!(frame.texts[0].text, groups.rows[first].family);
                }
            }
        }
    }

    #[test]
    fn jet_heading_and_picking_follow_the_actual_tiles() {
        let mut e = Editor::default();
        e.capture_category("Engines").unwrap();
        let mut input = test_input();
        let mut frame = Frame::default();
        let list = e.catalogue_filter.listing(craft::parts(), e.category, "");
        let grid = Grid::new(input.height, list.slots());
        let mut jets = vec![];
        list.page(
            &mut Canvas::new(&mut frame, &input),
            &grid,
            0,
            |_, _, tile, b| {
                if family(tile).1 == "Jets" {
                    let Tile::Hardware(p) = tile else {
                        unreachable!()
                    };
                    assert!(p.spec().airbreathing && p.spec().shaft_power_kw() == 0.);
                    jets.push((p, b));
                }
            },
        );
        assert!(jets.iter().any(|&(p, _)| p == Part::Spear));
        assert_eq!(frame.texts[0].text, "Jets");
        let (p, b) = jets[0];
        input.mx = b.cx();
        input.my = b.y - 9.;
        let mut frame = Frame::default();
        assert!(
            e.catalogue(&mut Canvas::new(&mut frame, &input), craft::parts(), 0.)
                .is_none()
        );
        input.my = b.cy();
        let mut frame = Frame::default();
        assert_eq!(
            e.catalogue(&mut Canvas::new(&mut frame, &input), craft::parts(), 0.)
                .unwrap()
                .0,
            p
        );
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text == Tile::Hardware(p).help())
        );
        input.pressed = true;
        e.catalogue(
            &mut Canvas::new(&mut Frame::default(), &input),
            craft::parts(),
            0.,
        );
        assert_eq!(e.grip.unwrap().source, Source::New(p));
    }

    #[test]
    fn grouped_fittings_can_be_picked_by_their_displayed_captions() {
        for (category, part) in [
            ("Ground", Part::LandingSkid),
            ("Utility", Part::TrimBlock),
            ("Electrical", Part::BrickCell),
            ("Command and Control", Part::GyroPod),
        ] {
            let mut e = Editor::default();
            e.capture_category(category).unwrap();
            let mut frame = Frame::default();
            let mut input = test_input();
            e.catalogue(&mut Canvas::new(&mut frame, &input), craft::parts(), 0.);
            let caption = frame
                .texts
                .iter()
                .find(|t| t.text == *part.spec().label)
                .unwrap();
            input.mx = caption.x + 3.;
            input.my = caption.y + 3.;
            input.pressed = true;
            e.catalogue(
                &mut Canvas::new(&mut Frame::default(), &input),
                craft::parts(),
                0.,
            );
            assert_eq!(e.grip.unwrap().source, Source::New(part));
        }
    }

    #[test]
    fn both_launch_stand_tiles_are_searchable_without_creating_flight_parts() {
        let mut e = Editor::default();
        let count = e.craft.count();
        for (query, auto) in [
            ("Auto stands", true),
            ("Auto stands", false),
            ("Launch stand", false),
        ] {
            e.filter_parts(query).unwrap();
            let b = tile(test_input().height, 0);
            let input = Input {
                mx: b.cx(),
                my: b.cy(),
                pressed: true,
                released: true,
                ..test_input()
            };
            e.catalogue(
                &mut Canvas::new(&mut Frame::default(), &input),
                craft::parts(),
                0.,
            );
            assert_eq!(e.auto_supports(), auto);
            assert_eq!(e.stand_tool, query == "Launch stand");
            assert!(e.grip.is_none());
            assert_eq!(e.craft.count(), count);
        }
    }
}
