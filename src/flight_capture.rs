//! Drive the same pause / resume boundary for a clean-process capture.
//! Only an explicit command-line directory can receive a test save.
use super::*;
use astral_explorers::recording::{MAX_BYTES, Playback, Recording};
use std::{fs::File, io::Read, path::Path};

impl Mission {
    pub(crate) fn protect_slots(dir: &Path, png: &str) -> Result<(), &'static str> {
        for name in [
            "0.kms",
            "1.kms",
            "pending.kms",
            "0.kmc",
            "1.kmc",
            "pending.kmc",
            "writer.lock",
        ] {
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
        while player.tick() < tick {
            let flying = player.run().sim.status == astral_explorers::flight::Status::Flying;
            player.advance().map_err(|_| "Flight replay failed")?;
            if flying {
                m.chart.record(&player.run().sim);
            }
        }
        m.run.clone_from(player.run());
        Ok((m, player))
    }

    pub(crate) fn capture_recording(path: &Path, tick: Option<u32>) -> Result<Self, &'static str> {
        let tape = Self::read_recording(path)?;
        let (mut m, player) = Self::replay_at(&tape, tick.unwrap_or(tape.ticks()))?;
        let mut session = player.branch();
        session.command(super::super::Command::Suspend(true));
        m.run.clone_from(session.run());
        m.cached = Some(Arc::new(session));
        m.menu = true;
        Ok(m)
    }

    pub(crate) fn capture_saved(dir: &Path) -> Result<Self, &'static str> {
        let (generation, saved, view) =
            save::load(dir, None, |_, _| true).map_err(|e| match e.kind() {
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
        let saved = self.cached.as_ref().ok_or("Expected replayed flight")?;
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
