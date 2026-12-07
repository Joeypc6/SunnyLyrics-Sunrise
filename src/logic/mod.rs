//! Every rule of the spec as plain Rust, with the acceptance tests of `spec/tests.md`. No Sunrise types.

pub mod ambient;
pub mod apps;
pub mod arabic;
mod arabic_metrics;
pub mod cache;
pub mod clock;
pub mod glide;
pub mod karaoke;
pub mod kopuz;
pub mod local;
pub mod lrc;
pub mod lrclib;
pub mod motion;
pub mod names;
pub mod party;
pub mod perf;
pub mod spotify;
pub mod style;
pub mod worker;

/// Ease-out cubic, 0..1.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
