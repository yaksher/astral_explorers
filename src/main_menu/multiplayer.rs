//! The main menu owns reconnect tickets and a private launch design.
//! Opening the lobby does not connect, host or change either workbench.
use super::{Game, Menu, Page, editor};
use crate::draw::*;
use crate::{Editor, Mission};
use astral_explorers::{
    craft::Craft,
    flight::Site,
    pilot::multiplayer::lan::{PORT, Ticket},
};
use std::net::{Ipv4Addr, SocketAddr};

const RECENT_HOSTS: usize = 8;
const MINT: Color = 0x9df4adff;

#[derive(Clone, Copy)]
pub(crate) struct Connection {
    pub address: SocketAddr,
    pub site: Site,
    pub guest: Option<Ticket>,
}

#[derive(Default)]
struct Setup {
    open: bool,
    join: bool,
    orbit: bool,
    local: String,
    local_auto: bool,
    remote: String,
    // Least recently used first. In-memory only, keyed by the exact endpoint.
    tickets: Vec<(SocketAddr, Ticket)>,
    error: Option<&'static str>,
}

impl Setup {
    fn show(&mut self) {
        self.open = true;
        self.error = None;
        self.refresh_suggestion(crate::platform::lan_address);
    }

    fn refresh_suggestion(&mut self, detect: impl FnOnce() -> Ipv4Addr) {
        // The last automatically suggested address may have disappeared
        // since the user last opened this panel (e.g. after changing Wi-Fi).
        // Preserve a manually entered address, and never change the guest
        // target or any cached ticket.
        if self.local.is_empty() || self.local_auto {
            self.local = detect().to_string();
            self.local_auto = true;
        }
    }

    fn restore_auto(&mut self, detect: impl FnOnce() -> Ipv4Addr) {
        if !self.join {
            self.local_auto = true;
            self.refresh_suggestion(detect);
            self.error = None;
        }
    }

    fn select_recent(&mut self, older: bool) {
        if !self.join || self.tickets.is_empty() {
            return;
        }
        let len = self.tickets.len();
        let current = self.remote.parse::<Ipv4Addr>().ok().and_then(|ip| {
            self.tickets
                .iter()
                .position(|(address, _)| *address == SocketAddr::from((ip, PORT)))
        });
        // From a manually entered address, Previous starts at the most
        // recent attempted host, Next at the oldest. Cycle without
        // changing the LRU order or acquiring any ticket until Join.
        let index = match (older, current) {
            (true, Some(i)) => (i + len - 1) % len,
            (false, Some(i)) => (i + 1) % len,
            (true, None) => len - 1,
            (false, None) => 0,
        };
        self.remote = self.tickets[index].0.ip().to_string();
        self.error = None;
    }

    fn connection(&mut self) -> Result<Connection, &'static str> {
        let text = if self.join { &self.remote } else { &self.local };
        let ip = text
            .parse::<Ipv4Addr>()
            .map_err(|_| "Enter a complete IPv4 address")?;
        if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
            return Err("Use the address of one computer");
        }
        let address = SocketAddr::from((ip, PORT));
        let guest = if self.join {
            let ticket = if let Some(index) = self.tickets.iter().position(|(a, _)| *a == address) {
                self.tickets.remove(index).1
            } else {
                let new = Ticket::new().map_err(|_| "Could not create a reconnect ticket")?;
                if self.tickets.len() == RECENT_HOSTS {
                    self.tickets.remove(0);
                }
                new
            };
            self.tickets.push((address, ticket));
            Some(ticket)
        } else {
            None
        };
        Ok(Connection {
            address,
            site: if self.orbit { Site::Orbit } else { Site::Apron },
            guest,
        })
    }
}

pub(super) struct Lobby {
    ship: Editor,
    network: Setup,
}

impl Default for Lobby {
    fn default() -> Self {
        Self {
            ship: Editor::with_design(Craft::rcs_trainer(), "Mercury RCS", false),
            network: Setup::default(),
        }
    }
}

impl Menu {
    pub(crate) fn multiplayer(&mut self) {
        let lobby = self.lobby.get_or_insert_with(Box::default);
        lobby.network.show();
        lobby.network.join = true;
        self.show(Page::Multiplayer);
    }
}

