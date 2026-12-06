//! Glide lead (spec 09): while you fly fast, new world lyrics appear where you are going, not behind you.

/// Below this speed (blocks/s) there is no lead: walking and sprinting keep lines where they were.
pub const MIN_SPEED: f64 = 8.0;
/// Lines are pushed ahead by this much travel time (s).
pub const LEAD_S: f64 = 0.6;
/// Never more than this far ahead (blocks).
pub const MAX_LEAD: f64 = 12.0;
/// The speed is smoothed over this long (ms).
pub const SMOOTH_MS: f64 = 300.0;
/// A jump faster than this (blocks/s) is a teleport or respawn, not flight: start again.
const TELEPORT: f64 = 120.0;

/// The camera's smoothed velocity, fed once per frame.
#[derive(Clone, Debug, Default)]
pub struct Glide {
    last: Option<([f64; 3], i64)>,
    vel: [f64; 3],
}

impl Glide {
    pub const fn new() -> Self {
        Glide { last: None, vel: [0.0; 3] }
    }

    pub fn update(&mut self, pos: [f64; 3], now_ms: i64) {
        if let Some((p, t)) = self.last {
            let dt = (now_ms - t) as f64;
            if dt <= 0.0 {
                return;
            }
            let v = [(pos[0] - p[0]) * 1000.0 / dt, (pos[1] - p[1]) * 1000.0 / dt, (pos[2] - p[2]) * 1000.0 / dt];
            if len(v) > TELEPORT || dt > 1000.0 {
                self.vel = [0.0; 3];
            } else {
                let k = 1.0 - (-dt / SMOOTH_MS).exp();
                for i in 0..3 {
                    self.vel[i] += (v[i] - self.vel[i]) * k;
                }
            }
        }
        self.last = Some((pos, now_ms));
    }

    /// The smoothed velocity (blocks/s).
    pub fn velocity(&self) -> [f64; 3] {
        self.vel
    }

    pub fn speed(&self) -> f64 {
        len(self.vel)
    }

    /// How far ahead to place a new line (zero below `MIN_SPEED`).
    pub fn lead(&self) -> [f64; 3] {
        let s = self.speed();
        if s < MIN_SPEED {
            return [0.0; 3];
        }
        let k = (s * LEAD_S).min(MAX_LEAD) / s;
        [self.vel[0] * k, self.vel[1] * k, self.vel[2] * k]
    }
}

fn len(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fly(g: &mut Glide, speed: f64, ms: i64) {
        // 60 frames a second along +x for `ms`.
        let start = g.last.map_or((0.0, 0), |(p, t)| (p[0], t));
        let mut t = start.1;
        let mut x = start.0;
        while t < start.1 + ms {
            t += 16;
            x += speed * 0.016;
            g.update([x, 64.0, 0.0], t);
        }
    }

    #[test]
    fn t_gld_1_walking_has_no_lead() {
        let mut g = Glide::default();
        fly(&mut g, 5.6, 2000);
        assert_eq!(g.lead(), [0.0; 3]);
    }

    #[test]
    fn t_gld_2_flying_leads_ahead() {
        let mut g = Glide::default();
        fly(&mut g, 20.0, 3000);
        let l = g.lead();
        assert!((l[0] - 12.0).abs() < 0.3, "{l:?}");
        assert!(l[1].abs() < 0.01 && l[2].abs() < 0.01);
    }

    #[test]
    fn t_gld_3_capped_and_teleport_resets() {
        let mut g = Glide::default();
        fly(&mut g, 60.0, 3000);
        assert!((g.lead()[0] - MAX_LEAD).abs() < 0.01);
        let (p, t) = g.last.unwrap();
        g.update([p[0] + 500.0, p[1], p[2]], t + 16);
        assert_eq!(g.lead(), [0.0; 3]);
    }

    #[test]
    fn t_gld_4_smoothed() {
        let mut g = Glide::default();
        fly(&mut g, 0.0, 500);
        fly(&mut g, 30.0, 100);
        // 100 ms into a 300 ms smoothing: well under full speed.
        assert!(g.speed() < 15.0 && g.speed() > 5.0, "{}", g.speed());
    }
}
