//! Keep socket service, the host clock and bounded guest replay off AppKit.
//! The LAN adapter builds each coherent pilot view for the frame mailbox.
use super::*;
use crate::main_menu::Connection;
use astral_explorers::{
    craft::{Craft, Instance},
    flight::{Debris, Flight, Sample},
    pilot::multiplayer::{
        Brief, Input, Order, PILOTS, Request, Ship, Stamp, lan::Connection as FlightConnection,
    },
};
use std::{io, net::SocketAddr};

enum Link {
    Opening(Connection, Box<Craft>),
    Live(FlightConnection),
    Closed(&'static str),
}

#[derive(Clone)]
struct Snapshot {
    run: Run,
    status: Result<Option<Brief>, &'static str>,
    ships: Vec<Ship>,
    receipt: (u64, bool),
    rejected: u64,
    refused_axes: u64,
    held_axes: Option<(usize, u64)>,
}

impl Link {
    fn poll(&mut self) -> io::Result<()> {
        if let Self::Opening(c, craft) = self {
            *self = Self::Live(FlightConnection::open(c.address, c.guest, craft, c.site)?);
        }
        match self {
            Self::Live(connection) => connection.poll(Instant::now()),
            _ => Ok(()),
        }
    }

    fn fail(&mut self, e: io::Error) {
        eprintln!("LAN flight ended ({e})");
        *self = Self::Closed(match e.kind() {
            io::ErrorKind::AddrInUse => "Another flight is using this address.",
            io::ErrorKind::AddrNotAvailable => {
                "Host address unavailable. Choose a local LAN address."
            }
            io::ErrorKind::ConnectionRefused => "No flight is listening at this address.",
            io::ErrorKind::InvalidData => "Flight mismatch. Check the build and part catalogue.",
            io::ErrorKind::TimedOut => "No response from the host.",
            io::ErrorKind::ConnectionReset => "Connection reset. Check the LAN and rejoin.",
            io::ErrorKind::PermissionDenied => "Check local network access for Astral Explorers.",
            _ => "Connection closed. Check the host and free ship slots.",
        });
    }
}

impl physics_worker::Simulation for Link {
    type Command = Order;
    type View = Snapshot;

    fn command(&mut self, order: Order) {
        let result = match self {
            Self::Live(connection) => connection.send(order),
            _ => return,
        };
        if let Err(e) = result {
            self.fail(e);
        }
    }

    fn running(&self) -> bool {
        !matches!(self, Self::Closed(_))
    }

    fn tick(&mut self) -> bool {
        if let Err(e) = self.poll() {
            self.fail(e);
        }
        false
    }

    fn publish(&self, view: &mut Self::View) {
        view.status = match self {
            Self::Opening(..) => Ok(None),
            Self::Live(connection) => {
                view.receipt = connection.receipt();
                view.rejected = connection.last_rejection();
                view.refused_axes = connection.refused_axes();
                view.held_axes = connection.held_axes();
                Ok(connection.publish(&mut view.run, &mut view.ships))
            }
            Self::Closed(why) => Err(why),
        };
    }
}

#[derive(Clone, Copy)]
struct AxisSample {
    sequence: u64,
    seen: Stamp,
    ship: usize,
    neutral: bool,
}

pub(super) struct Network {
    writer: Worker<Link>,
    view: Visible<Snapshot>,
    address: SocketAddr,
    hosting: bool,
    sequence: u64,
    // Remember the identity, never an old control demand. The next
    // drawable samples the actual keyboard and touch state again.
    axes: Option<AxisSample>,
    displayed: Option<Stamp>,
    current: Option<Brief>,
    ships: Vec<Ship>,
    pending: Option<(u64, bool)>,
    rejection: (u64, Option<Instant>),
}

fn same_controls(a: Stamp, b: Stamp) -> bool {
    a.lease == b.lease && a.topology == b.topology
}

fn input_stamp(input: &Input, displayed: Option<Stamp>, current: Option<Stamp>) -> Option<Stamp> {
    // Held axes are sampled after refresh, including on the first
    // drawable. An old tick can expire during a long frame, and a held
    // key won't generate a second press. Never transfer a demand to
    // a different pilot lease or assembly.
    if matches!(input, Input::Flight(Command::Sticks(_)))
        && let Some(now) = current
        && displayed.is_none_or(|old| same_controls(old, now))
    {
        return Some(now);
    }
    displayed
}

impl Network {
    pub(super) fn brief(&self) -> Option<Brief> {
        self.current
    }

