//! Edited pieces store a stage, pose and optional propellant and engine settings, followed by
//! detached groups on separate lines. The KSP7 record stores a stage count, the central
//! stack and one space-delimited record per ring. A final optional list
//! after | holds physical slot pairs for the accepted mechanical seams.
//! Each ring stores a logical host in the stack or an earlier ring, local
//! degrees, offset (cm), copies, rail code (0 for none), anchor index and
//! side stack. A dash denotes an empty stack. KSP8 adds mirror groups.
//! KSP9 appends @ and a list of struts, each with two physical slots
//! and two part-local XYZ anchors in millimetres.
//! KSP10 stores every wing as w, its turn, then
//! `[preset:span_cm:root_cm:tip_cm:sweep_deg:movable]`.
//! KSP11 adds a gimbal percentage after the role in custom settings.
//! KSP12 optionally follows the gimbal with
//! `propellant,pressure_bar,throat,exit,length,contour`. Rebuild the curve on load.
//! KSP15 follows an adjusted tank, dry adapter or booster turn with
//! `[top_m:bottom_m:height_m:M|F|O]`. Read dimensions before validating sockets.
//! KSP16 places the axial root index after the stage count.
//! KSP17 adds optional upper and lower airfoil samples (signed thousandths
//! of chord) after wing settings, as two dot-separated lists of five.
//! KSP18 additionally accepts `aileron` in the wing control field.
//! KSP19 adds frame and nose-curve percentages to adjusted shell records
//! and permits the procedural Needle Nose. Other records retain their KSP18 form.
//! KSP20 adds fairing dimensions, panel count and deployment settings in
//! square brackets after each fairing rotation.
//! KSP21 adds [diameter_m:charge_g:reinforcement_pct] to each stack separator.
//! KSP22 records a picked seat as local millimetres and normal × 10000.
//! KSP23 stores deployed mechanisms with a ! after their roll code.
//! KSP24 appends signed lateral X and Z offsets (cm) to shell records.
//! KSP25 appends #auto followed by launch stand slots and local millimetres.
use super::*;
use std::fmt::Write;
use std::str::FromStr;

const INVALID: &str = "Invalid attachment record";

// Preserve the historical letters and "1" rail. Escaping other codes keeps
// the whole code range available without colliding with record separators.
fn write_code(text: &mut String, part: Part) {
    let code = part.spec().code;
    if let Ok(c) = u8::try_from(code)
        && (c.is_ascii_alphabetic() || c == b'1')
    {
        text.push(c as char);
    } else {
        write!(text, "~{code:04X}").unwrap();
    }
}

fn read_code(data: &mut &[u8]) -> Result<Part, &'static str> {
    let code = match *data {
        [b'~', a, b, c, d, rest @ ..] => {
            *data = rest;
            let digit = |c: u8| (c as char).to_digit(16).ok_or(INVALID);
            (digit(*a)? << 12 | digit(*b)? << 8 | digit(*c)? << 4 | digit(*d)?) as u16
        }
        [c, rest @ ..] if c.is_ascii_alphabetic() || *c == b'1' => {
            *data = rest;
            u16::from(*c)
        }
        _ => return Err(INVALID),
    };
    Part::from_code(code).ok_or("Unrecognized part")
}

fn write_stack(text: &mut String, stack: &[Piece], version: u8) {
    if stack.is_empty() {
        text.push('-');
    }
    for piece in stack {
        write_code(text, piece.part);
        text.push((b'a' + piece.turn) as char);
        if piece.config.deployed {
            text.push('!');
        }
        if let Some(wing) = piece.config.wing {
            text.push('[');
            write_code(text, wing.preset);
            write!(
                text,
                ":{}:{}:{}:{}:{}",
                wing.span_cm,
                wing.root_cm,
                wing.tip_cm,
                wing.sweep_deg,
                match wing.control {
                    WingControl::Fixed => "false",
                    WingControl::Movable => "true",
                    WingControl::Aileron => "aileron",
                }
            )
            .unwrap();
            if let Some(airfoil) = wing.airfoil {
                for samples in [airfoil.upper, airfoil.lower] {
                    text.push(':');
                    for (i, sample) in samples.into_iter().enumerate() {
                        if i != 0 {
                            text.push('.');
                        }
                        write!(text, "{sample}").unwrap();
                    }
                }
            }
            text.push(']');
        } else if let Some(s) = piece.config.separator {
            write!(
                text,
                "[{}:{}:{}]",
                TankShape::metres(s.diameter_um),
                s.charge_g,
                s.reinforcement_pct
            )
            .unwrap();
        } else if let Some(f) = piece.config.fairing {
            write!(
                text,
                "[{}:{}:{}:{}:{}:{}:{}]",
                f.diameter_cm, f.barrel_cm, f.nose_cm, f.sides, f.clamshell, f.ejection, f.staged
            )
            .unwrap();
        } else if let Some(t) = piece.config.tank {
            let c = match t.contents {
                Contents::Mixture => 'M',
                Contents::Fuel => 'F',
                Contents::Oxidizer => 'O',
            };
            write!(
                text,
                "[{}:{}:{}:{c}",
                TankShape::metres(t.top_um),
                TankShape::metres(t.bottom_um),
                TankShape::metres(t.height_um)
            )
            .unwrap();
            if version >= 19 {
                write!(text, ":{}:{}", t.frame_pct, t.nose_curve).unwrap();
            }
            if version >= 24 {
                write!(text, ":{}:{}", t.skew_cm[0], t.skew_cm[1]).unwrap();
            }
            text.push(']');
        }
    }
}

