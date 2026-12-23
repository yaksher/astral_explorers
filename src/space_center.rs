//! A local flight branches from a parked world. A LAN session keeps a
//! live worker while the player uses assembly and the tracking station.
use super::*;
use crate::center::{Action as Choice, Id, Row};
use astral_explorers::{
    flight::{Debris, Site},
    pilot::multiplayer::Input as Order,
    recording::Edit,
};

fn fragments(rows: &mut Vec<Row>, pieces: &[Debris], delete: bool) {
    rows.extend(pieces.iter().enumerate().map(|(i, d)| Row {
        id: Id::Debris(i),
        name: format!("Debris {}", i + 1),
        status: if d.parked() {
            Status::Landed
        } else {
            Status::Flying
        },
        grounded: d.parked(),
        body: d.body,
        altitude: (d.pos - d.body.position(d.time)).len() - d.body.radius(),
        parts: d.instances().len(),
        age: d.time - d.born_at(),
        pilot_access: false,
        delete,
    }));
}

impl Game {
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(m) = &self.lan {
            let Some(brief) = m.brief() else { return rows };
            let own = m
                .lan_ships()
                .iter()
                .filter(|v| v.owner == brief.pilot)
                .count();
            for v in m.lan_ships() {
                let mine = v.owner == brief.pilot && !v.active && !m.lan_pending();
                rows.push(Row {
                    id: Id::Ship(v.id),
                    name: format!(
                        "P{}  /  Ship {}{}",
                        v.owner + 1,
                        v.id + 1,
                        if v.active { "  (piloted)" } else { "" }
                    ),
                    status: v.status,
                    grounded: v.grounded,
                    body: v.body,
                    altitude: v.altitude,
                    parts: v.parts,
                    age: v.age,
                    pilot_access: mine,
                    delete: mine && own > 1,
                });
            }
            fragments(
                &mut rows,
                m.lan_debris(),
                brief.pilot == 0 && !m.lan_pending(),
            );
        } else if let Some(s) = &self.world.parked {
            let f = &s.run().sim;
            for (i, (v, ship)) in s.vessels().iter().zip(f.ships()).enumerate() {
                rows.push(Row {
                    id: Id::Ship(i),
                    name: v.name.clone(),
                    status: ship.status,
                    grounded: ship.grounded(),
                    body: ship.body,
                    altitude: ship.altitude(),
                    parts: ship.display_group().instances.len(),
                    age: f.time - v.launched,
                    pilot_access: true,
                    delete: true,
                });
            }
            fragments(&mut rows, f.debris(), true);
        }
        rows
    }

    pub(super) fn home(&mut self) {
        self.center.home();
        self.screen = Screen::Center;
    }

    pub(super) fn notify(&mut self, why: &'static str) {
        match &mut self.screen {
            Screen::Center => self.center.notify(why),
            Screen::Flight(m) => m.world_error(why),
            _ => self.editor.notify(why),
        }
    }

    pub(super) fn start_flight(&mut self, departure: Departure) {
        if let Some(m) = &mut self.lan {
            if let Err(why) = self.editor.report.stages() {
                self.notify(why);
                return;
            }
            let site = match departure {
                Departure::Orbit(Body::Vale) => Site::Orbit,
                Departure::Pad => Site::Apron,
                _ => {
                    self.notify("Choose Vale pad or orbit for LAN");
                    return;
                }
            };
            if let Err(e) = m.lan_request(Order::Launch(Box::new(self.editor.craft.clone()), site))
            {
                self.notify(e)
            }
        } else {
            let result = self.world.depart(&self.editor, departure, self.realtime);
            self.enter_flight(result);
        }
    }
    pub(super) fn return_to_center(&mut self) {
        let Screen::Flight(m) = &mut self.screen else {
            return;
        };
        if m.brief().is_some() {
            if let Err(why) = m.lan_request(Order::Return) {
                self.notify(why);
                return;
            }
            let Screen::Flight(worker) = std::mem::take(&mut self.screen) else {
                unreachable!()
            };
            self.lan = Some(worker);
            self.home();
        } else if let Err(e) = self.world.park(m) {
            self.notify(e)
        } else if !self.world.persistent {
            self.home()
        }
    }

    pub(super) fn poll_world(&mut self) {
        match self.world.poll() {
            Ok(true) if matches!(self.screen, Screen::Flight(_)) => self.home(),
            Err(e) => self.notify(e),
            _ => {}
        }
        if let Some(m) = &mut self.lan {
            match m.background_lan() {
                Ok(true) => {
                    self.screen = Screen::Flight(self.lan.take().unwrap());
                    if self.frame_stats.is_some() {
                        self.frame_stats = Some(frame_stats::FrameStats::new());
                    }
                }
                Err(e) => {
                    if m.brief().is_none() {
                        self.lan = None;
                        self.home()
                    }
                    self.notify(e);
                }
                _ => {}
            }
        }
        self.editor.connected = self.lan.is_some();
    }

    pub(super) fn draw_center(&mut self, g: &mut Canvas) {
        let rows = if self.center.tracking {
            self.rows()
        } else {
            Vec::new()
        };
        let world = if let Some(m) = &self.lan {
            Some((&m.run.sim, m.lan_ships().len()))
        } else {
            self.world
                .parked
                .as_ref()
                .map(|s| (&s.run().sim, s.vessels().len()))
        };
        let pilot = self.lan.as_ref().and_then(|m| m.brief()).map(|b| b.pilot);
        let action = self
            .center
            .draw(g, self.editor.design_name(), &rows, pilot, world);
        g.f.scene[18] = self.clouds as u8 as f32;
        if let Some(action) = action
            && let Err(why) = self.choose(action)
        {
            self.center.notify(why)
        }
    }

    fn choose(&mut self, action: Choice) -> Result<(), &'static str> {
        match action {
            Choice::Bay => self.screen = Screen::Bay,
            Choice::Launch => self.launch(),
            Choice::Leave => {
                self.lan = None;
                self.home()
            }
            _ if self.lan.is_some() => {
                let order = match action {
                    Choice::Pilot(i) => Order::Pilot(i),
                    Choice::Delete(Id::Ship(i)) => Order::Delete(i),
                    Choice::Delete(Id::Debris(i)) => Order::DeleteDebris(i),
                    Choice::Cull { keep, smallest } => Order::Cull {
                        keep,
                        oldest: !smallest,
                    },
                    _ => unreachable!(),
                };
                self.lan.as_mut().unwrap().lan_request(order)?;
            }
            Choice::Pilot(i) => self.enter_flight(self.world.pilot(i, self.realtime)),
            Choice::Delete(Id::Ship(i)) => self.world.edit(Edit::Delete(i))?,
            Choice::Delete(Id::Debris(i)) => self.world.edit(Edit::DeleteDebris(i))?,
            Choice::Cull { keep, smallest } => self.world.edit(Edit::Cull {
                keep,
                oldest: !smallest,
            })?,
        }
        Ok(())
    }
}
