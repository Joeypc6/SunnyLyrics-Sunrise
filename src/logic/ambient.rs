//! Colours from the surroundings (2026-12-06): world lyrics take on the colour of what is around you: fiery by a fire
//! or lava, purple in a warped forest or by endermen, green by zombies or in green country. This is the pure part:
//! which blocks and mobs give which colour, how the samples mix, and how the mix is made readable. The game side
//! (`game::ambient`) does the sampling.

/// A colour a light-giving block casts, by its id (`minecraft:fire`); None to use its map colour.
pub fn light_colour(id: &str) -> Option<u32> {
    let name = id.rsplit(':').next().unwrap_or(id);
    Some(match name {
        "fire" | "campfire" | "torch" | "wall_torch" | "lantern" | "jack_o_lantern" | "furnace" | "blast_furnace" | "smoker" | "candle" | "copper_torch" | "copper_wall_torch" => FIRE,
        "lava" | "lava_cauldron" | "magma_block" => LAVA,
        "soul_fire" | "soul_campfire" | "soul_torch" | "soul_wall_torch" | "soul_lantern" => SOUL,
        "glowstone" | "shroomlight" | "ochre_froglight" | "redstone_lamp" => 0xFFD36A,
        "sea_lantern" | "beacon" | "conduit" => 0x8FF0FF,
        "redstone_torch" | "redstone_wall_torch" | "redstone_ore" | "deepslate_redstone_ore" => 0xFF3A3A,
        "crying_obsidian" | "respawn_anchor" | "nether_portal" | "end_portal" | "end_gateway" | "amethyst_cluster" | "large_amethyst_bud" | "medium_amethyst_bud" => PURPLE,
        "verdant_froglight" => 0x9BFF6A,
        "pearlescent_froglight" => 0xF4A8FF,
        "sculk_catalyst" | "sculk_sensor" | "calibrated_sculk_sensor" | "sculk_shrieker" => 0x2FD6D0,
        "glow_lichen" => 0xB8F0C8,
        _ if name.ends_with("_candle") || name.ends_with("candle_cake") => FIRE,
        _ => return None,
    })
}

const FIRE: u32 = 0xFF7A1F;
const LAVA: u32 = 0xFF5A10;
const SOUL: u32 = 0x5FE6FF;
const PURPLE: u32 = 0xC064FF;
const GREEN: u32 = 0x6BFF5A;

/// Whether a biome's fog colour is strong enough to tint the lyrics (the Nether's are; the Overworld's pale blues
/// are not).
pub fn strong_fog(c: u32) -> bool {
    to_hsv(c).1 >= 0.5
}

/// The colour a mob brings, by its type id (`minecraft:zombie`); None for most (animals, villagers, players).
pub fn mob_colour(id: &str) -> Option<u32> {
    let name = id.rsplit(':').next().unwrap_or(id);
    Some(match name {
        "zombie" | "zombie_villager" | "husk" | "drowned" | "creeper" | "slime" | "bogged" | "zombie_horse" | "turtle" | "frog" => GREEN,
        "enderman" | "endermite" | "shulker" | "ender_dragon" | "end_crystal" | "witch" | "evoker" | "illusioner" => PURPLE,
        "blaze" | "magma_cube" | "strider" => FIRE,
        "ghast" | "happy_ghast" => 0xFFE0E0,
        "spider" | "cave_spider" | "ravager" => 0xFF4040,
        "piglin" | "piglin_brute" | "zombified_piglin" => 0xFFC63A,
        "hoglin" | "zoglin" => 0xFF8A70,
        "warden" | "guardian" | "elder_guardian" | "glow_squid" => 0x2FD6D0,
        "allay" | "vex" | "breeze" => 0x8FD8FF,
        "skeleton" | "stray" | "snow_golem" => 0xD6ECFF,
        "wither_skeleton" | "wither" => 0x8A6CFF,
        "phantom" => 0x7F9BFF,
        "bee" => 0xFFD23A,
        "axolotl" => 0xFF9FD0,
        _ => return None,
    })
}

/// Red, green, blue in 0..1.
fn rgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 0xFF) as f32 / 255.0, ((c >> 8) & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0]
}

/// Hue (0..1), saturation and value.
pub fn to_hsv(c: u32) -> (f32, f32, f32) {
    let [r, g, b] = rgb(c);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let s = if max > 0.0 { d / max } else { 0.0 };
    let h = if d <= 1e-6 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, max)
}

/// One kind of sample (the ground, lights, mobs, the biome's air), summed as hue vectors so that, say, red and orange
/// mix to red-orange and not to a muddy brown.
#[derive(Clone, Copy, Debug, Default)]
pub struct Group {
    x: f32,
    y: f32,
    weight: f32,
    /// Sum of weight × saturation (how colourful the samples were).
    colourful: f32,
}

impl Group {
    /// Add a colour with a weight; grey samples count, but pull toward no colour.
    pub fn add(&mut self, c: u32, weight: f32) {
        let (h, s, v) = to_hsv(c);
        if weight <= 0.0 || v < 0.08 {
            return;
        }
        let a = h * std::f32::consts::TAU;
        self.x += a.cos() * s * weight;
        self.y += a.sin() * s * weight;
        self.weight += weight;
        self.colourful += s * weight;
    }

    pub fn total(&self) -> f32 {
        self.weight
    }

    /// The group's hue and how strongly it holds it (0..1: 1 when every sample was the same vivid hue).
    fn pull(&self) -> Option<(f32, f32)> {
        if self.weight <= 1e-6 {
            return None;
        }
        let len = self.x.hypot(self.y) / self.weight;
        Some((self.y.atan2(self.x) / std::f32::consts::TAU, len.clamp(0.0, 1.0)))
    }
}

