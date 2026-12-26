//! Desktop boundary. Only the network worker owns a connection and a
//! speculative world. Headless observers can also use Host/Guest directly.
use super::*;

pub enum Connection {
    Host(Box<Host>),
    Guest(Box<Guest>),
}

impl Connection {
    pub fn open(
        address: SocketAddr,
        ticket: Option<Ticket>,
        craft: &Craft,
        site: Site,
    ) -> io::Result<Self> {
        match ticket {
            Some(ticket) => Guest::connect(address, ticket, craft, site)
                .map(Box::new)
                .map(Self::Guest),
            None => Host::bind(address, craft, site)
                .map(Box::new)
                .map(Self::Host),
        }
    }

    pub fn poll(&mut self, now: Instant) -> io::Result<()> {
        match self {
            Self::Host(s) => s.poll(now),
            Self::Guest(c) => c.poll(now),
        }
    }

    pub fn send(&mut self, order: Order) -> io::Result<()> {
        match self {
            Self::Host(s) => s.send(order),
            Self::Guest(c) => c.send(order),
        }
    }

    pub fn receipt(&self) -> (u64, bool) {
        match self {
            Self::Host(s) => s.receipt(),
            Self::Guest(c) => c.receipt(),
        }
    }

    pub fn last_rejection(&self) -> u64 {
        match self {
            Self::Host(s) => s.last_rejection(),
            Self::Guest(c) => c.last_rejection(),
        }
    }

    /// Nonzero only when the most recently sent stick sample was refused.
    pub fn refused_axes(&self) -> u64 {
        match self {
            Self::Host(s) => s.refusals.refused_axes,
            Self::Guest(c) => c.refusals.refused_axes,
        }
    }

    /// Ship and control lease still holding non-neutral axes at the last
    /// verified boundary. Never take this information from the forecast.
    pub fn held_axes(&self) -> Option<(usize, u64)> {
        let (game, pilot) = match self {
            Self::Host(s) => (s.session(), 0),
            Self::Guest(c) => c.current()?,
        };
        let seat = game.seats.get(pilot)?;
        (seat.sticks != Sticks::default()).then(|| (game.vehicles[seat.ship].id, seat.term))
    }

    pub fn publish(&self, run: &mut Run, ships: &mut Vec<Ship>) -> Option<Brief> {
        let (base, view, pilot) = match self {
            Self::Host(s) => (s.session(), s.predicted(), 0),
            Self::Guest(c) => {
                let (base, pilot) = c.current()?;
                (base, c.predicted()?.0, pilot)
            }
        };
        let brief = view.publish(pilot, run)?;
        // A predicted collision may disappear entirely. Never let it
        // advance irreversible audio and particle event cursors.
        let ship = base.world().ship(base.seats[pilot].ship)?;
        run.sim.copy_observations(ship);
        ships.clear();
        ships.extend(view.ships());
        Some(brief)
    }
}
