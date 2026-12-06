//! Colours from the surroundings: samples what is around the camera on the client tick, a little at a time, and
//! keeps an eased colour the world lyrics draw in (`logic::ambient` has the rules).
//!
//! - The ground and walls: the first block from eye height down in each column of a 17 × 17 area, by its map colour,
//!   25 columns a tick (a full sweep every 12 ticks).
//! - Lights: any light-giving block found that way, by its id (fire, lava, soul fire, froglights...).
//! - Mobs within 16 blocks, by type, every 10 ticks.
//! - The biome's fog colour where you stand (the Nether's biomes tint everything).

use crate::logic::ambient::{self, Group};
use crate::sunrise::*;
use std::collections::HashMap;
use std::sync::Mutex;

const RADIUS: i32 = 8;
const SIDE: i32 = RADIUS * 2 + 1;
const COLUMNS_PER_TICK: i32 = 25;
/// How far down from eye height a column is searched.
const DEPTH: i32 = 10;
const MOB_RADIUS: f64 = 16.0;
const MOB_EVERY: u64 = 10;
/// How quickly the shown colour follows (seconds).
const EASE_S: f32 = 1.0;

#[derive(Clone, Copy)]
struct Info {
    air: bool,
    colour: Option<u32>,
    light: u8,
}

struct State {
    cursor: i32,
    ground: Group,
    lights: Group,
    /// The last full sweep's groups.
    swept: (Group, Group),
    mobs: Group,
    air: Group,
    target: Option<u32>,
    shown: Option<u32>,
    cache: HashMap<BlockState, Info>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static SHOWN: Mutex<Option<u32>> = Mutex::new(None);

/// The colour world lyrics draw in now, or None to keep the style's own.
pub fn colour() -> Option<u32> {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

fn info(host: &dyn ClientHost, cache: &mut HashMap<BlockState, Info>, s: BlockState) -> Info {
    if let Some(i) = cache.get(&s) {
        return *i;
    }
    let states = host.block_states();
    let air = states.is_air(s).unwrap_or(true);
    let light = if air { 0 } else { states.light_emission(s).unwrap_or(0) };
    let colour = if air {
        None
    } else if light > 0 {
        s.block().id(host).and_then(ambient::light_colour).or_else(|| map_colour(&states, s))
    } else {
        map_colour(&states, s)
    };
    let i = Info { air, colour, light };
    if cache.len() < 4096 {
        cache.insert(s, i);
    }
    i
}

fn map_colour(states: &BlockStates<'_>, s: BlockState) -> Option<u32> {
    let id = states.map_color(s)?;
    if id == 0 {
        return None;
    }
    // Packed as id × 4 + brightness; 2 is the full colour.
    let [r, g, b, _] = states.map_color_rgba(id.wrapping_mul(4).wrapping_add(2))?;
    Some((r as u32) << 16 | (g as u32) << 8 | b as u32)
}

/// Client tick. `on`: the setting is on and world lyrics show (otherwise nothing is sampled). `fallback`: the colour
/// to ease back to where nothing around has a colour (the style's highlight).
pub fn tick(host: &dyn ClientHost, tick: u64, on: bool, fallback: u32) {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !on {
        *g = None;
        *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let Some(cam) = host.camera_entity() else { return };
    let (Some(level), Some(eye)) = (cam.level(host), cam.eye_position(host)) else { return };
    let st = g.get_or_insert_with(|| State {
        cursor: 0,
        ground: Group::default(),
        lights: Group::default(),
        swept: (Group::default(), Group::default()),
        mobs: Group::default(),
        air: Group::default(),
        target: None,
        shown: None,
        cache: HashMap::new(),
    });
    // A teleport or a new level needs no reset: the old place's samples are gone after one sweep (12 ticks).
    let base = [eye[0].floor() as i32, eye[1].floor() as i32, eye[2].floor() as i32];
    // The ground and walls, a few columns at a time.
    for _ in 0..COLUMNS_PER_TICK {
        let (dx, dz) = (st.cursor % SIDE - RADIUS, st.cursor / SIDE - RADIUS);
        st.cursor += 1;
        let dist = ((dx * dx + dz * dz) as f32).sqrt();
        for dy in 0..DEPTH {
            let pos = [base[0] + dx, base[1] + 1 - dy, base[2] + dz];
            let Some(s) = level.block_state(host, pos) else { break };
            let i = info(host, &mut st.cache, s);
            if i.air {
                continue;
            }
            let near = 1.0 / (1.0 + (dist * dist + (dy * dy) as f32).sqrt() / 4.0);
            if let Some(c) = i.colour {
                if i.light > 0 {
                    st.lights.add(c, 2.0 * i.light as f32 / 15.0 * near);
                } else {
                    st.ground.add(c, near);
                }
            }
            break;
        }
        if st.cursor >= SIDE * SIDE {
            st.cursor = 0;
            st.swept = (std::mem::take(&mut st.ground), std::mem::take(&mut st.lights));
        }
    }
    // Mobs and the biome's air.
    if tick.is_multiple_of(MOB_EVERY) {
        let mut mobs = Group::default();
        let (min, max) = ([eye[0] - MOB_RADIUS, eye[1] - MOB_RADIUS / 2.0, eye[2] - MOB_RADIUS], [eye[0] + MOB_RADIUS, eye[1] + MOB_RADIUS / 2.0, eye[2] + MOB_RADIUS]);
        let _ = level.visit_entities_in(host, min, max, &mut |e| {
            if let Some(c) = (e != cam).then(|| e.kind(host).and_then(|k| k.id(host)).and_then(|n| ambient::mob_colour(n.as_str()))).flatten() {
                let d = e.position(host).map(|p| ((p[0] - eye[0]).powi(2) + (p[1] - eye[1]).powi(2) + (p[2] - eye[2]).powi(2)).sqrt()).unwrap_or(MOB_RADIUS);
                mobs.add(c, 1.5 / (1.0 + d as f32 / 4.0));
            }
            std::ops::ControlFlow::Continue(())
        });
        st.mobs = mobs;
        let mut air = Group::default();
        if let Some(fog) = level.client_biome(host, base).and_then(|b| level.biome_effects(host, &b)).and_then(|e| e.fog).filter(|&f| ambient::strong_fog(f)) {
            air.add(fog, 2.0);
        }
        st.air = air;
        let (ground, lights) = if st.swept.0.total() + st.swept.1.total() > 0.0 { st.swept } else { (st.ground, st.lights) };
        st.target = ambient::mix(&[(ground, ambient::GROUND_SHARE), (lights, ambient::LIGHT_SHARE), (st.mobs, ambient::MOB_SHARE), (st.air, ambient::AIR_SHARE)]);
    }
    // Ease toward the target, or back to the style's colour where nothing around has one.
    let target = st.target.unwrap_or(fallback & 0xFF_FFFF);
    st.shown = Some(match st.shown {
        None => target,
        Some(s) => ambient::ease(s, target, 0.05, EASE_S),
    });
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = st.shown;
    *DEBUG.lock().unwrap_or_else(|e| e.into_inner()) = format!(
        "ground {:.1}, lights {:.1}, mobs {:.1}, air {:.1}",
        st.swept.0.total(),
        st.swept.1.total(),
        st.mobs.total(),
        st.air.total()
    );
}

static DEBUG: Mutex<String> = Mutex::new(String::new());

/// The sample weights behind the colour, for the perf log.
pub fn debug() -> String {
    DEBUG.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