impl Game {
    pub(super) fn draw_multiplayer(&mut self, g: &mut Canvas) {
        let lobby = self.menu.lobby.as_mut().unwrap();
        if lobby.ship.picking_craft() {
            lobby.ship.draw_dialog(g, self.elapsed, Some(&self.editor));
            return;
        }
        if let Some(connection) = lobby.draw(g, self.elapsed) {
            match Mission::network(&lobby.ship, connection) {
                Ok(flight) => self.enter_flight(Ok(flight)),
                Err(reason) => {
                    lobby.network.error = Some(reason);
                    lobby.network.open = true;
                }
            }
        } else if !lobby.network.open {
            self.menu.show(Page::Main);
        }
    }

    pub(super) fn confirm_disconnect(&mut self, g: &mut Canvas, x: f32) {
        let host = self.lan.as_ref().is_some_and(|m| m.hosting_lan());
        let y = g.h * 0.5 - 125.;
        super::heading(
            g,
            x,
            y,
            if host {
                "End Session?"
            } else {
                "Leave Session?"
            },
        );
        let message = if host {
            "This will disconnect all pilots and end the shared flight."
        } else {
            "You can rejoin this host to reclaim your ship."
        };
        g.txt(x, y + 106., 16., WHITE, NORMAL, message);
        if super::back(g, x, y + 178.) {
            self.menu.show(Page::Main);
        } else if key(
            g,
            rect(x + 244., y + 178., 212., 44.),
            if host { "End Session" } else { "Leave Session" },
            false,
        ) {
            self.disconnect();
        }
    }
}

