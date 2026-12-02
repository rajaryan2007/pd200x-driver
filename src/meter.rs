//! Level meter ballistics: instant attack, smooth release, a falling peak and a scrolling history.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Bottom of the meter scale.
pub const FLOOR_DB: f32 = -60.0;
/// Above this the meter counts as speech.
pub const SPEECH_DB: f32 = -50.0;
/// Speech should peak in this range.
pub const TARGET_DB: (f32, f32) = (-12.0, -6.0);

const RELEASE_DB_PER_S: f32 = 30.0;
const PEAK_HOLD: Duration = Duration::from_millis(1200);
const PEAK_FALL_DB_PER_S: f32 = 15.0;
/// Enough level reports to fill a wide terminal with the waveform.
const HISTORY: usize = 640;

pub struct Meter {
    /// Last level the microphone reported.
    last: Option<f32>,
    shown: f32,
    peak: f32,
    peak_at: Instant,
    history: VecDeque<f32>,
    ticked: Instant,
}

/// Position of `db` on the scale, 0 at the floor and 1 at 0 dBFS.
pub fn norm(db: f32) -> f32 {
    ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
}

impl Meter {
    pub fn new(now: Instant) -> Self {
        Self {
            last: None,
            shown: FLOOR_DB,
            peak: FLOOR_DB,
            peak_at: now,
            history: VecDeque::with_capacity(HISTORY),
            ticked: now,
        }
    }

    pub fn report(&mut self, db: f32, now: Instant) {
        self.last = Some(db);
        self.shown = self.shown.max(db);
        if db >= self.peak {
            self.peak = db;
            self.peak_at = now;
        }
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(db);
    }

    /// Advances the release and the peak fall to `now`.
    pub fn tick(&mut self, now: Instant) {
        let dt = now.duration_since(self.ticked).as_secs_f32();
        self.ticked = now;
        let floor = self.last.unwrap_or(FLOOR_DB).max(FLOOR_DB);
        self.shown = (self.shown - RELEASE_DB_PER_S * dt).max(floor);
        if now.duration_since(self.peak_at) > PEAK_HOLD {
            self.peak = (self.peak - PEAK_FALL_DB_PER_S * dt).max(self.shown);
        }
    }

    pub fn last(&self) -> Option<f32> {
        self.last
    }

    pub fn shown(&self) -> f32 {
        self.shown
    }

    pub fn peak(&self) -> f32 {
        self.peak
    }

    pub fn speaking(&self) -> bool {
        self.shown > SPEECH_DB
    }

    /// Reported levels, newest first.
    pub fn history(&self) -> impl Iterator<Item = f32> + '_ {
        self.history.iter().rev().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_is_instant_and_release_is_smooth() {
        let t0 = Instant::now();
        let mut m = Meter::new(t0);
        m.report(-10.0, t0);
        m.tick(t0);
        assert_eq!(m.shown(), -10.0);

        m.report(-40.0, t0);
        m.tick(t0 + Duration::from_millis(100));
        assert!((m.shown() - -13.0).abs() < 0.01);
        m.tick(t0 + Duration::from_secs(5));
        assert_eq!(m.shown(), -40.0);
    }

    #[test]
    fn peak_holds_then_falls_to_the_level() {
        let t0 = Instant::now();
        let mut m = Meter::new(t0);
        m.report(-6.0, t0);
        m.report(-30.0, t0);
        m.tick(t0 + Duration::from_secs(1));
        assert_eq!(m.peak(), -6.0);
        m.tick(t0 + Duration::from_millis(1400));
        assert!(m.peak() < -6.0 && m.peak() > -30.0);
        m.tick(t0 + Duration::from_secs(10));
        assert_eq!(m.peak(), -30.0);
    }

    #[test]
    fn history_is_bounded_and_newest_first() {
        let t0 = Instant::now();
        let mut m = Meter::new(t0);
        for i in 0..HISTORY + 5 {
            m.report(-(i as f32), t0);
        }
        assert_eq!(m.history().count(), HISTORY);
        assert_eq!(m.history().next(), Some(-((HISTORY + 4) as f32)));
    }
}