    pub(super) fn roster(&self) -> Option<Roster<'_>> {
        let brief = self.brief()?;
        Some(Roster::Lan {
            pilot: brief.pilot,
            fragments: brief.fragments,
            ships: &self.ships,
        })
    }

    fn refused_sample(&self, now: Brief) -> Option<AxisSample> {
        self.axes.filter(|sent| {
            self.view.refused_axes == sent.sequence
                && now.seen.tick > sent.seen.tick
                && now.ship == sent.ship
                && now.piloting & (1 << now.pilot) != 0
        })
    }

    pub(super) fn resample_axes(&self) -> bool {
        let Ok(Some(now)) = self.view.status else {
            return false;
        };
        self.refused_sample(now)
            .is_some_and(|sent| !sent.neutral && same_controls(sent.seen, now.seen))
    }

    pub(super) fn send(&mut self, input: Input) {
        let Some(seen) = input_stamp(&input, self.displayed, self.brief().map(|b| b.seen)) else {
            return;
        };
        self.issue(seen, input);
    }

    fn issue(&mut self, seen: Stamp, input: Input) {
        self.sequence += 1;
        match &input {
            Input::Flight(Command::Sticks(axes)) => {
                self.axes = self.current.map(|b| AxisSample {
                    sequence: self.sequence,
                    seen,
                    ship: b.ship,
                    neutral: *axes == Sticks::default(),
                });
            }
            Input::Flight(Command::Throttle(_)) => self.axes = self.axes.filter(|s| s.neutral),
            Input::Return | Input::Launch(..) | Input::Pilot(_) => self.axes = None,
            _ => {}
        }
        self.writer.send(Order {
            seen,
            sequence: self.sequence,
            input,
        });
    }

    pub(super) fn refresh(&mut self, run: &mut Run) -> bool {
        // Input edges belong to the previous drawable. In particular an
        // increase cannot acknowledge a ballot arriving during this refresh.
        self.displayed = self.brief().map(|b| b.seen);
        if !self.writer.refresh(&mut self.view) {
            return false;
        }
        match self.view.status {
            Ok(Some(b)) => {
                self.axes = self
                    .axes
                    .filter(|s| s.ship == b.ship && (s.neutral || same_controls(s.seen, b.seen)));
                if self.view.rejected != self.rejection.0 {
                    self.rejection = (self.view.rejected, Some(Instant::now()));
                }
                self.current = Some(b);
                // A predicted dock can roll back to an earlier term.
                // Release a verified demand even if a menu is still
                // open and the flight key handler isn't running.
                if let Some(sent) = self.refused_sample(b)
                    && sent.neutral
                    && b.seen.lease <= sent.seen.lease
                    && self.view.held_axes == Some((b.ship, b.seen.lease))
                {
                    self.issue(b.seen, Input::Flight(Command::Sticks(Sticks::default())));
                }
                std::mem::swap(run, &mut self.view.run);
                std::mem::swap(&mut self.ships, &mut self.view.ships);
                true
            }
            // A frame can span TCP reads. Keep the previous verified
            // presentation and its input stamp until the next checksum.
            Ok(None) => false,
            Err(_) => {
                self.current = None;
                false
            }
        }
    }
}