impl Lobby {
    fn draw(&mut self, g: &mut Canvas, time: f32) -> Option<Connection> {
        self.ship.preview_craft(g, time);
        let setup = &mut self.network;
        let r = rect(54., g.h * 0.5 - 294., 396., 588.);
        panel(g, r);
        let x = r.x + 26.;
        let y = r.y + 4.;
        g.txt(x, y + 13., 24., WHITE, BOLD, "Multiplayer");
        g.right(x + 344., y + 22., 12., MINT, MONO, "2-4 PILOTS");
        let pair = |i: f32, dy| rect(x + i * 176., y + dy, 168., 38.);
        if g.clicked(pair(1., 56.)) || g.hit(b'H') {
            setup.join = false;
            setup.error = None;
        }
        if g.clicked(pair(0., 56.)) || g.hit(b'J') {
            setup.join = true;
            setup.error = None;
        }
        key(g, pair(1., 56.), "HOST    H", !setup.join);
        key(g, pair(0., 56.), "JOIN    J", setup.join);
        if setup.join {
            if setup.tickets.is_empty() {
                g.center(r.cx(), y + 214., 12., DIM, NORMAL, "No recent addresses");
            } else {
                for (i, older, label) in
                    [(0., true, "PREVIOUS ADDRESS"), (1., false, "NEXT ADDRESS")]
                {
                    let button = rect(x + i * 176., y + 204., 168., 30.);
                    if key(g, button, label, false) {
                        setup.select_recent(older);
                    }
                }
            }
        } else {
            if key(g, rect(x, y + 204., 168., 30.), "AUTO", setup.local_auto) {
                setup.restore_auto(crate::platform::lan_address);
            }
            g.center(
                x + 260.,
                y + 214.,
                12.,
                MUTED,
                NORMAL,
                if setup.local_auto {
                    "Detected address"
                } else {
                    "Manual address"
                },
            );
        }
        let address = if setup.join {
            &mut setup.remote
        } else {
            &mut setup.local
        };
        g.txt(
            x,
            y + 115.,
            12.,
            MUTED,
            BOLD,
            if setup.join {
                "HOST IPv4 ADDRESS"
            } else {
                "LOCAL IPv4 ADDRESS"
            },
        );
        g.right(
            x + 344.,
            y + 115.,
            12.,
            MUTED,
            MONO,
            format_args!("TCP {PORT}"),
        );
        let field = rect(x, y + 136., 256., 40.);
        well(g, field);
        if key(
            g,
            rect(field.right() + 8., field.y, 80., 40.),
            "CLEAR",
            false,
        ) {
            address.clear();
            if !setup.join {
                setup.local_auto = false;
            }
            setup.error = None;
        }
        for &k in &g.i.address_edits {
            if !setup.join && matches!(k, 1 | 2 | 8 | 127 | b'0'..=b'9' | b'.') {
                setup.local_auto = false;
            }
            match k {
                0 => break,
                1 => address.clear(),
                2 => {
                    address.clear();
                    setup.error = Some("Enter a complete IPv4 address");
                    break;
                }
                8 | 127 => {
                    address.pop();
                }
                b'0'..=b'9' | b'.' if address.len() < 15 => address.push(k as char),
                b'0'..=b'9' | b'.' => {
                    // SDL emits whole text events; a partial address can
                    // otherwise silently refer to a different computer.
                    #[cfg(not(metal_host))]
                    {
                        address.clear();
                        setup.error = Some("Enter a complete IPv4 address");
                        break;
                    }
                    #[cfg(metal_host)]
                    continue;
                }
                _ => continue,
            }
            setup.error = None;
        }
        if address.is_empty() {
            g.txt(x + 12., y + 147., 14., MUTED, NORMAL, "Type an address");
        } else {
            g.txt(
                x + 12.,
                y + 145.,
                17.,
                MINT,
                MONO,
                format_args!("{address}_"),
            );
        }
        let hint = if setup.join {
            "Use the address on the host's flight menu."
        } else if address.starts_with("127.") {
            "Loopback only. Use a LAN address for other pilots."
        } else {
            "Share this address with the other pilots."
        };
        g.txt(x, y + 185., 13., WHITE, NORMAL, hint);
        g.txt(x, y + 254., 12., MUTED, BOLD, "PILOT CRAFT");
        editor::fitted_label(
            g,
            (x, y + 278.),
            x + 196.,
            17.,
            WHITE,
            BOLD,
            self.ship.design_name(),
        );
        if key(g, rect(x + 212., y + 258., 132., 44.), "Load craft", false) {
            self.ship.browse_examples();
            setup.error = None;
            return None;
        }
        g.txt(x, y + 327., 12., MUTED, BOLD, "STARTING LOCATION");
        if g.clicked(pair(0., 348.)) || g.hit(b'P') {
            setup.orbit = false;
        }
        if g.clicked(pair(1., 348.)) || g.hit(b'I') {
            setup.orbit = true;
        }
        key(g, pair(0., 348.), "EARTH PAD    P", !setup.orbit);
        key(g, pair(1., 348.), "ORBIT    I", setup.orbit);
        g.txt(
            x,
            y + 398.,
            13.,
            WHITE,
            NORMAL,
            if setup.orbit {
                "Start at 180 km. The first stage fires immediately."
            } else {
                "Press Space when ready to launch."
            },
        );
        g.txt(
            x,
            y + 432.,
            13.,
            MUTED,
            NORMAL,
            "Use the same build on a trusted network.",
        );
        g.txt(
            x,
            y + 452.,
            13.,
            MUTED,
            NORMAL,
            "Everyone must agree to speed up the clock.",
        );
        if let Some(message) = setup.error {
            g.txt(x, y + 484., 13., GOLD, BOLD, message);
        }
        if key(g, pair(0., 520.), "BACK    ESC", false) || g.hit(27) {
            setup.open = false;
        } else if key(
            g,
            pair(1., 520.),
            if setup.join {
                "JOIN    ENTER"
            } else {
                "HOST    ENTER"
            },
            true,
        ) || g.hit(13)
        {
            match setup.connection() {
                Ok(c) => {
                    setup.open = false;
                    return Some(c);
                }
                Err(why) => setup.error = Some(why),
            }
        }
        None
    }
}

#[test]
fn t10_lan_setup_preserves_the_edited_stack_and_reconnect_ticket() {
    use crate::platform::{Frame, test_input};
    let mut e = Lobby::default();
    let original = e.ship.craft.encode();
    let mut press = |key: u8, edits: &[u8]| {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        input.address_edits[..edits.len()].copy_from_slice(edits);
        if !e.network.open {
            e.network.show();
        }
        e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.)
    };
    press(b'J', &[]);
    press(b'I', b"127.0.0.9");
    let Some(first) = press(13, &[]) else {
        panic!("expected a connection")
    };
    assert_eq!(first.address, SocketAddr::from(([127, 0, 0, 9], PORT)));
    assert_eq!(first.site, Site::Orbit);
    assert!(first.guest.is_some());
    press(b'P', &[]);
    let Some(second) = press(13, &[]) else {
        panic!("expected to rejoin")
    };
    assert!(first.guest == second.guest);
    assert_eq!(second.site, Site::Apron);
    press(8, &[8]);
    assert!(press(13, &[]).is_none());
    press(b'P', b"8");
    let Some(other_host) = press(13, &[]) else {
        panic!("expected a connection for a different host")
    };
    assert_eq!(other_host.address, SocketAddr::from(([127, 0, 0, 8], PORT)));
    assert!(other_host.guest.is_some() && other_host.guest != first.guest);
    // A second connection attempt need not succeed. Returning to the
    // original address still uses the ticket that reclaimed its station.
    press(b'P', b"\x089");
    let Some(back) = press(13, &[]) else {
        panic!("expected to rejoin the first host")
    };
    assert_eq!(back.address, first.address);
    assert!(back.guest == first.guest);
    press(27, &[]);
    assert!(!e.network.open);
    assert_eq!(e.ship.craft.encode(), original);
}