// Dimensions in the design file are SI metres, with up to six fractional digits.
fn dimension(text: Option<&str>) -> Result<i32, &'static str> {
    let um = number::<f64>(text)? * 1e6;
    if !um.is_finite() || (um - um.round()).abs() > 1e-7 {
        return Err(INVALID);
    }
    Ok(um.round() as i32)
}

fn read_separator(bytes: &mut &[u8]) -> Result<SeparationRing, &'static str> {
    let fields = bytes.strip_prefix(b"[").ok_or(INVALID)?;
    let end = fields.iter().position(|&b| b == b']').ok_or(INVALID)?;
    let mut values = std::str::from_utf8(&fields[..end])
        .map_err(|_| INVALID)?
        .split(':');
    let ring = SeparationRing {
        diameter_um: dimension(values.next())?,
        charge_g: number(values.next())?,
        reinforcement_pct: number(values.next())?,
    };
    if values.next().is_some() || !ring.valid() {
        return Err("Invalid separator settings");
    }
    *bytes = &fields[end + 1..];
    Ok(ring)
}

fn read_tank(bytes: &mut &[u8], part: Part, version: u8) -> Result<TankShape, &'static str> {
    let end = bytes.iter().position(|&b| b == b']').ok_or(INVALID)?;
    let mut fields = std::str::from_utf8(&bytes[1..end])
        .map_err(|_| INVALID)?
        .split(':');
    let shape = TankShape {
        top_um: dimension(fields.next())?,
        bottom_um: dimension(fields.next())?,
        height_um: dimension(fields.next())?,
        contents: match fields.next() {
            Some("M") => Contents::Mixture,
            Some("F") => Contents::Fuel,
            Some("O") => Contents::Oxidizer,
            _ => return Err(INVALID),
        },
        frame_pct: if version >= 19 {
            number(fields.next())?
        } else {
            100
        },
        nose_curve: if version >= 19 {
            number(fields.next())?
        } else {
            0
        },
        skew_cm: if version >= 24 {
            [number(fields.next())?, number(fields.next())?]
        } else {
            [0; 2]
        },
    };
    if fields.next().is_some() || !shape.valid(part) {
        return Err("Invalid tank settings");
    }
    *bytes = &bytes[end + 1..];
    Ok(shape)
}

fn read_fairing(bytes: &mut &[u8]) -> Result<Fairing, &'static str> {
    let fields = bytes.strip_prefix(b"[").ok_or(INVALID)?;
    let end = fields.iter().position(|&b| b == b']').ok_or(INVALID)?;
    let mut values = std::str::from_utf8(&fields[..end])
        .map_err(|_| INVALID)?
        .split(':');
    let fairing = Fairing {
        diameter_cm: number(values.next())?,
        barrel_cm: number(values.next())?,
        nose_cm: number(values.next())?,
        sides: number(values.next())?,
        clamshell: number(values.next())?,
        ejection: number(values.next())?,
        staged: number(values.next())?,
    };
    if values.next().is_some() || !fairing.valid() {
        return Err("Invalid fairing settings");
    }
    *bytes = &fields[end + 1..];
    Ok(fairing)
}

fn read_wing(bytes: &mut &[u8], version: u8) -> Result<Wing, &'static str> {
    *bytes = bytes.strip_prefix(b"[").ok_or(INVALID)?;
    let preset = read_code(bytes)?;
    let values = bytes.strip_prefix(b":").ok_or(INVALID)?;
    let end = values.iter().position(|&b| b == b']').ok_or(INVALID)?;
    let mut fields = std::str::from_utf8(&values[..end])
        .map_err(|_| INVALID)?
        .split(':');
    let mut wing = Wing {
        preset,
        span_cm: number(fields.next())?,
        root_cm: number(fields.next())?,
        tip_cm: number(fields.next())?,
        sweep_deg: number(fields.next())?,
        control: match fields.next() {
            Some("false") => WingControl::Fixed,
            Some("true") => WingControl::Movable,
            Some("aileron") if version >= 18 => WingControl::Aileron,
            _ => return Err(INVALID),
        },
        airfoil: None,
    };
    if version >= 17
        && let Some(upper) = fields.next()
    {
        fn samples(text: &str) -> Result<[i8; 5], &'static str> {
            let mut fields = text.split('.');
            let mut result = [0; 5];
            for sample in &mut result {
                *sample = number(fields.next())?;
            }
            if fields.next().is_some() {
                return Err(INVALID);
            }
            Ok(result)
        }
        wing.airfoil = Some(Airfoil {
            upper: samples(upper)?,
            lower: samples(fields.next().ok_or(INVALID)?)?,
        });
    }
    if fields.next().is_some() || !wing.valid() {
        return Err("Invalid wing settings");
    }
    *bytes = &values[end + 1..];
    Ok(wing)
}

fn read_stack(field: Option<&str>, version: u8) -> Result<Vec<Piece>, &'static str> {
    let data = match field {
        None | Some("") => return Err(INVALID),
        Some("-") => return Ok(Vec::new()),
        Some(s) => s,
    };
    let mut stack = Vec::with_capacity(data.len() / 2);
    let mut bytes = data.as_bytes();
    while !bytes.is_empty() {
        let part = read_code(&mut bytes)?;
        if part.rail()
            || (part == Part::NeedleNose && version < 19)
            || (part == Part::Fairing && version < 20)
            || (part == Part::StackSeparator && version < 21)
        {
            return Err(INVALID);
        }
        let mut piece = Piece::new(part);
        let (turn, rest) = bytes.split_first().ok_or("Missing part rotation")?;
        piece.turn = turn.wrapping_sub(b'a');
        if piece.turn >= 24 {
            return Err("Invalid part rotation");
        }
        bytes = rest;
        if version >= 23 && part.deployable() && bytes.first() == Some(&b'!') {
            piece.config.deployed = true;
            bytes = &bytes[1..];
        }
        if part == Part::StackSeparator {
            piece.config.separator = Some(read_separator(&mut bytes)?);
        } else if part == Part::Fairing {
            piece.config.fairing = Some(read_fairing(&mut bytes)?);
        } else if piece.part == Part::Wing {
            if version < 10 || part != Part::Wing {
                return Err(INVALID);
            }
            piece.config.wing = Some(read_wing(&mut bytes, version)?);
        } else if version >= 15 && bytes.first() == Some(&b'[') {
            piece.config.tank = Some(read_tank(&mut bytes, part, version)?);
        }
        stack.push(piece);
    }
    Ok(stack)
}