impl Mission {
    pub(crate) fn network(editor: &Editor, connection: Connection) -> Result<Self, &'static str> {
        let run = Run::new(Flight::formation(&editor.craft, connection.site)?);
        let mut mission = Self::from_run(run.clone());
        // The network view has no local vessel roster. Pick once on join.
        use std::hash::{BuildHasher, RandomState};
        mission.pilot_skin =
            crate::vehicle::yaktoron::Skin::for_pilot(RandomState::new().hash_one(()));
        let initial = Snapshot {
            run,
            status: Ok(None),
            ships: Vec::new(),
            receipt: (0, false),
            rejected: 0,
            refused_axes: 0,
            held_axes: None,
        };
        let writer = Worker::try_start(
            &initial,
            Link::Opening(connection, Box::new(editor.craft.clone())),
        )
        .map_err(|_| "Could not start the network worker")?;
        mission.network = Some(Box::new(Network {
            writer,
            view: Visible::new(initial),
            address: connection.address,
            hosting: connection.guest.is_none(),
            sequence: 0,
            axes: None,
            displayed: None,
            current: None,
            ships: Vec::new(),
            pending: None,
            rejection: (0, None),
        }));
        Ok(mission)
    }

    pub(crate) fn brief(&self) -> Option<Brief> {
        self.network.as_ref()?.brief()
    }

    // A dedicated server assigns P1 to a guest who can leave independently.
    pub(crate) fn hosting_lan(&self) -> bool {
        self.network.as_ref().is_some_and(|n| n.hosting)
    }

    pub(crate) fn lan_ships(&self) -> &[Ship] {
        self.network.as_ref().map_or(&[], |n| &n.ships)
    }

    pub(crate) fn lan_vessels(&self) -> impl Iterator<Item = (&Ship, Sample, &[Instance])> {
        let sim = &self.run.sim;
        self.brief().into_iter().flat_map(move |brief| {
            // present_ship keeps the selected hull as the primary and
            // appends every other hull after the real debris in roster order.
            let mut peers = sim.debris()[brief.fragments..].iter();
            self.lan_ships().iter().map(move |ship| {
                if ship.id == brief.ship {
                    (ship, sim.sample(), sim.display_group().instances.as_slice())
                } else {
                    let hull = peers.next().expect("missing LAN hull");
                    (ship, hull.sample(), hull.instances())
                }
            })
        })
    }

    pub(crate) fn tracking_rate(
        &mut self,
        mode: WarpMode,
        index: usize,
    ) -> Result<(), &'static str> {
        let n = self.network.as_mut().ok_or("No LAN session")?;
        if n.pending.is_some() {
            return Err("Waiting for the host");
        }
        let brief = n.brief().ok_or("No connection to the host")?;
        if brief.pilot != 0 || brief.piloting != 0 {
            return Err("Only P1 can set warp when all pilots are at the center");
        }
        if index >= mode.rates().len() {
            return Err("Invalid warp rate");
        }
        n.send(Input::Flight(Command::Select(mode, index)));
        Ok(())
    }

    pub(crate) fn lan_debris(&self) -> &[Debris] {
        // The renderer appends a passive image of each other hull. Those
        // are never selectable as debris and cannot be culled.
        &self.run.sim.debris()[..self.brief().map_or(0, |b| b.fragments)]
    }

    pub(crate) fn lan_pending(&self) -> bool {
        self.network.as_ref().is_some_and(|n| n.pending.is_some())
    }

    pub(crate) fn lan_request(&mut self, input: Input) -> Result<(), &'static str> {
        if matches!(input, Input::Flight(_) | Input::NextTarget) {
            return Err("Expected a fleet request");
        }
        if self.lan_pending() {
            return Err("Waiting for the host");
        }
        let brief = self.brief().ok_or("No connection to the host")?;
        let n = self.network.as_mut().unwrap();
        let fly = matches!(input, Input::Launch(..) | Input::Pilot(_));
        n.displayed = Some(brief.seen);
        n.send(input);
        n.pending = Some((n.sequence, fly));
        Ok(())
    }

    /// Keep the verified roster current while editing. A ship change
    /// becomes visible only on the first confirmed view of the new hull.
    pub(crate) fn background_lan(&mut self) -> Result<bool, &'static str> {
        let n = self.network.as_mut().ok_or("No LAN session")?;
        n.refresh(&mut self.run);
        let Some(brief) = n.view.status? else {
            return Ok(false);
        };
        let Some((sequence, fly)) = n.pending else {
            return Ok(false);
        };
        let (received, accepted) = n.view.receipt;
        if received != sequence {
            return Ok(false);
        }
        n.pending = None;
        if !accepted {
            return Err(if fly {
                "Ship or launch site unavailable"
            } else {
                "Host declined the fleet change"
            });
        }
        if fly {
            n.displayed = Some(brief.seen);
            self.translation_keys = brief.translation_keys;
            self.set_menu(false);
            self.view = View::Pilot;
            self.camera = Default::default();
            self.free_cam = Default::default();
            self.chart = Default::default();
            self.effects = Default::default();
            self.hud = Default::default();
            self.burn_vector = None;
        }
        Ok(fly)
    }

    pub(super) fn connecting(&self, g: &mut Canvas) -> Option<Action> {
        let network = self.network.as_ref()?;
        if network.brief().is_some() {
            return None;
        }
        g.fill(rect(0., 0., g.w, g.h), INK);
        let r = rect(g.w * 0.5 - 221., g.h * 0.5 - 100., 442., 200.);
        panel(g, r);
        g.center(
            r.cx(),
            r.y + 22.,
            16.,
            WHITE,
            BOLD,
            format_args!("LAN    {}", network.address),
        );
        let (color, message) = match network.view.status {
            Err(why) => (GOLD, why),
            _ => (BLUE, "Connecting and synchronizing flight..."),
        };
        g.center(r.cx(), r.y + 78., 14., color, NORMAL, message);
        Some(
            if key(
                g,
                rect(r.x + 61., r.y + 134., 320., 42.),
                "BACK TO MAIN MENU    ESC",
                true,
            ) || g.hit(27)
            {
                Action::LeaveNetwork
            } else {
                Action::Stay
            },
        )
    }

    pub(super) fn lan_panel(g: &Canvas) -> Rect {
        rect(265., 4., (g.w * 0.5 - 440.).min(160.), 92.)
    }

    pub(super) fn next_ship(&mut self) {
        if let Some(n) = &mut self.network {
            n.send(Input::NextTarget);
        }
    }

    pub(super) fn network_hud(&mut self, g: &mut Canvas) {
        let Some(b) = self.brief() else { return };
        let r = Self::lan_panel(g);
        panel(g, r);
        if self
            .network
            .as_ref()
            .and_then(|n| n.rejection.1)
            .is_some_and(|time| time.elapsed() < std::time::Duration::from_secs(3))
        {
            g.center(r.cx(), r.y + r.h + 6., 12., GOLD, BOLD, "Input rejected");
        }
        g.center(
            r.cx(),
            r.y + 8.,
            13.,
            WHITE,
            BOLD,
            format_args!("LAN    P{}", b.pilot + 1),
        );
        g.center(
            r.cx(),
            r.y + 25.,
            11.,
            BLUE,
            MONO,
            format_args!("{} ONLINE", b.active.count_ones()),
        );
        if let (Some(id), Some(ship)) = (b.target, b.target_ship) {
            if key(
                g,
                rect(r.x + 5., r.y + 40., r.w - 10., 28.),
                format_args!("TGT  P{}    5", id + 1),
                false,
            ) {
                self.next_ship();
            }
            let bit = 1 << id;
            let (status, color) = if b.active & bit == 0 {
                ("OFFLINE", MUTED)
            } else if b.piloting & bit == 0 {
                ("IN BAY", GOLD)
            } else {
                ("PILOTING", BLUE)
            };
            g.center(
                r.cx(),
                r.y + 73.,
                11.,
                color,
                BOLD,
                format_args!("Ship {}   {status}", ship + 1),
            );
        } else {
            let status = if self.hosting_lan() {
                "HOSTING"
            } else {
                "CONNECTED"
            };
            g.center(r.cx(), r.y + 48., 11., GOLD, BOLD, status);
        }
        if b.vote.is_some() {
            let y = if self.view == View::Map { 112. } else { 172. };
            self.warp_notice(g, rect(g.w * 0.5 - 175., y, 350., 72.));
        }
    }

    fn warp_notice(&self, g: &mut Canvas, r: Rect) {
        let b = self.brief().unwrap();
        let v = b.vote.unwrap();
        panel(g, r);
        let n = v.proposer + 1;
        match v.request {
            Request::Rate(mode, index) => {
                let name = if mode == WarpMode::Physics {
                    "physics"
                } else {
                    "time"
                };
                g.center(
                    r.cx(),
                    r.y + 7.,
                    15.,
                    GOLD,
                    BOLD,
                    format_args!("P{n} requests {:.0}x {name} warp", mode.rates()[index]),
                );
            }
            Request::Node(time) => g.center(
                r.cx(),
                r.y + 7.,
                15.,
                GOLD,
                BOLD,
                format_args!("P{n} requests warp to MET {time:.1} s"),
            ),
        }
        let waiting = b.piloting & !v.agreed;
        struct Waiting(u8);
        impl std::fmt::Display for Waiting {
            fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                for i in 0..PILOTS {
                    if self.0 & (1 << i) != 0 {
                        write!(fmt, "  P{}", i + 1)?;
                    }
                }
                Ok(())
            }
        }
        let names = Waiting(waiting);
        g.center(
            r.cx(),
            r.y + 29.,
            12.,
            WHITE,
            MONO,
            format_args!(
                "{} / {} agreed    Waiting for{names}",
                v.agreed.count_ones(),
                b.piloting.count_ones()
            ),
        );
        let hint = if waiting & (1 << b.pilot) != 0 {
            "Period   Agree       Comma   Decline / slow"
        } else {
            "Comma   Cancel / slow"
        };
        g.center(r.cx(), r.y + 49., 13., BLUE, BOLD, hint);
    }

    pub(super) fn network_menu(&self, g: &mut Canvas, r: Rect) {
        let b = self.brief().unwrap();
        if b.vote.is_some() {
            self.warp_notice(g, r);
        } else {
            well(g, r);
            let role = if self.hosting_lan() { "HOST" } else { "GUEST" };
            let address = self.network.as_ref().unwrap().address;
            g.center(
                r.cx(),
                r.y + 13.,
                14.,
                WHITE,
                MONO,
                format_args!("{role}   P{}   {address}", b.pilot + 1),
            );
            g.center(
                r.cx(),
                r.y + 41.,
                13.,
                GOLD,
                BOLD,
                "Flight continues while the menu is open",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{flight::Site, pilot::multiplayer::lan::Ticket};
    use std::{net::TcpListener, thread, time::Duration};

    fn wait(m: &mut Mission, ready: impl Fn(Brief) -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            m.refresh(None);
            let status = m.network.as_ref().unwrap().view.status.unwrap();
            if status.is_some_and(&ready) {
                // Allow an input edge against the displayed ballot.
                m.refresh(None);
                return;
            }
            assert!(Instant::now() < until, "last LAN view {status:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn shows(m: &mut Mission, label: &str) {
        let mut frame = platform::Frame::default();
        let input = platform::test_input();
        let mut g = Canvas::new(&mut frame, &input);
        assert!(matches!(
            m.draw(&mut g, 0., &mut None, &mut CloudQuality::default()),
            Action::Stay
        ));
        assert!(
            g.f.texts[..g.text_count]
                .iter()
                .any(|t| t.text.contains(label)),
            "missing {label}"
        );
    }

    fn request(m: &mut Mission, input: Input) -> Result<bool, &'static str> {
        let until = Instant::now() + Duration::from_secs(5);
        m.lan_request(input)?;
        loop {
            let enter = m.background_lan()?;
            if !m.lan_pending() {
                return Ok(enter);
            }
            assert!(Instant::now() < until, "fleet request not confirmed");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_relaunches_keep_the_same_connection_and_resume_a_specific_ship() {
        let mut c = Connection {
            address: TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap(),
            site: Site::Orbit,
            guest: None,
        };
        let mut editor = Editor::default();
        editor.load_jets();
        let mut host = Mission::network(&editor, c).unwrap();
        wait(&mut host, |b| b.active == 1);
        c.guest = Some(Ticket::new().unwrap());
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        wait(&mut host, |b| b.active == 3);
        for m in [&mut host, &mut guest] {
            m.toggle_view();
            m.set_menu(true);
            assert_eq!(request(m, Input::Return), Ok(false));
        }
        assert!(request(&mut guest, Input::Pilot(0)).is_err());
        assert!(
            request(
                &mut guest,
                Input::Launch(Box::new(Craft::empty()), Site::Apron)
            )
            .is_err()
        );
        assert_eq!(guest.brief().unwrap().piloting, 0);
        wait(&mut host, |b| b.piloting == 0);
        assert!(guest.tracking_rate(WarpMode::Time, 1).is_err());
        host.tracking_rate(WarpMode::Time, 1).unwrap();
        wait(&mut guest, |b| b.rate == 5.);
        for m in [&mut host, &mut guest] {
            assert_eq!(
                request(m, Input::Launch(Box::default(), Site::Apron)),
                Ok(true)
            );
            assert!(!m.menu && m.view == View::Pilot);
            assert_eq!(m.run.sim.status, Status::Pad);
            assert!(!m.translation_keys);
        }
        wait(&mut host, |b| b.piloting == 3);
        assert_eq!(host.lan_ships().len(), 4);
        assert_eq!(host.lan_ships().iter().filter(|s| s.active).count(), 2);
        assert_eq!(host.lan_debris().len(), 0);
        assert_eq!(request(&mut guest, Input::Return), Ok(false));
        assert_eq!(guest.brief().unwrap().ship, 3);
        assert_eq!(guest.lan_vessels().count(), 4);
        for (ship, sample, parts) in guest.lan_vessels() {
            assert_eq!(parts.len(), ship.parts);
            assert_eq!(sample == guest.run.sim.sample(), ship.id == 3);
            assert_eq!(sample.body, ship.body);
            let height =
                (sample.pos - sample.body.position(sample.time)).len() - sample.body.radius();
            assert_eq!(height < 1000., ship.grounded);
        }
        assert_eq!(request(&mut guest, Input::Delete(3)), Ok(false));
        assert_eq!(request(&mut guest, Input::Pilot(1)), Ok(true));
        assert_eq!(guest.run.sim.status, Status::Flying);
        assert!(guest.translation_keys && guest.run.sim.has_rcs());
        wait(&mut host, |b| b.piloting == 3 && b.target_ship == Some(1));
        assert_eq!(host.lan_ships().len(), 3);
        drop(guest);
        wait(&mut host, |b| b.active == 1);
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        assert_eq!(guest.lan_ships().len(), 3);
        assert!(guest.lan_ships()[1].active);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_target_ship_and_station_status_follow_the_live_session() {
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let editor = Editor::default();
        let mut c = Connection {
            address,
            site: Site::Orbit,
            guest: None,
        };
        let mut host = Mission::network(&editor, c).unwrap();
        wait(&mut host, |b| b.active == 1);
        shows(&mut host, "HOSTING");

        c.guest = Some(Ticket::new().unwrap());
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        wait(&mut host, |b| b.target_ship == Some(1) && b.piloting == 3);
        shows(&mut host, "TGT  P2");
        shows(&mut host, "Ship 2   PILOTING");

        guest.set_menu(true);
        assert_eq!(request(&mut guest, Input::Return), Ok(false));
        wait(&mut host, |b| b.active == 3 && b.piloting == 1);
        shows(&mut host, "Ship 2   IN BAY");
        assert_eq!(
            request(&mut guest, Input::Launch(Box::default(), Site::Apron)),
            Ok(true)
        );
        wait(&mut host, |b| b.target_ship == Some(2) && b.piloting == 3);
        shows(&mut host, "Ship 3   PILOTING");

        drop(guest);
        wait(&mut host, |b| b.active == 1);
        shows(&mut host, "TGT  P2");
        shows(&mut host, "Ship 3   OFFLINE");
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        wait(&mut host, |b| b.target_ship == Some(2) && b.piloting == 3);
        shows(&mut host, "Ship 3   PILOTING");

        // Key 5 still cycles to the next pilot, with the station's actual
        // ship serial (not its pilot ID or the old target ship number).
        c.guest = Some(Ticket::new().unwrap());
        let mut third = Mission::network(&editor, c).unwrap();
        wait(&mut third, |b| b.active == 7);
        wait(&mut host, |b| b.active == 7);
        let mut input = platform::test_input();
        input.hits[b'5' as usize] = 1;
        let mut frame = platform::Frame::default();
        let mut canvas = Canvas::new(&mut frame, &input);
        assert!(matches!(
            host.draw(&mut canvas, 0., &mut None, &mut CloudQuality::default()),
            Action::Stay
        ));
        wait(&mut host, |b| {
            b.target == Some(2) && b.target_ship == Some(3)
        });
        shows(&mut host, "TGT  P3");
        shows(&mut host, "Ship 4   PILOTING");
    }

    #[test]
    fn t10_only_live_axes_can_use_a_new_drawable_on_the_same_ship() {
        let old = Stamp {
            tick: 8,
            lease: 3,
            topology: 7,
            round: 1,
        };
        let now = Stamp {
            tick: 189,
            round: 2,
            ..old
        };
        let axes = Input::Flight(Command::Sticks(Sticks {
            yaw: 1,
            ..Sticks::default()
        }));
        assert_eq!(input_stamp(&axes, None, None), None);
        assert_eq!(input_stamp(&axes, None, Some(now)), Some(now));
        assert_eq!(input_stamp(&axes, Some(old), Some(now)), Some(now));
        for changed in [Stamp { lease: 4, ..now }, Stamp { topology: 8, ..now }] {
            assert_eq!(input_stamp(&axes, Some(old), Some(changed)), Some(old));
        }
        for edge in [
            Command::Stage,
            Command::Throttle(1.),
            Command::WarpStep {
                up: true,
                physics: false,
            },
        ] {
            let input = Input::Flight(edge);
            assert_eq!(input_stamp(&input, None, Some(now)), None);
            assert_eq!(input_stamp(&input, Some(old), Some(now)), Some(old));
        }
    }

    fn flight_pair() -> (Mission, Mission) {
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let editor = Editor::default();
        let mut c = Connection {
            address,
            site: Site::Orbit,
            guest: None,
        };
        let mut host = Mission::network(&editor, c).unwrap();
        wait(&mut host, |b| b.active == 1);
        c.guest = Some(Ticket::new().unwrap());
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        assert!(!guest.translation_keys);
        (host, guest)
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_resamples_a_refused_axis_only_while_it_is_still_held() {
        let (mut host, mut guest) = flight_pair();
        let first = guest.brief().unwrap().seen.tick;
        wait(&mut host, |b| b.seen.tick > first + 150);

        // During a repair a frame can still sample keys against the
        // last visible cockpit. Issue the press before refreshing it.
        let mut input = platform::test_input();
        input.keys[b'I' as usize] = 1;
        let mut frame = platform::Frame::default();
        let g = Canvas::new(&mut frame, &input);
        guest.keys(&g);
        let old = guest.network.as_ref().unwrap().sequence;
        assert_ne!(old, 0);
        wait(&mut guest, |b| b.seen.tick > first + 190);
        let network = guest.network.as_mut().unwrap();
        assert_eq!(network.view.rejected, old);
        assert!(network.resample_axes());
        let live = network.view.status.unwrap().unwrap();
        network.view.status = Ok(None);
        assert!(!network.resample_axes());
        let mut other = live;
        other.seen.lease += 1;
        network.view.status = Ok(Some(other));
        assert!(!network.resample_axes());
        network.view.status = Ok(Some(live));
        network.view.refused_axes = old + 1;
        assert!(!network.resample_axes());
        network.view.refused_axes = old;
        assert_eq!(guest.run.sim.throttle, 0.);

        // Still held on a fresh frame. The network gets one fresh
        // sample even though the physical key hasn't changed.
        guest.keys(&g);
        guest.keys(&g);
        assert_eq!(guest.network.as_ref().unwrap().sequence, old + 1);
        let sent = guest.brief().unwrap().seen.tick;
        wait(&mut guest, |b| b.seen.tick > sent + 30);
        assert!(guest.run.sim.throttle > 0.);
        assert_eq!(guest.network.as_ref().unwrap().view.rejected, old);
        guest.release_controls();
        assert_eq!(guest.network.as_ref().unwrap().sequence, old + 2);
        assert!(guest.network.as_ref().unwrap().axes.unwrap().neutral);
        guest.keys(&g);
        assert!(!guest.network.as_ref().unwrap().axes.unwrap().neutral);
        guest.command(Command::Throttle(0.));
        assert!(guest.network.as_ref().unwrap().axes.is_none());
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_a_refused_release_after_a_false_dock_stops_the_throttle_ramp() {
        let (_host, mut guest) = flight_pair();
        let mut input = platform::test_input();
        input.keys[b'I' as usize] = 1;
        let mut frame = platform::Frame::default();
        guest.keys(&Canvas::new(&mut frame, &input));
        let first = guest.brief().unwrap().seen;
        wait(&mut guest, |b| b.seen.tick > first.tick + 15);
        assert!(guest.run.sim.throttle > 0.);

        // Model two drawables predicting a latch that never commits.
        // Only the desktop stamps are speculative. The socket, refusal
        // and both workers' physics remain live.
        let mut latch = guest.brief().unwrap();
        latch.seen.lease += 1;
        latch.seen.topology += 1;
        let n = guest.network.as_mut().unwrap();
        n.current = Some(latch);
        n.displayed = Some(latch.seen);
        guest.set_menu(true);
        let release = guest.network.as_ref().unwrap().sequence;
        wait(&mut guest, |b| b.seen.tick > latch.seen.tick + 25);
        let n = guest.network.as_ref().unwrap();
        assert_eq!(n.view.rejected, release);
        assert_eq!(guest.brief().unwrap().seen.lease, first.lease);
        let stopped = guest.run.sim.throttle;
        assert!(stopped > 0. && stopped < 1.);
        wait(&mut guest, |b| b.seen.tick > latch.seen.tick + 45);
        assert_eq!(guest.run.sim.throttle, stopped);
        let n = guest.network.as_ref().unwrap();
        assert_eq!(n.sequence, release + 1);
        assert_eq!(n.view.refused_axes, 0);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_another_refusal_cannot_hide_the_last_axis_decision() {
        let (mut host, mut guest) = flight_pair();
        let first = guest.brief().unwrap().seen.tick;
        wait(&mut host, |b| b.seen.tick > first + 150);
        let mut input = platform::test_input();
        input.keys[b'I' as usize] = 1;
        input.hits[b'T' as usize] = 1;
        let mut frame = platform::Frame::default();
        guest.keys(&Canvas::new(&mut frame, &input));
        let latest = guest.network.as_ref().unwrap().sequence;
        assert_eq!(latest, 2);
        wait(&mut guest, |b| b.seen.tick > first + 190);
        assert_eq!(guest.network.as_ref().unwrap().view.rejected, latest);
        assert_eq!(guest.run.sim.throttle, 0.);
        input.hits[b'T' as usize] = 0;
        guest.keys(&Canvas::new(&mut frame, &input));
        assert_eq!(guest.network.as_ref().unwrap().sequence, latest + 1);
        let sent = guest.brief().unwrap().seen.tick;
        wait(&mut guest, |b| b.seen.tick > sent + 30);
        assert!(guest.run.sim.throttle > 0.);
        assert_eq!(guest.network.as_ref().unwrap().view.rejected, latest);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_held_input_survives_a_long_gap_between_drawables() {
        let (mut host, mut guest) = flight_pair();
        let previous = guest.brief().unwrap().seen;

        // Let both workers keep flying while the guest stops drawing
        // for longer than the host's 120-tick input age limit.
        wait(&mut host, |b| b.seen.tick > previous.tick + 150);
        guest.refresh(None);
        let resumed = guest.brief().unwrap().seen;
        assert!(resumed.tick > previous.tick + 120);
        assert_eq!(guest.network.as_ref().unwrap().displayed, Some(previous));
        let mut input = platform::test_input();
        input.keys[b'I' as usize] = 1;
        let mut frame = platform::Frame::default();
        guest.keys(&Canvas::new(&mut frame, &input));
        assert_eq!(guest.sticks.throttle, 1);
        let sequence = guest.network.as_ref().unwrap().sequence;
        wait(&mut guest, |b| b.seen.tick > resumed.tick + 30);
        guest.keys(&Canvas::new(&mut frame, &input));
        let network = guest.network.as_ref().unwrap();
        assert_eq!(network.sequence, sequence);
        assert_eq!(network.view.rejected, 0);
        assert!(guest.run.sim.throttle > 0.);
    }

    #[test]
    #[ignore = "opens loopback TCP sockets"]
    fn t10_desktop_flight_map_and_menu_share_the_ballot() {
        let address = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let mut c = Connection {
            address,
            site: Site::Orbit,
            guest: None,
        };
        let mut editor = Editor::default();
        let mut host = Mission::network(&editor, c).unwrap();
        wait(&mut host, |b| b.active == 1);
        editor.load_jets();
        c.guest = Some(Ticket::new().unwrap());
        let mut guest = Mission::network(&editor, c).unwrap();
        wait(&mut guest, |b| b.active == 3);
        wait(&mut host, |b| b.active == 3);
        assert!(!host.translation_keys && guest.translation_keys);
        assert!(guest.run.sim.target().is_some());
        assert!(host.run.sim.target().is_some());

        press_warp(&mut guest, b'.', true);
        wait(&mut host, |b| b.vote.is_some());
        shows(&mut host, "P2 requests 2x physics warp");
        host.toggle_view();
        shows(&mut host, "Period   Agree");
        assert_eq!(host.warp_rate(), 1.);
        press_warp(&mut host, b'.', false);
        wait(&mut guest, |b| b.rate == 2.);
        wait(&mut host, |b| b.rate == 2.);
        guest.set_menu(true);
        shows(&mut guest, "Flight continues");
        shows(&mut guest, "LEAVE FLIGHT");
        guest.capture_graphics();
        shows(&mut guest, "CLOUDS");
        shows(&mut guest, "Flight continues");
        press_warp(&mut guest, b',', false);
        wait(&mut host, |b| b.vote.is_none() && b.rate == 1.);
        press_warp(&mut host, b'.', true);
        wait(&mut guest, |b| b.vote.is_some());
        shows(&mut guest, "P1 requests");
        press_warp(&mut guest, b'.', false);
        wait(&mut host, |b| b.rate == 2.);
        drop(guest);
        wait(&mut host, |b| b.active == 1 && b.rate == 1.);
        // Editing the design in the bay cannot replace an existing ship.
        let mut guest = Mission::network(&Editor::default(), c).unwrap();
        wait(&mut guest, |b| b.active == 3 && b.seen.lease == 2);
        assert!(guest.translation_keys && guest.run.sim.has_rcs());
        drop(host);
        let deadline = Instant::now() + Duration::from_secs(5);
        while guest.brief().is_some() {
            guest.refresh(None);
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        shows(&mut guest, "BACK TO MAIN MENU    ESC");
    }
}

#[test]
fn t10_lan_failure_messages_distinguish_error_kinds() {
    use io::ErrorKind::*;
    for (kind, expected) in [
        (AddrInUse, "Another flight is using this address."),
        (
            AddrNotAvailable,
            "Host address unavailable. Choose a local LAN address.",
        ),
        (ConnectionRefused, "No flight is listening at this address."),
        (TimedOut, "No response from the host."),
        (
            ConnectionReset,
            "Connection reset. Check the LAN and rejoin.",
        ),
        (
            InvalidData,
            "Flight mismatch. Check the build and part catalogue.",
        ),
        (
            PermissionDenied,
            "Check local network access for Astral Explorers.",
        ),
        (
            Other,
            "Connection closed. Check the host and free ship slots.",
        ),
        (
            BrokenPipe,
            "Connection closed. Check the host and free ship slots.",
        ),
    ] {
        let mut link = Link::Closed("prior message");
        link.fail(io::Error::from(kind));
        assert!(matches!(link, Link::Closed(message) if message == expected));
    }
}