#[test]
fn t10_lan_ticket_cache_is_bounded_and_refreshes_the_used_host() {
    let mut setup = Setup {
        join: true,
        ..Setup::default()
    };
    let mut connect = |n: usize| {
        setup.remote = format!("127.0.0.{n}");
        setup.connection().unwrap().guest.unwrap()
    };
    let first = connect(1);
    let second = connect(2);
    for n in 3..=RECENT_HOSTS {
        connect(n);
    }
    assert!(connect(1) == first);
    connect(RECENT_HOSTS + 1);
    assert!(connect(1) == first);
    assert!(connect(2) != second);
    assert_eq!(setup.tickets.len(), RECENT_HOSTS);

    // Hosting is not a guest connection and cannot change cached tickets.
    setup.join = false;
    setup.local = "127.0.0.1".into();
    let before = setup.tickets.clone();
    assert!(setup.connection().unwrap().guest.is_none());
    assert!(setup.tickets == before);
}

#[test]
#[ignore = "opens a loopback TCP socket"]
fn t10_lan_rejoin_after_trying_another_address() {
    use astral_explorers::pilot::multiplayer::lan::{Guest, Host};
    use std::time::{Duration, Instant};

    let craft = Craft::default();
    // Use an ephemeral port for this test so the desktop game and other
    // test processes can keep using the normal LAN port.
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit).unwrap();
    let addr = host.address().unwrap();
    let mut setup = Setup {
        join: true,
        orbit: true,
        remote: "127.0.0.1".into(),
        ..Setup::default()
    };
    let join = |ticket| Guest::connect(addr, ticket, &craft, Site::Orbit).unwrap();
    let pump = |host: &mut Host, guest: &mut Guest| {
        let start = Instant::now();
        loop {
            let now = Instant::now();
            host.poll(now).unwrap();
            guest.poll(now).unwrap();
            if let Some((game, pilot)) = guest.current() {
                assert_eq!(pilot, 1);
                assert_eq!(game.world().ships().count(), 2);
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let first = setup.connection().unwrap();
    let mut guest = join(first.guest.unwrap());
    pump(&mut host, &mut guest);
    drop(guest);
    // Process the disconnection before reconnecting, as the host would
    // during the wait for the guest to issue another Join.
    for _ in 0..10 {
        host.poll(Instant::now()).unwrap();
    }
    setup.remote = "127.0.0.2".into();
    assert!(setup.connection().unwrap().guest != first.guest);
    setup.select_recent(true);
    assert_eq!(setup.remote, "127.0.0.1");
    let mut guest = join(setup.connection().unwrap().guest.unwrap());
    pump(&mut host, &mut guest);
    assert_eq!(host.session().world().ships().count(), 2);
}

#[test]
fn t10_lan_paste_replaces_field_and_rejects_bad_addresses() {
    use crate::platform::{Frame, test_input};
    let mut editor = Lobby::default();
    editor.network.show();
    let mut press = |key: u8, edits: &[u8]| {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        input.address_edits[..edits.len()].copy_from_slice(edits);
        editor.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.)
    };
    press(b'J', b"127.0.0.1");
    assert!(press(13, b"\x02").is_none()); // rejected clipboard data
    assert!(press(13, b"\x01255.255.255.255").is_none());
    assert!(press(13, b"\x01127.0.0.999").is_none());
    assert!(press(13, b"\x01127.0.0.").is_none());
    let Some(c) = press(13, b"\x01192.168.100.123") else {
        panic!("expected a valid complete pasted address");
    };
    assert_eq!(c.address, SocketAddr::from(([192, 168, 100, 123], PORT)));
}

#[test]
fn t10_lan_host_suggestion_refresh_preserves_manual_addresses_and_guest_tickets() {
    let mut setup = Setup {
        join: true,
        remote: "127.0.0.9".into(),
        ..Setup::default()
    };
    let first = setup.connection().unwrap();
    let original = Ipv4Addr::new(192, 168, 1, 10);
    let moved = Ipv4Addr::new(10, 10, 0, 12);
    setup.refresh_suggestion(|| original);
    assert_eq!(setup.local, original.to_string());
    setup.refresh_suggestion(|| moved);
    assert_eq!(setup.local, moved.to_string());
    // The old interface has vanished and no private interface remains.
    setup.refresh_suggestion(|| Ipv4Addr::LOCALHOST);
    assert_eq!(setup.local, Ipv4Addr::LOCALHOST.to_string());
    // Reopening after joining another network detects its new address.
    setup.refresh_suggestion(|| moved);

    setup.join = false;
    assert_eq!(
        setup.connection().unwrap().address,
        SocketAddr::from((moved, PORT))
    );
    setup.local = "127.0.0.1".into();
    setup.local_auto = false;
    setup.refresh_suggestion(|| panic!("manual address should not be replaced"));
    assert_eq!(
        setup.connection().unwrap().address,
        SocketAddr::from(([127, 0, 0, 1], PORT))
    );

    setup.local.clear();
    setup.refresh_suggestion(|| original);
    assert_eq!(setup.local, original.to_string());
    setup.join = true;
    let again = setup.connection().unwrap();
    assert_eq!(again.address, first.address);
    assert!(again.guest == first.guest);
}

#[test]
fn t10_lan_editing_the_suggested_host_disables_auto_refresh() {
    use crate::platform::{Frame, test_input};
    let mut editor = Lobby::default();
    editor.network.open = true;
    let address = Ipv4Addr::new(192, 168, 1, 1);
    editor.network.refresh_suggestion(|| address);
    // Even editing the field back to its original value is an explicit
    // selection now, as opposed to leaving the automatic value alone.
    let mut input = test_input();
    input.address_edits[..2].copy_from_slice(b"\x081");
    editor.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.);
    assert_eq!(editor.network.local, address.to_string());
    assert!(!editor.network.local_auto);
    editor
        .network
        .refresh_suggestion(|| panic!("manual host selection must persist"));
}