fn number<T: FromStr>(field: Option<&str>) -> Result<T, &'static str> {
    field.and_then(|s| s.parse().ok()).ok_or(INVALID)
}

fn read_engine(
    fields: &mut std::str::Split<'_, char>,
) -> Result<Option<EngineDesign>, &'static str> {
    let propellant = match fields.next() {
        None => return Ok(None),
        Some("kerosene") => Propellant::Kerosene,
        Some("methane") => Propellant::Methane,
        Some("hydrogen") => Propellant::Hydrogen,
        _ => return Err(INVALID),
    };
    Ok(Some(EngineDesign {
        propellant,
        pressure_bar: number(fields.next())?,
        throat: number(fields.next())?,
        exit: number(fields.next())?,
        length: number(fields.next())?,
        contour: number(fields.next())?,
    }))
}

impl Craft {
    /// Bound untrusted files and network messages by their serialized size.
    /// Symmetry and detached groups do not have a separate part budget.
    pub const MAX_SAVE_BYTES: usize = 512 * 1024;

    pub fn encode(&self) -> String {
        let mut text = self.encode_attached();
        if !self.floating.is_empty() {
            text.push('\n');
            text.push_str(&self.encode_floating());
        }
        text
    }
    fn has_needle(&self) -> bool {
        self.stack
            .iter()
            .chain(self.rings.iter().flat_map(|r| &r.stack))
            .any(|p| p.part == Part::NeedleNose)
    }
    pub(super) fn has_setting(&self, test: fn(Config) -> bool) -> bool {
        self.stack
            .iter()
            .chain(self.rings.iter().flat_map(|r| &r.stack))
            .any(|p| test(p.config))
            || self.floating.iter().any(|group| group.has_setting(test))
    }

    pub(super) fn encode_attached(&self) -> String {
        let version = if self.stands.enabled() {
            25
        } else if self.has_setting(|c| c.tank.is_some_and(|t| t.skew_cm != [0; 2])) {
            24
        } else if self.has_setting(|c| c.deployed) {
            23
        } else if self.rings.iter().any(|r| r.socket.is_some()) {
            22
        } else if self.has_setting(|c| c.separator.is_some()) {
            21
        } else if self.has_setting(|c| c.fairing.is_some()) {
            20
        } else if self.has_setting(|c| {
            c.tank
                .is_some_and(|t| t.frame_pct != 100 || t.nose_curve != 0)
        }) || self.has_needle()
        {
            19
        } else if self.has_setting(|c| c.wing.is_some_and(|w| w.control == WingControl::Aileron)) {
            18
        } else if self.has_setting(|c| c.wing.is_some_and(|w| w.airfoil.is_some())) {
            17
        } else if self.root != 0 {
            16
        } else if self.has_setting(|c| c.tank.is_some()) {
            15
        } else if self.has_setting(|c| c.engine.is_some()) {
            12
        } else if self.has_setting(|c| c.gimbal_limit != 100) {
            11
        } else if self.has_setting(|c| c.wing.is_some()) {
            10
        } else if !self.struts.is_empty() {
            9
        } else if self.rings.iter().any(|r| r.mirror) {
            8
        } else {
            7
        };
        let mut text = format!("KSP{version} {} ", self.stage_count);
        if version >= 16 {
            write!(text, "{} ", self.root).unwrap();
        }
        write_stack(&mut text, &self.stack, version);
        for r in &self.rings {
            write!(
                text,
                " {},{},{},{}{},",
                r.host,
                r.degrees,
                r.offset,
                if r.mirror { "m" } else { "" },
                r.copies
            )
            .unwrap();
            if let Some(rail) = r.rail {
                write_code(&mut text, rail);
            } else {
                text.push('0');
            }
            write!(text, ",{},", r.anchor).unwrap();
            write_stack(&mut text, &r.stack, version);
            if let Some(socket) = r.socket {
                for n in socket.point {
                    write!(text, ",{n}").unwrap();
                }
                for n in socket.normal {
                    write!(text, ",{n}").unwrap();
                }
            }
        }
        // Logical indices follow the central stack, then each ring's
        // optional rail and side stack. Traverse that storage once rather
        // than repeatedly locating each index through all earlier rings.
        let mut index = 0_usize;
        let mut settings = |part: Part, stage: Option<u8>, pose: Pose, config: Config| {
            let i = index;
            index += 1;
            // Geometry is already stored with the part in its stack.
            let defaults = Config::for_part(part);
            let config = (config.wing.is_none()
                && Config {
                    tank: None,
                    deployed: false,
                    fairing: defaults.fairing,
                    separator: defaults.separator,
                    ..config
                } != defaults)
                .then_some(config);
            if stage.is_none() && pose == Pose::default() && config.is_none() {
                return;
            }
            write!(text, ";{i},{}", stage.map_or(-1, i16::from)).unwrap();
            for value in pose.offset.into_iter().chain(pose.rotation) {
                write!(text, ",{value}").unwrap();
            }
            if let Some(c) = config {
                write!(
                    text,
                    ",{},{},{},{},{},{},{}",
                    c.crossfeed,
                    c.solid,
                    c.fuel,
                    c.oxidizer,
                    c.limit,
                    c.priority,
                    match c.role {
                        EngineRole::Main => 'M',
                        EngineRole::Reaction => 'R',
                        EngineRole::Shared => 'B',
                    }
                )
                .unwrap();
                if version >= 11 {
                    write!(text, ",{}", c.gimbal_limit).unwrap();
                }
                if let Some(e) = c.engine {
                    let fuel = match e.propellant {
                        Propellant::Kerosene => "kerosene",
                        Propellant::Methane => "methane",
                        Propellant::Hydrogen => "hydrogen",
                    };
                    write!(
                        text,
                        ",{fuel},{},{},{},{},{}",
                        e.pressure_bar, e.throat, e.exit, e.length, e.contour
                    )
                    .unwrap();
                }
            }
        };
        for piece in &self.stack {
            settings(piece.part, piece.stage, piece.pose, piece.config);
        }
        for ring in &self.rings {
            if let Some(part) = ring.rail {
                settings(part, ring.rail_stage, ring.rail_pose, ring.rail_config);
            }
            for piece in &ring.stack {
                settings(piece.part, piece.stage, piece.pose, piece.config);
            }
        }
        debug_assert_eq!(index, self.logical_len());
        for (i, [a, b]) in self.welds.iter().enumerate() {
            text.push(if i == 0 { '|' } else { ' ' });
            write!(text, "{a},{b}").unwrap();
        }
        for (i, strut) in self.struts.iter().enumerate() {
            text.push(if i == 0 { '@' } else { ' ' });
            let [a, b] = strut.slots;
            write!(text, "{a},{b}").unwrap();
            for mm in strut.anchors.into_iter().flatten() {
                write!(text, ",{mm}").unwrap();
            }
        }
        if self.stands.enabled() {
            write!(text, "#{}", u8::from(self.stands.automatic)).unwrap();
            for foot in &self.stands.manual {
                let [x, y, z] = foot.anchor;
                write!(text, " {},{x},{y},{z}", foot.slot).unwrap();
            }
        }
        text
    }