/// How much each group may count at most: a fire or a mob close by outweighs the ground, the biome's air only tints.
pub const GROUND_SHARE: f32 = 1.0;
pub const LIGHT_SHARE: f32 = 2.5;
pub const MOB_SHARE: f32 = 2.0;
pub const AIR_SHARE: f32 = 2.5;

/// Mix the groups into one readable lyric colour, or None when nothing around has a colour to speak of (stone, snow,
/// a pale sky): the lyrics then keep their style's colour. The strongest source sets the hue; the others only blend in
/// when their hue is near it (teal ground and purple air would otherwise average to a blue that is not there).
pub fn mix(groups: &[(Group, f32)]) -> Option<u32> {
    let mut parts: Vec<(f32, f32)> = groups
        .iter()
        .filter_map(|(g, share)| {
            let (h, pull) = g.pull()?;
            // A group counts up to its share, sooner the more of it there is (lights and mobs) and the more colourful;
            // pale tints (a birch forest, sand) barely count.
            Some((h, share * pull.powf(1.5) * (g.total() / (g.total() + 1.0))))
        })
        .collect();
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let &(lead, strength) = parts.first()?;
    if strength < 0.12 {
        return None;
    }
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for &(h, amount) in &parts {
        let apart = ((h - lead + 0.5).rem_euclid(1.0) - 0.5).abs();
        if apart <= 1.0 / 6.0 {
            let a = h * std::f32::consts::TAU;
            x += a.cos() * amount;
            y += a.sin() * amount;
        }
    }
    let hue = y.atan2(x) / std::f32::consts::TAU;
    // Readable on any background, glowing: always bright, never washed out or neon-raw.
    let sat = (0.45 + 0.4 * (strength / 1.5).min(1.0)).clamp(0.45, 0.85);
    Some(crate::logic::style::hsv(hue, sat, 1.0))
}

/// Ease the shown colour toward the target over about `tau_s` seconds (one step of `dt_s`).
pub fn ease(from: u32, to: u32, dt_s: f32, tau_s: f32) -> u32 {
    let k = 1.0 - (-dt_s / tau_s.max(1e-3)).exp();
    crate::logic::style::lerp(from, to, k.clamp(0.0, 1.0))
}

/// A three-colour palette around one colour, for the styles that flow through colours.
pub fn palette(c: u32) -> [u32; 3] {
    let (h, s, v) = to_hsv(c);
    let hsv = crate::logic::style::hsv;
    [c, hsv(h + 0.05, (s * 0.8).max(0.35), v), hsv(h - 0.05, (s * 1.1).min(0.95), v)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hue_of(c: u32) -> f32 {
        to_hsv(c).0 * 360.0
    }

    fn group(cs: &[(u32, f32)]) -> Group {
        let mut g = Group::default();
        for &(c, w) in cs {
            g.add(c, w);
        }
        g
    }

    #[test]
    fn by_a_fire_it_is_fiery() {
        let ground = group(&[(0xF7E9A3, 30.0)]); // sand
        let lights = group(&[(light_colour("minecraft:campfire").unwrap(), 3.0)]);
        let c = mix(&[(ground, GROUND_SHARE), (lights, LIGHT_SHARE)]).unwrap();
        let h = hue_of(c);
        assert!((15.0..40.0).contains(&h), "{h}");
    }

    #[test]
    fn warped_forest_and_endermen_are_purple() {
        let air = group(&[(0x1A051A, 2.0)]); // warped forest fog, as the game adds it
        let mobs = group(&[(mob_colour("minecraft:enderman").unwrap(), 2.0)]);
        let ground = group(&[(0x167E86, 20.0), (0x5C1919, 5.0)]); // nylium, netherrack
        let c = mix(&[(ground, GROUND_SHARE), (mobs, MOB_SHARE), (air, AIR_SHARE)]).unwrap();
        let h = hue_of(c);
        assert!((240.0..320.0).contains(&h), "{h}");
    }

    #[test]
    fn zombies_and_grass_are_green() {
        let ground = group(&[(0x7FB238, 40.0), (0x976D4D, 5.0)]); // grass, dirt
        let mobs = group(&[(mob_colour("minecraft:zombie").unwrap(), 1.0)]);
        let c = mix(&[(ground, GROUND_SHARE), (mobs, MOB_SHARE)]).unwrap();
        let h = hue_of(c);
        assert!((80.0..140.0).contains(&h), "{h}");
    }

    #[test]
    fn grey_places_keep_the_style_colour() {
        let ground = group(&[(0x707070, 60.0), (0xFFFFFF, 20.0)]); // stone, snow
        // The Overworld's pale fog is not sampled at all (game side: only strongly coloured fog counts).
        assert_eq!(mix(&[(ground, GROUND_SHARE)]), None);
    }

    #[test]
    fn always_bright_and_readable() {
        for c in [0x1A051A, 0x330303, 0x167E86, 0x7FB238, 0xFF0000] {
            let g = group(&[(c, 10.0)]);
            if let Some(out) = mix(&[(g, LIGHT_SHARE)]) {
                let (_, s, v) = to_hsv(out);
                assert!(v > 0.99 && (0.44..0.86).contains(&s), "{c:06x} -> {out:06x}");
            }
        }
    }

    #[test]
    fn eases_toward_the_target() {
        let a = ease(0x000000, 0xFFFFFF, 0.05, 0.8);
        assert!(a > 0 && a < 0x202020, "{a:06x}");
        assert_eq!(ease(0x000000, 0xFFFFFF, 100.0, 0.8), 0xFFFFFF);
    }
}
