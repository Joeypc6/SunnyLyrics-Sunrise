//! The playback clock (spec 01 "The clock"): extrapolates the media session's snapshot and smooths it.

/// What the OS media session last said about the position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub position_ms: i64,
    /// Wall clock (Unix ms) at which `position_ms` was true.
    pub sampled_at: i64,
    pub playing: bool,
    pub rate: f64,
    /// 0 when unknown.
    pub duration_ms: i64,
}

impl Sample {
    /// The position this sample predicts for wall time `now`.
    pub fn predict(&self, now: i64) -> i64 {
        let mut p = self.position_ms;
        if self.playing {
            p = p.saturating_add((now.saturating_sub(self.sampled_at).max(0) as f64 * self.rate) as i64);
        }
        if self.duration_ms > 0 {
            p = p.min(self.duration_ms);
        }
        p.max(0)
    }
}

/// Differences below this are jitter and are ignored.
pub const SNAP_MS: i64 = 400;
/// Smaller drifts are slewed: each sample pulls the clock a quarter of the way, so a stale first sample can't leave a
/// standing lag (the user saw word-by-word styles trail the song).
pub const SLEW_MIN_MS: i64 = 30;
/// Jumps beyond this (or any backwards snap) are seeks.
pub const SEEK_MS: i64 = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    /// Kept running on its own.
    Kept,
    /// Pulled to the new sample (small drift).
    Snapped,
    /// A seek: animations reset.
    Seek,
}

/// The shown clock: runs from its own last value and follows the samples only when they disagree enough.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    /// Position at `at` (wall ms).
    base: i64,
    at: i64,
    playing: bool,
    rate: f64,
    duration: i64,
    started: bool,
}

impl Clock {
    pub fn position(&self, now: i64) -> i64 {
        if !self.started {
            return 0;
        }
        let mut p = self.base;
        if self.playing {
            p = p.saturating_add((now.saturating_sub(self.at).max(0) as f64 * self.rate) as i64);
        }
        if self.duration > 0 {
            p = p.min(self.duration);
        }
        p.max(0)
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Feed a sample read at wall time `now`.
    pub fn update(&mut self, s: &Sample, now: i64) -> Update {
        let predicted = s.predict(now);
        if !self.started {
            *self = Clock { base: predicted, at: now, playing: s.playing, rate: s.rate, duration: s.duration_ms, started: true };
            return Update::Seek;
        }
        let ours = self.position(now);
        let state_changed = self.playing != s.playing || (self.rate - s.rate).abs() > 1e-6;
        self.duration = s.duration_ms;
        let diff = predicted.saturating_sub(ours);
        let result = if diff.saturating_abs() > SEEK_MS || diff < -SNAP_MS {
            Update::Seek
        } else if diff.saturating_abs() > SNAP_MS {
            Update::Snapped
        } else {
            Update::Kept
        };
        if result != Update::Kept || state_changed {
            // Re-base: at the sample on a snap, else keep our own value so pausing doesn't jump.
            self.base = if result == Update::Kept { ours } else { predicted };
            self.at = now;
            self.playing = s.playing;
            self.rate = s.rate;
        } else if self.playing && diff.saturating_abs() > SLEW_MIN_MS {
            self.base = ours.saturating_add(diff / 4);
            self.at = now;
        }
        result
    }

    /// Take `s` exactly, without counting it as a seek: the player's own timeline arriving after a stand-in one,
    /// a few hundred ms off at most, which the slew would leave as a standing lag under `SLEW_MIN_MS`.
    pub fn resync(&mut self, s: &Sample, now: i64) {
        *self = Clock { base: s.predict(now), at: now, playing: s.playing, rate: s.rate, duration: s.duration_ms, started: true };
    }

    pub fn reset(&mut self) {
        *self = Clock::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_sec_extreme_samples() {
        for n in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
            for rate in [1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                for at in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
                    let s = Sample { position_ms: n, sampled_at: at, playing: true, rate, duration_ms: n };
                    let mut c = Clock::default();
                    for now in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
                        assert!(s.predict(now) >= 0);
                        c.update(&s, now);
                        c.update(&Sample { position_ms: at, ..s }, now);
                        assert!(c.position(now) >= 0);
                        c.resync(&s, now);
                    }
                }
            }
        }
    }

    fn s(pos: i64, at: i64, playing: bool) -> Sample {
        Sample { position_ms: pos, sampled_at: at, playing, rate: 1.0, duration_ms: 0 }
    }

    #[test]
    fn t_clk_1_playing() {
        let mut c = Clock::default();
        c.update(&s(10_000, 0, true), 0);
        assert_eq!(c.position(2000), 12_000);
    }

    #[test]
    fn t_clk_2_paused() {
        let mut c = Clock::default();
        c.update(&s(10_000, 0, false), 0);
        assert_eq!(c.position(2000), 10_000);
    }

    #[test]
    fn t_clk_3_rate() {
        let mut c = Clock::default();
        c.update(&Sample { rate: 2.0, ..s(10_000, 0, true) }, 0);
        assert_eq!(c.position(2000), 14_000);
    }

    #[test]
    fn t_clk_4_snaps() {
        let mut c = Clock::default();
        c.update(&s(10_000, 0, true), 0);
        // At now=1000 our clock says 11 000.
        assert_eq!(c.update(&s(11_300, 1000, true), 1000), Update::Kept);
        // Kept, but slewed a quarter of the way.
        assert_eq!(c.position(1000), 11_075);
        let mut c = Clock::default();
        c.update(&s(10_000, 0, true), 0);
        assert_eq!(c.update(&s(11_600, 1000, true), 1000), Update::Snapped);
        assert_eq!(c.position(1000), 11_600);
        assert_eq!(c.update(&s(13_600, 1000, true), 1000), Update::Seek);
        assert_eq!(c.update(&s(13_100, 1000, true), 1000), Update::Seek);
    }

    #[test]
    fn t_clk_5_clamped() {
        let mut c = Clock::default();
        c.update(&Sample { duration_ms: 10_500, ..s(10_000, 0, true) }, 0);
        assert_eq!(c.position(5000), 10_500);
    }

    #[test]
    fn slew_removes_a_standing_lag() {
        // The first sample was 300 ms stale; later samples are right. The lag must go away, not stay.
        let mut c = Clock::default();
        c.update(&s(9_700, 0, true), 0);
        for k in 1..=12 {
            let now = k * 500;
            c.update(&s(10_000 + now, now, true), now);
        }
        assert!((c.position(6000) - 16_000).abs() <= 30, "{}", c.position(6000));
    }

    #[test]
    fn resync_takes_the_sample_exactly() {
        let mut c = Clock::default();
        c.update(&Sample { position_ms: 0, sampled_at: 1000, playing: true, rate: 1.0, duration_ms: 0 }, 1000);
        c.resync(&Sample { position_ms: 0, sampled_at: 1026, playing: true, rate: 1.0, duration_ms: 0 }, 2000);
        assert_eq!(c.position(2000), 974);
        assert_eq!(c.update(&Sample { position_ms: 1000, sampled_at: 2026, playing: true, rate: 1.0, duration_ms: 0 }, 2500), Update::Kept);
        assert_eq!(c.position(2500), 1474);
    }

    #[test]
    fn pause_keeps_position() {
        let mut c = Clock::default();
        c.update(&s(10_000, 0, true), 0);
        c.update(&s(11_100, 1000, false), 1000);
        assert_eq!(c.position(5000), 11_000);
    }
}