    pub fn decode(text: &str) -> Result<Self, &'static str> {
        if text.len() > Self::MAX_SAVE_BYTES {
            return Err("Design too large");
        }
        let text = text.trim_end_matches(['\n', '\r']);
        if let Some((main, parked)) = text.split_once('\n') {
            let mut craft = Self::decode_attached(main.trim_end_matches('\r'))?;
            craft.decode_floating(parked)?;
            craft.validate()?;
            Ok(craft)
        } else {
            Self::decode_attached(text)
        }
    }
    pub(super) fn decode_attached(text: &str) -> Result<Self, &'static str> {
        let (version, data) = text.split_once(' ').ok_or("Unknown design version")?;
        let version = version
            .strip_prefix("KSP")
            .filter(|n| !n.starts_with(['0', '+']))
            .and_then(|n| n.parse::<u8>().ok())
            .ok_or("Unknown design version")?;
        let (data, stands) = if version == 25 {
            let (base, list) = data.split_once('#').ok_or(INVALID)?;
            (base, Some(list))
        } else {
            (data, None)
        };
        let (data, struts) = match version {
            7 | 8 => (data, None),
            9 => {
                let (base, list) = data.split_once('@').ok_or(INVALID)?;
                (base, Some(list))
            }
            10..=12 | 15..=25 => data
                .split_once('@')
                .map_or((data, None), |(base, list)| (base, Some(list))),
            _ => return Err("Unknown design version"),
        };
        let (data, welds) = data
            .split_once('|')
            .map_or((data, None), |(base, list)| (base, Some(list)));
        let (count, records) = data.split_once(' ').ok_or(INVALID)?;
        let (root, records) = if version >= 16 {
            let (root, records) = records.split_once(' ').ok_or(INVALID)?;
            (number(Some(root))?, records)
        } else {
            (0, records)
        };
        let mut records = records.split(';');
        let mut craft = Self::read_design(records.next().ok_or(INVALID)?, version)?;
        craft.stage_count = number(Some(count))?;
        craft.root = root;
        let mut seen = vec![false; craft.logical_len()];
        for record in records {
            let mut fields = record.split(',');
            let i: usize = number(fields.next())?;
            if i >= seen.len() || seen[i] {
                return Err(INVALID);
            }
            seen[i] = true;
            let action: i16 = number(fields.next())?;
            if action != -1 {
                craft.set_action_stage(i, Some(action.try_into().map_err(|_| INVALID)?));
            }
            let mut pose = Pose::default();
            for v in pose.offset.iter_mut().chain(&mut pose.rotation) {
                *v = number(fields.next())?;
            }
            if let Some(feed) = fields.next() {
                craft.set_config(
                    i,
                    Config {
                        wing: None,
                        crossfeed: number(Some(feed))?,
                        solid: number(fields.next())?,
                        fuel: number(fields.next())?,
                        oxidizer: number(fields.next())?,
                        limit: number(fields.next())?,
                        priority: number(fields.next())?,
                        role: match fields.next() {
                            Some("M") => EngineRole::Main,
                            Some("R") => EngineRole::Reaction,
                            Some("B") => EngineRole::Shared,
                            _ => return Err(INVALID),
                        },
                        gimbal_limit: if version >= 11 {
                            number(fields.next())?
                        } else {
                            100
                        },
                        engine: if version >= 12 {
                            read_engine(&mut fields)?
                        } else {
                            None
                        },
                        ..craft.config(i).ok_or(INVALID)?
                    },
                )?;
                if fields.next().is_some() {
                    return Err(INVALID);
                }
            }
            craft.install_pose(i, pose)?;
        }
        craft.validate()?;
        if let Some(list) = welds {
            let mut pairs = Vec::new();
            for pair in list.split(' ') {
                let (a, b) = pair.split_once(',').ok_or(INVALID)?;
                pairs.push([number(Some(a))?, number(Some(b))?]);
            }
            craft = craft.with_welds(pairs)?;
        }
        if let Some(list) = struts {
            let parts = craft.layout();
            for record in list.split(' ') {
                let mut fields = record.split(',');
                let slots = [number(fields.next())?, number(fields.next())?];
                let mut anchors = [[0; 3]; 2];
                for mm in anchors.iter_mut().flatten() {
                    *mm = number(fields.next())?;
                }
                if fields.next().is_some() {
                    return Err(INVALID);
                }
                let strut = craft.check_strut(Strut { slots, anchors }, &parts)?;
                craft.struts.push(strut);
            }
            craft.struts.sort_unstable();
        }
        if let Some(list) = stands {
            let mut records = list.split(' ');
            craft.stands.automatic = match records.next() {
                Some("1") => true,
                Some("0") => false,
                _ => return Err(INVALID),
            };
            for record in records {
                let mut fields = record.split(',');
                let slot = number(fields.next())?;
                let anchor = [
                    number(fields.next())?,
                    number(fields.next())?,
                    number(fields.next())?,
                ];
                if fields.next().is_some() {
                    return Err(INVALID);
                }
                craft.stands.add(slot, anchor)?;
            }
            let count = craft.stands.manual.len();
            craft.stands.refit(&craft.layout());
            if !craft.stands.enabled() || count != craft.stands.manual.len() {
                return Err(INVALID);
            }
        }
        Ok(craft)
    }

    fn read_design(data: &str, version: u8) -> Result<Self, &'static str> {
        let mut records = data.split(' ');
        let mut craft = Self {
            stack: read_stack(records.next(), version)?,
            ..Self::empty()
        };
        for record in records {
            let mut fields = record.split(',');
            let host = number(fields.next())?;
            let degrees = number(fields.next())?;
            let offset = number(fields.next())?;
            let field = fields.next().ok_or(INVALID)?;
            let mirror = field.starts_with('m');
            if mirror && version == 7 {
                return Err(INVALID);
            }
            let copies = number(Some(field.strip_prefix('m').unwrap_or(field)))?;
            if !SYMMETRY.contains(&copies) {
                return Err(INVALID);
            }
            let rail = match fields.next() {
                Some("0") => None,
                Some(code) => {
                    let mut bytes = code.as_bytes();
                    let part = read_code(&mut bytes)?;
                    if !part.rail() || !bytes.is_empty() {
                        return Err(INVALID);
                    }
                    Some(part)
                }
                None => return Err(INVALID),
            };
            let anchor = number(fields.next())?;
            let stack = read_stack(fields.next(), version)?;
            let socket = if version >= 22
                && let Some(x) = fields.next()
            {
                Some(Socket {
                    point: [
                        number(Some(x))?,
                        number(fields.next())?,
                        number(fields.next())?,
                    ],
                    normal: [
                        number(fields.next())?,
                        number(fields.next())?,
                        number(fields.next())?,
                    ],
                })
            } else {
                None
            };
            if fields.next().is_some() || rail.is_none() && stack.is_empty() {
                return Err(INVALID);
            }
            craft.rings.push(Ring {
                host,
                socket,
                degrees,
                offset,
                copies,
                mirror,
                rail,
                rail_pose: Pose::default(),
                rail_stage: None,
                rail_config: Config::default(),
                anchor,
                stack,
            });
        }
        Ok(craft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fairing_settings_round_trip_with_other_geometry_and_staging() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Fairing, 1).unwrap();
        craft.insert(Part::Main, 2).unwrap();
        let mut tank_config = craft.config(0).unwrap();
        let mut tank = TankShape::for_part(Part::Core).unwrap();
        tank.frame_pct = 135;
        tank_config.tank = Some(tank);
        craft.set_config(0, tank_config).unwrap();
        let mut config = craft.config(1).unwrap();
        let fairing = config.fairing.as_mut().unwrap();
        fairing.diameter_cm = 350;
        fairing.barrel_cm = 450;
        fairing.nose_cm = 175;
        fairing.sides = 3;
        fairing.clamshell = true;
        fairing.ejection = 65;
        fairing.staged = false;
        craft.set_config(1, config).unwrap();
        let design = craft.encode();
        assert!(design.starts_with("KSP20 "));
        assert!(design.contains(":M:135:0]"));
        assert!(design.contains("~0304a[350:450:175:3:true:65:false]"));
        assert_eq!(Craft::decode(&design), Ok(craft.clone()));
        let (parked, _) = craft.parked(1, [100, 300, 0], 0).unwrap();
        assert_eq!(Craft::decode(&parked.encode()), Ok(parked));
        for bad in [
            design.replace("KSP20", "KSP19"),
            design.replace(":3:true:65:false]", ":1:true:65:false]"),
            design.replace(":3:true:65:false]", ":3:true:0:false]"),
            design.replace(":3:true:65:false]", ":3:true:65]"),
            design.replace(":3:true:65:false]", ":3:true:65:false:1]"),
        ] {
            assert!(Craft::decode(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn saved_settings_follow_logical_storage_order_including_empty_rails() {
        // Independent canonical bytes from the old index-based encoder:
        // central pose, rail stage/pose, side tank custom settings,
        // the next empty rail's pose, and a detached group.
        let design = concat!(
            "KSP7 1 BaBa 0,90,0,1,1,0,Ba 1,270,0,1,1,0,-",
            ";0,-1,0,1,0,0,0,0;2,0,0,2,0,0,0,0",
            ";3,-1,0,3,0,0,0,0,false,false,37,100,100,0,M",
            ";4,-1,0,4,0,0,0,0\n1,2,3,1,0,KSP7 0 Ba;0,-1,0,5,0,0,0,0"
        );
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode(), design);
        assert_eq!(Craft::decode(&craft.encode()), Ok(craft));
    }

    #[test]
    fn nonzero_stack_root_round_trips_with_existing_geometry_and_settings() {
        let design = concat!(
            "KSP16 0 1 BaBa[1.25:2.5:3.4:M]Da 1,90,0,m2,0,0,wa[e:377:173:0:-31:false]",
            ";2,-1,0,0,0,0,0,0,false,false,100,100,100,0,M,75,methane,110,10,80,60,20",
            ";3,-1,0,0,0,0,0,4@0,1,0,0,0,0,0,0"
        );
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.root(), 1);
        assert_eq!(craft.encode(), design);
        assert_eq!(Craft::decode("KSP16 0 3 AaBaDa"), Err("Invalid stack root"));
        assert_eq!(Craft::decode("KSP16 0 1 -"), Err("Invalid stack root"));
    }

    #[test]
    fn side_stacks_empty_rails_and_rotations_round_trip() {
        let design = "KSP7 0 FbHa 0,271,-41,4,1,1,AaBkDb 0,315,15,1,1,0,-";
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode(), design);
        assert_eq!(craft.count(), 19);
        for c in [Craft::default(), Craft::empty(), craft] {
            assert_eq!(Craft::decode(&c.encode()), Ok(c));
        }
    }

    #[test]
    fn gimbal_limits_are_saved_per_motor_alongside_wings_and_staging() {
        let mut craft = Craft::default();
        for (i, limit) in [(3, 0), (7, 65)] {
            let mut config = craft.config(i).unwrap();
            config.gimbal_limit = limit;
            craft.set_config(i, config).unwrap();
        }
        let design = craft.encode();
        assert!(design.starts_with("KSP11 "));
        let loaded = Craft::decode(&design).unwrap();
        assert_eq!(loaded, craft);
        let parts = loaded.layout();
        assert_eq!(parts[3].gimbal_degrees(), 0.);
        assert_eq!(parts[7].gimbal_degrees(), 3.25);
        assert_eq!(parts[9].gimbal_degrees(), 0.);
        assert!(Craft::decode(&design.replace(",M,65", ",M,101")).is_err());
        assert!(Craft::decode(&design.replace(",M,65", ",M")).is_err());
        assert!(Craft::decode(&design.replace(",M,100", ",M,25")).is_err());
    }

    #[test]
    fn custom_engines_round_trip_with_gimbals_staging_and_wings() {
        let mut craft = Craft::default();
        for (i, part, propellant) in [
            (3, Engine, Propellant::Hydrogen),
            (7, Main, Propellant::Kerosene),
        ] {
            let mut config = craft.config(i).unwrap();
            config.gimbal_limit = 45;
            config.engine = Some(EngineDesign {
                propellant,
                ..EngineDesign::for_part(part).unwrap()
            });
            craft.set_config(i, config).unwrap();
        }
        let design = craft.encode();
        assert!(design.starts_with("KSP12 "));
        assert!(design.contains(",M,45,hydrogen,"));
        assert!(design.contains(",M,45,kerosene,"));
        let loaded = Craft::decode(&design).unwrap();
        assert_eq!(loaded, craft);
        assert_eq!(loaded.layout(), craft.layout());
    }

    #[test]
    fn parked_custom_engine_keeps_its_design_after_reattachment() {
        let mut craft = Craft::decode("KSP7 0 BaDa").unwrap();
        let mut config = craft.config(1).unwrap();
        config.engine = Some(EngineDesign {
            propellant: Propellant::Methane,
            ..EngineDesign::for_part(Engine).unwrap()
        });
        craft.set_config(1, config).unwrap();
        let (parked, id) = craft.parked(1, [100, 300, 0], 0).unwrap();
        let design = parked.encode();
        assert!(design.starts_with("KSP12 "));
        assert!(design.contains(",M,100,methane,"));
        let loaded = Craft::decode(&design).unwrap();
        assert_eq!(loaded.floating_instances(0.)[0].engine, config.engine);
        let socket = Placement::Node {
            index: 0,
            top: false,
        };
        assert_eq!(loaded.reattach(id, socket, false, 0).unwrap(), (craft, 1));
    }

    #[test]
    fn reject_invalid_or_misplaced_custom_engine_settings() {
        let design =
            "KSP12 0 BaDa;1,-1,0,0,0,0,0,0,false,false,100,100,100,0,M,100,methane,110,10,80,60,20";
        assert_eq!(Craft::decode(design).unwrap().encode(), design);
        for bad in [
            design.replace("KSP12", "KSP11"),
            design.replace(";1,", ";0,"),
            design.replace("methane", "unknown"),
            design.replace(",110,", ",0,"),
            design.replace(",20", ",255"),
            design.replace(",20", ""),
            format!("{design},1"),
        ] {
            assert!(Craft::decode(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn wing_presets_share_one_part_code_and_retain_their_settings() {
        for &preset in parts().iter().filter(|p| p.spec().wing_area > 0.) {
            let mut craft = Craft::decode("KSP7 0 Fa").unwrap();
            let id = craft.attach(preset, 0, 90, 0, 2).unwrap();
            assert_eq!(craft.part(id), Some(Part::Wing));
            assert_eq!(craft.config(id).unwrap().wing, Wing::for_preset(preset));
            let design = craft.encode();
            assert!(
                design.starts_with("KSP10 0 Fa 0,90,0,2,0,0,wa["),
                "{design}"
            );
            assert_eq!(Craft::decode(&design), Ok(craft));
        }
    }

    #[test]
    fn custom_mirrored_wings_with_pose_and_struts_round_trip() {
        let design = "KSP10 0 BaBaDa 0,90,0,m2,0,0,wa[e:377:173:0:-31:false];3,-1,0,0,0,0,0,4@0,1,0,0,0,0,0,0";
        let craft = Craft::decode(design).unwrap();
        let wing = Wing {
            preset: stock::Elevon,
            span_cm: 377,
            root_cm: 173,
            tip_cm: 0,
            sweep_deg: -31,
            control: WingControl::Fixed,
            airfoil: None,
        };
        let parts = craft.layout();
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[3].wing, Some(wing));
        assert_eq!(parts[4].wing, Some(wing));
        assert_eq!(craft.encode(), design);
    }

    #[test]
    fn tuned_shell_round_trips_with_aileron_and_airfoil() {
        let mut craft =
            Craft::decode("KSP18 0 1 BaBa 1,90,0,1,0,0,wa[e:240:100:67:0:aileron]").unwrap();
        let mut wing_config = craft.config(2).unwrap();
        wing_config.wing.as_mut().unwrap().airfoil = Some(Airfoil::CAMBERED);
        craft.set_config(2, wing_config).unwrap();
        let mut config = craft.config(0).unwrap();
        let mut shape = TankShape::for_part(Part::Tank).unwrap();
        shape.frame_pct = 150;
        config.tank = Some(shape);
        craft.set_config(0, config).unwrap();
        let design = craft.encode();
        assert!(design.starts_with("KSP19 "));
        assert!(design.contains(":M:150:0]"));
        assert!(design.contains(":aileron:"));
        assert_eq!(Craft::decode(&design), Ok(craft.clone()));
        let (parked, _) = craft.parked(2, [100, 300, 0], 0).unwrap();
        assert_eq!(Craft::decode(&parked.encode()), Ok(parked));
    }

    #[test]
    fn needle_uses_ksp19_and_rejects_hidden_or_invalid_settings() {
        let mut code = String::new();
        write_code(&mut code, Part::NeedleNose);
        let stock = format!("KSP19 0 0 {code}a");
        let craft = Craft::decode(&stock).unwrap();
        assert_eq!(craft.encode(), stock);
        let mut config = craft.config(0).unwrap();
        let mut shape = TankShape::for_part(Part::NeedleNose).unwrap();
        assert_eq!(shape.nose_curve, 75);
        shape.nose_curve = 90;
        shape.frame_pct = 80;
        config.tank = Some(shape);
        let mut tuned = craft;
        tuned.set_config(0, config).unwrap();
        let design = tuned.encode();
        assert!(design.contains(":M:80:90]"));
        assert_eq!(Craft::decode(&design), Ok(tuned));
        for bad in [
            stock.replace("KSP19 0 0", "KSP18 0 0"),
            design.replace("KSP19 0 0", "KSP18 0 0"),
            design.replace(":80:90]", ":49:90]"),
            design.replace(":80:90]", ":80:101]"),
            design.replace(":80:90]", ":80]"),
            design.replace(":80:90]", ":80:90:1]"),
        ] {
            assert!(Craft::decode(&bad).is_err(), "{bad}");
        }
        for bad in [
            "KSP18 0 0 Ba[1.25:1.25:1.7:M:100:0]",
            "KSP19 0 0 Ba[1.25:1.25:1.7:M]",
        ] {
            assert!(Craft::decode(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn ailerons_round_trip_with_airfoils_and_parked_groups() {
        let mut craft = Craft::decode(
            "KSP16 0 1 BaBa 1,90,0,1,0,0,wa[e:240:100:67:0:true] 1,270,0,1,0,0,wa[e:240:100:67:0:true]",
        )
        .unwrap();
        let mut config = craft.config(2).unwrap();
        let mut wing = config.wing.unwrap();
        wing.control = WingControl::Aileron;
        wing.airfoil = Some(Airfoil::CAMBERED);
        config.wing = Some(wing);
        craft.set_config(2, config).unwrap();
        let design = craft.encode();
        assert!(design.starts_with("KSP18 0 1 "));
        assert!(design.contains(":aileron:"));
        assert!(design.contains(":true]"));
        assert_eq!(Craft::decode(&design), Ok(craft.clone()));

        let (parked, _) = craft.parked(2, [100, 300, 0], 0).unwrap();
        let design = parked.encode();
        assert!(design.lines().nth(1).unwrap().contains("KSP18 "));
        assert_eq!(Craft::decode(&design), Ok(parked));
    }

    #[test]
    fn aileron_token_requires_ksp18() {
        let design = "KSP18 0 0 Fa 0,90,0,1,0,0,wa[e:240:100:67:0:aileron]";
        let craft = Craft::decode(design).unwrap();
        assert_eq!(
            craft.config(1).unwrap().wing.unwrap().control,
            WingControl::Aileron
        );
        assert_eq!(craft.encode(), design);
        for bad in [
            design.replace("KSP18 0 0", "KSP17 0 0"),
            design.replace("KSP18 0 0", "KSP16 0 0"),
            design.replace("KSP18 0 0", "KSP10 0"),
            design.replace("aileron", "Aileron"),
            design.replace("aileron", "1"),
        ] {
            assert!(Craft::decode(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn airfoils_round_trip_with_stock_wings_root_and_floating_groups() {
        let mut craft = Craft::decode(
            "KSP16 0 1 BaBa 1,90,0,1,0,0,wa[e:240:100:67:0:true] 1,270,0,1,0,0,wa[e:240:100:67:0:true]",
        )
        .unwrap();
        let mut config = craft.config(2).unwrap();
        let mut wing = config.wing.unwrap();
        wing.airfoil = Some(Airfoil::CAMBERED);
        config.wing = Some(wing);
        craft.set_config(2, config).unwrap();
        let design = craft.encode();
        assert!(design.starts_with("KSP17 0 1 "));
        assert_eq!(Craft::decode(&design), Ok(craft.clone()));
        let (parked, _) = craft.parked(2, [100, 300, 0], 0).unwrap();
        let design = parked.encode();
        assert!(design.lines().nth(1).unwrap().contains("KSP17 "));
        assert_eq!(Craft::decode(&design), Ok(parked));
    }

    #[test]
    fn reject_malformed_and_older_version_airfoils() {
        let base = "KSP17 0 0 Fa 0,90,0,1,0,0,wa[e:240:100:67:0:true";
        let upper = "10.20.30.20.5";
        let lower = "-10.-20.-30.-20.-5";
        let valid = format!("{base}:{upper}:{lower}]");
        assert!(Craft::decode(&valid).is_ok());
        for bad in [
            valid.replace("KSP17 0 0", "KSP16 0 0"),
            valid.replace("KSP17 0 0", "KSP10 0"),
            format!("{base}:{upper}]"),
            format!("{base}:0.20.30.0:{lower}]"),
            format!("{base}:0.20.30.20.0.0:{lower}]"),
            format!("{base}:0.20.300.20.0:{lower}]"),
            format!("{base}:0.20.x.20.0:{lower}]"),
            format!("{base}:{upper}:{lower}:0]"),
            format!("{base}:0.-20.-30.-20.0:{lower}]"),
        ] {
            assert!(Craft::decode(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn wing_examples_use_canonical_geometry() {
        for design in [
            include_str!("../../examples/survey-plane.craft"),
            include_str!("../../benchmarks/air/panels.craft"),
            include_str!("../../benchmarks/air/panel-stress.craft"),
        ] {
            let craft = Craft::decode(design).unwrap();
            assert_eq!(craft.encode(), design.trim_end());
            for wing in craft.layout().iter().filter_map(|v| v.wing) {
                assert_eq!(Some(wing), Wing::for_preset(wing.preset));
            }
        }
    }

    #[test]
    fn reject_incomplete_or_invalid_wing_records() {
        for stack in [
            "wa",
            "ea[e:240:100:67:0:true]",
            "wa[A:240:100:67:0:true]",
            "wa[e:24:100:67:0:true]",
            "wa[e:240:601:67:0:true]",
            "wa[e:240:100:601:0:true]",
            "wa[e:240:100:67:-61:true]",
            "wa[e:240:100:67:0:yes]",
            "wa[e:240:100:67:0]",
            "wa[e:240:100:67:0:true",
            "wa[e:240:100:67:0:true:0]",
        ] {
            let design = format!("KSP10 0 Fa 0,90,0,2,0,0,{stack}");
            assert!(Craft::decode(&design).is_err(), "{design}");
        }
        assert!(Craft::decode("KSP7 0 Fa 0,90,0,2,0,0,wa").is_err());
        assert!(Craft::decode("KSP8 0 Fa 0,90,0,m2,0,0,wa[e:240:100:67:0:true]").is_err());
    }

    #[test]
    fn reject_bad_codes_missing_hosts_and_invalid_attachments() {
        for bad in [
            "KSP6 0 Aa",
            "KSP7 0 Ay",
            "KSP7 0 AaF",
            "KSP7 0 GaBa",
            "KSP7 0 ~",
            "KSP7 0 ~A",
            "KSP7 0 ~Z0a",
            "KSP7 0 ~00FFa",
            "KSP7 0 ~00FEa 0,0,0,1,B,0,-",
            "KSP7 0 ~00FEa 0,0,0,1,~00FFR,0,-",
            "KSP7 0 Fa 0,90,0,2,1,0,",
            "KSP7 0 Fa 1,90,0,2,1,0,-",
            "KSP7 0 Fa 0,90,0,2,0,0,Ba 1,0,0,1,1,0,Ga",
            "KSP7 0 Fa 2,90,0,2,0,0,Ba 1,0,0,2,0,0,Ba",
            "KSP7 0 Fa 0,360,0,2,1,0,-",
            "KSP7 0 Fa 0,90,-286,2,1,0,-",
            "KSP7 0 Fa 0,90,0,0,1,0,-",
            "KSP7 0 Fa 0,90,0,2,2,0,Ga",
            "KSP7 0 Fa 0,90,0,2,1,1,Ga",
            "KSP7 0 Fa 0,90,0,2,1,0,Ga,extra",
            "KSP7 0 Fa 0,90,0,2,0,0,Ga 0,90,0,2,0,0,Ga",
        ] {
            assert!(Craft::decode(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn file_size_limit_is_independent_of_part_count() {
        let oversized = format!("KSP7 0 -{}", "\n".repeat(Craft::MAX_SAVE_BYTES));
        assert!(Craft::decode(&oversized).is_err());
        let design = format!("KSP7 0 Fa 0,0,0,4,1,0,{}Da", "Ba".repeat(68));
        let craft = Craft::decode(&design).unwrap();
        assert_eq!(craft.count(), 281);
        assert_eq!(craft.logical_len(), 71);
        assert_eq!(craft.encode(), design);
    }
}