#[test]
fn t10_lan_recent_address_selection_does_not_reorder_until_join() {
    let mut setup = Setup {
        join: true,
        local: "127.0.0.1".into(),
        remote: "192.168.0.5".into(),
        ..Setup::default()
    };
    setup.select_recent(true);
    setup.select_recent(false);
    assert_eq!(setup.remote, "192.168.0.5");
    setup.remote = "127.0.0.2".into();
    let first = setup.connection().unwrap();
    setup.remote.clear();
    setup.select_recent(false);
    assert_eq!(setup.remote, "127.0.0.2");
    setup.select_recent(true);
    assert_eq!(setup.remote, "127.0.0.2");
    for i in 3..=9 {
        setup.remote = format!("127.0.0.{i}");
        setup.connection().unwrap();
    }
    let before = setup.tickets.clone();
    assert_eq!(before.len(), RECENT_HOSTS);
    setup.remote.clear();
    setup.select_recent(true);
    assert_eq!(setup.remote, "127.0.0.9");
    for i in (2..9).rev() {
        setup.select_recent(true);
        assert_eq!(setup.remote, format!("127.0.0.{i}"));
    }
    setup.select_recent(true);
    assert_eq!(setup.remote, "127.0.0.9");
    setup.select_recent(false);
    assert_eq!(setup.remote, "127.0.0.2");
    assert!(setup.tickets == before);
    setup.join = false;
    setup.select_recent(true);
    assert_eq!(setup.local, "127.0.0.1");
    assert!(setup.tickets == before);
    setup.join = true;
    let selected = setup.connection().unwrap();
    assert!(selected.guest == first.guest);
    assert_eq!(setup.tickets.last().unwrap().0, first.address);
}

