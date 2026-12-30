//! Drive the same pause / resume boundary for a clean-process capture.
//! Only an explicit command-line directory can receive a test save.
use super::*;
use astral_explorers::{
    pilot::Command,
    recording::{MAX_BYTES, Playback, Recording, Start, StrikeSpeed},
};
use std::{fs::File, io::Read, path::Path};

impl Mission {
    pub(crate) fn protect_slots(dir: &Path, png: &str) -> Result<(), &'static str> {
        for name in ["0.kms", "1.kms", "pending.kms", "writer.lock"] {
            crate::platform::protect_capture_input(&dir.join(name), png)?;
        }
        Ok(())
    }

    pub(crate) fn read_recording(path: &Path) -> Result<Recording, &'static str> {
        let file = File::open(path).map_err(|_| "Cannot open flight recording")?;
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read flight recording")?;
        Recording::decode(&bytes).map_err(|_| "Invalid flight recording")
    }

    /// Keep the flown trail, even when the map was hidden during pre-roll.
    pub(crate) fn replay_at(
        tape: &Recording,
        tick: u32,
    ) -> Result<(Self, Playback<'_>), &'static str> {
        if tick > tape.ticks() {
            return Err("Tick past end of recording");
        }
        let mut player = tape
            .playback()
            .map_err(|_| "Invalid launch configuration")?;
        let mut m = Self::from_run(player.run().clone());
        if let Start::LunarImpact(angle) = tape.start() {
            m.camera.frame_lunar_impact(*angle);
        } else if matches!(tape.start(), Start::SaturnStrike(_)) {
            m.camera.frame_strike(tape.craft().check().size.height());
        }
        while player.tick() < tick {
            let flying = player.run().sim.status == astral_explorers::flight::Status::Flying;
            player.advance().map_err(|_| "Flight replay failed")?;
            m.observe_replay_loss(&player.run().sim);
            if flying {
                m.chart.record(&player.run().sim);
                m.effects.observe(&player.run().sim);
            }
        }
        m.run.clone_from(player.run());
        Ok((m, player))
    }

    /// Stop on an exact control tick even if an interrupted step used less
    /// than 1/60 s. Leave the final frame paused for offscreen drawing.
    pub(crate) fn capture_strike(speed: StrikeSpeed, ticks: u32) -> Result<Self, &'static str> {
        Self::saturn_strike(speed, false)?.capture_impact(ticks)
    }

    pub(crate) fn capture_impact(self, ticks: u32) -> Result<Self, &'static str> {
        let mut m = self;
        if ticks > 0 {
            m.command(Command::Pause);
            for _ in 0..ticks {
                let before = m.run.sim.time;
                m.advance(1. / 60.);
                if m.run.sim.time <= before || m.run.sim.encounters.limited {
                    return Err("Impact stopped before the requested frame");
                }
            }
            m.command(Command::Pause);
        }
        Ok(m)
    }

    pub(crate) fn capture_recording(path: &Path, tick: Option<u32>) -> Result<Self, &'static str> {
        let tape = Self::read_recording(path)?;
        let (mut m, player) = Self::replay_at(&tape, tick.unwrap_or(tape.ticks()))?;
        let mut session = player.branch();
        session.command(super::super::Command::Suspend(true));
        m.run.clone_from(session.run());
        // Use the roster at the requested tick, just as a restored save does.
        m.use_session_pilot(&session);
        m.resumed = session.practice_craft().is_none();
        m.origin = Some(Arc::new(session.checkpoint()));
        m.menu = true;
        Ok(m)
    }

    pub(crate) fn capture_saved(dir: &Path) -> Result<Self, &'static str> {
        let (generation, saved, view) = save::load(dir).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => "No saved flight found",
            io::ErrorKind::WouldBlock => "Save in use by another session",
            io::ErrorKind::InvalidData => "Damaged or incompatible flight save",
            _ => "Cannot restore flight",
        })?;
        let mut m = Self::restored(saved, view, false).map_err(|_| "Cannot display flight")?;
        m.files.notice = Notice::Loaded(generation);
        Ok(m)
    }

    pub(crate) fn publish_capture(&self, dir: &Path) -> Result<(), &'static str> {
        let saved = self.origin.as_ref().ok_or("Expected replayed flight")?;
        save::publish(dir, saved, &save::Display::capture(self))
            .map_err(|_| "Cannot store flight")?;
        Ok(())
    }

    pub(crate) fn capture_menu(&mut self, open: bool) {
        if self.menu != open {
            self.set_menu(open);
        }
    }
}
