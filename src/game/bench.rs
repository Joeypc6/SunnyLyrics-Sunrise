//! `SUNNYLYRICS_BENCH` (a dev-only cost model, never set for players): times the host calls the HUD is built from, so
//! the 0.1 ms frame budget is spent where it buys the most. Printed with the perf lines as "sunnylyrics bench: ...".

use crate::sunrise::*;
use std::time::Instant;

const N: u32 = 40;
static ACC: std::sync::Mutex<Vec<(&'static str, u64, u64)>> = std::sync::Mutex::new(Vec::new());

fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SUNNYLYRICS_BENCH").is_some())
}

fn time(name: &'static str, mut f: impl FnMut()) {
    let t = Instant::now();
    for _ in 0..N {
        f();
    }
    let ns = t.elapsed().as_nanos() as u64;
    let mut a = ACC.lock().unwrap_or_else(|e| e.into_inner());
    match a.iter_mut().find(|e| e.0 == name) {
        Some(e) => {
            e.1 += ns;
            e.2 += u64::from(N);
        }
        None => a.push((name, ns, u64::from(N))),
    }
}

pub fn run(d: &mut dyn DrawContext) {
    if !on() {
        return;
    }
    let one = super::meshes::get("bench1", || Text::literal("a"), WorldTextOptions::default);
    let long = super::meshes::get("benchL", || Text::literal("Over the Morning Hills"), WorldTextOptions::default);
    let long_sh = super::meshes::get("benchS", || Text::literal("Over the Morning Hills"), || WorldTextOptions::default().with_shadow());
    let ops = [PoseOp::Translate(2.0, 2.0), PoseOp::Scale(1.0, 1.0)];
    time("span", || crate::span("bench", || ()));
    time("d.fill", || d.fill([0.0, 0.0, 1.0, 1.0], 0x01000000));
    time("d.text_scaled a", || d.text_scaled("a", [0.0, 0.0], 1.0, 0x01FFFFFF, false));
    time("d.text_scaled long", || d.text_scaled("Over the Morning Hills", [0.0, 0.0], 1.0, 0x01FFFFFF, false));
    time("gui+120 tri", || {
        let v = |x: f32, y: f32| GuiVertex { pos: [x, y], argb: 0x01000000 };
        let tris: Vec<[GuiVertex; 3]> = (0..120).map(|_| [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0)]).collect();
        let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.triangles(&tris));
    });
    if let (Some(m1), Some(ml), Some(ms)) = (one, long, long_sh) {
        let draw1 = |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(m1, 0x01FFFFFF));
        let drawl = |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(ml, 0x01FFFFFF));
        time("1 glyph: gui+scope+mesh", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| draw1(c));
        });
        time("1 glyph: 20 groups", || {
            for _ in 0..20 {
                let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| draw1(c));
            }
        });
        time("1 glyph: 1 group x5", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..5 {
                    draw1(c)?;
                }
                Ok(())
            });
        });
        time("1 glyph: 1 group x20", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..20 {
                    draw1(c)?;
                }
                Ok(())
            });
        });
        time("1 glyph: 1 group x50", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..50 {
                    draw1(c)?;
                }
                Ok(())
            });
        });
        time("1 glyph: 1 group x50 no scope", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..50 {
                    c.draw_text_mesh(m1, 0x01FFFFFF)?;
                }
                Ok(())
            });
        });
        time("long: gui+scope+mesh", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| drawl(c));
        });
        time("long: 3 groups", || {
            for _ in 0..3 {
                let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| drawl(c));
            }
        });
        time("long: 1 group x3", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..3 {
                    drawl(c)?;
                }
                Ok(())
            });
        });
        time("long: mesh only (no scope)", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(ml, 0x01FFFFFF));
        });
        time("long shadow mesh: gui+scope+mesh", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(ms, 0x01FFFFFF)));
        });
    }
    let mut a = ACC.lock().unwrap_or_else(|e| e.into_inner());
    if a.first().is_some_and(|e| e.2 >= 4000) {
        let parts: Vec<String> = a.iter().map(|(n, ns, k)| format!("{n} {:.2}us", *ns as f64 / *k as f64 / 1000.0)).collect();
        crate::perf_line(format!("sunnylyrics bench (per call): {}", parts.join(", ")));
        a.clear();
    }
}