#[test]
fn t10_lan_recent_address_buttons_cancel_without_connecting() {
    use crate::platform::{Frame, Input, measure, test_input};
    let mut e = Lobby::default();
    e.network.open = true;
    e.network.join = true;
    e.network.local = "127.0.0.1".into();
    e.network.remote = "127.0.0.2".into();
    let first = e.network.connection().unwrap();
    e.network.remote = "127.0.0.3".into();
    e.network.connection().unwrap();
    let before = e.network.tickets.clone();

    let click = |e: &mut Lobby, label: &str| {
        let mut frame = Frame::default();
        assert!(
            e.draw(&mut Canvas::new(&mut frame, &test_input()), 0.)
                .is_none()
        );
        let item = frame.texts.iter().find(|t| t.text == label).unwrap();
        let input = Input {
            mx: item.x + measure(&item.text, item.size, item.font) * 0.5,
            my: item.y + item.size * 0.5,
            pressed: true,
            ..test_input()
        };
        assert!(
            e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.)
                .is_none()
        );
    };
    click(&mut e, "PREVIOUS ADDRESS");
    assert_eq!(e.network.remote, "127.0.0.2");
    click(&mut e, "NEXT ADDRESS");
    click(&mut e, "PREVIOUS ADDRESS");
    click(&mut e, "BACK    ESC");
    assert!(!e.network.open);
    assert!(e.network.tickets == before);
    assert_eq!(e.network.local, "127.0.0.1");
    e.network.show();
    let mut input = test_input();
    input.hits[13] = 1;
    let Some(selected) = e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.) else {
        panic!("expected explicit Join")
    };
    assert_eq!(selected.address, first.address);
    assert!(selected.guest == first.guest);
}

#[test]
fn t10_lan_auto_restores_detection_without_touching_guest_state() {
    let mut setup = Setup {
        join: true,
        orbit: true,
        local: "127.0.0.1".into(),
        remote: "127.0.0.8".into(),
        ..Setup::default()
    };
    setup.connection().unwrap();
    let tickets = setup.tickets.clone();
    setup.restore_auto(|| panic!("Join must not restore automatic host detection"));
    assert_eq!(setup.local, "127.0.0.1");
    setup.join = false;
    setup.refresh_suggestion(|| panic!("manual host text must survive"));
    let new = Ipv4Addr::new(192, 168, 1, 5);
    setup.restore_auto(|| new);
    assert_eq!(setup.local, new.to_string());
    assert!(setup.local_auto);
    setup.refresh_suggestion(|| Ipv4Addr::LOCALHOST);
    assert_eq!(setup.local, "127.0.0.1");
    assert_eq!(setup.remote, "127.0.0.8");
    assert!(setup.orbit && setup.tickets == tickets);
}

#[test]
fn t10_lan_auto_button_keeps_the_design_and_does_not_connect() {
    use crate::platform::{Frame, Input, measure, test_input};
    let mut e = Lobby::default();
    let design = e.ship.craft.encode();
    let name = e.ship.design_name().to_owned();
    e.network.open = true;
    e.network.join = true;
    e.network.remote = "127.0.0.8".into();
    e.network.local = "127.0.0.1".into();
    e.network.orbit = true;
    e.network.connection().unwrap();
    let tickets = e.network.tickets.clone();
    let mut frame = Frame::default();
    e.draw(&mut Canvas::new(&mut frame, &test_input()), 0.);
    assert!(!frame.texts.iter().any(|t| t.text == "AUTO"));
    e.network.join = false;
    let mut frame = Frame::default();
    e.draw(&mut Canvas::new(&mut frame, &test_input()), 0.);
    let auto = frame.texts.iter().find(|t| t.text == "AUTO").unwrap();
    let input = Input {
        mx: auto.x + measure(&auto.text, auto.size, auto.font) * 0.5,
        my: auto.y + auto.size * 0.5,
        pressed: true,
        ..test_input()
    };
    assert!(
        e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.)
            .is_none()
    );
    assert!(e.network.open && e.network.local_auto && e.network.orbit);
    e.network.refresh_suggestion(|| Ipv4Addr::new(10, 0, 0, 7));
    assert_eq!(e.network.local, "10.0.0.7");
    assert_eq!(e.network.remote, "127.0.0.8");
    assert!(e.network.tickets == tickets);
    assert_eq!(e.ship.craft.encode(), design);
    assert_eq!(e.ship.design_name(), name);
}
