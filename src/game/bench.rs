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
    let mesh = super::meshes::get("bench", || Text::literal("Bench"), WorldTextOptions::default);
    let ops = [PoseOp::Translate(2.0, 2.0), PoseOp::Scale(1.0, 1.0)];
    time("span", || crate::span("bench", || ()));
    time("d.fill", || d.fill([0.0, 0.0, 1.0, 1.0], 0x01000000));
    time("d.text_scaled", || d.text_scaled("a", [0.0, 0.0], 1.0, 0x01FFFFFF, false));
    time("draw_gui empty", || {
        let _ = d.draw_gui(&mut |_c: &mut dyn GuiCanvas| Ok(()));
    });
    time("gui+1 fill", || {
        let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.fill([0.0, 0.0, 1.0, 1.0], 0x01000000));
    });
    time("gui+20 fill", || {
        let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
            for _ in 0..20 {
                c.fill([0.0, 0.0, 1.0, 1.0], 0x01000000)?;
            }
            Ok(())
        });
    });
    time("20 d.fill", || {
        for _ in 0..20 {
            d.fill([0.0, 0.0, 1.0, 1.0], 0x01000000);
        }
    });
    time("gui+18 tri", || {
        let v = |x: f32, y: f32| GuiVertex { pos: [x, y], argb: 0x01000000 };
        let tris: Vec<[GuiVertex; 3]> = (0..18).map(|_| [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0)]).collect();
        let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.triangles(&tris));
    });
    time("gui+120 tri", || {
        let v = |x: f32, y: f32| GuiVertex { pos: [x, y], argb: 0x01000000 };
        let tris: Vec<[GuiVertex; 3]> = (0..120).map(|_| [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0)]).collect();
        let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.triangles(&tris));
    });
    time("gui+scope", || {
        let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |_c: &mut dyn GuiCanvas| Ok(())));
    });
    time("with_scissor", || {
        let _ = d.with_scissor([0.0, 0.0, 10.0, 10.0], &mut |_d: &mut dyn DrawContext| {});
    });
    if let Some(m) = mesh {
        time("gui+scope+mesh", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(m, 0x01FFFFFF)));
        });
        time("gui+20 scope+mesh", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..20 {
                    c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(m, 0x01FFFFFF))?;
                }
                Ok(())
            });
        });
        time("gui+20 mesh (no scope)", || {
            let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| {
                for _ in 0..20 {
                    c.draw_text_mesh(m, 0x01FFFFFF)?;
                }
                Ok(())
            });
        });
        time("20x(gui+scope+mesh)", || {
            for _ in 0..20 {
                let _ = d.draw_gui(&mut |c: &mut dyn GuiCanvas| c.scope(&ops, None, &mut |c: &mut dyn GuiCanvas| c.draw_text_mesh(m, 0x01FFFFFF)));
            }
        });
    }
    // Printed with the perf line, every ~1000 samples of "span".
    let mut a = ACC.lock().unwrap_or_else(|e| e.into_inner());
    if a.first().is_some_and(|e| e.2 >= 4000) {
        let parts: Vec<String> = a.iter().map(|(n, ns, k)| format!("{n} {:.2}us", *ns as f64 / *k as f64 / 1000.0)).collect();
        crate::perf_line(format!("sunnylyrics bench (per call): {}", parts.join(", ")));
        a.clear();
    }
}
