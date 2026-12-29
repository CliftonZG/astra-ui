//! Live Demo: 2D Particle Engine & Visual Effects Sandbox.
//!
//! Click anywhere on the canvas to trigger a Shockwave + Particle burst, drag to
//! paint a glowing Trail Ribbon, switch between presets (Confetti, Firework,
//! EmberFire, MagicAura, Snow), and step the simulation.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_particles_fx`

use astra::prelude::*;
use astra::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::Color;
use std::cell::RefCell;
use std::rc::Rc;

struct FxState {
    preset: ParticlePreset,
    system: ParticleSystem,
    waves: Vec<ShockwaveEffect>,
    trail: TrailRibbonEffect,
    shake: ScreenShake,
}

impl FxState {
    fn new(preset: ParticlePreset) -> Self {
        let mut system = preset.build(420.0, 220.0, 42);
        system.emit_burst(45);
        Self {
            preset,
            system,
            waves: Vec::new(),
            trail: TrailRibbonEffect::new(0.45, 5.0, Color::rgba(0.52, 0.86, 1.0, 0.95)),
            shake: ScreenShake::new(10.0),
        }
    }

    fn set_preset(&mut self, preset: ParticlePreset) {
        self.preset = preset;
        self.system = preset.build(420.0, 220.0, 99);
        self.system.emit_burst(50);
    }

    fn step_all(&mut self, dt: f32) {
        self.system.step(dt);
        for w in &mut self.waves {
            w.step(dt);
        }
        self.waves.retain(ShockwaveEffect::is_alive);
        self.trail.step(dt);
        let _ = self.shake.step(dt);
    }
}

fn main() {
    let fx = Rc::new(RefCell::new(FxState::new(ParticlePreset::Confetti)));
    let emit_rate = signal(45.0_f32);
    let show_glow = signal(true);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Particles & Visual Effects Sandbox")
        .size(920.0, 600.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let fx_draw = Rc::clone(&fx);
        let fx_in = Rc::clone(&fx);

        let stage = interactive_canvas_view(
            "particles_live_stage",
            860.0,
            460.0,
            move |rect, dl| {
                let st = fx_draw.borrow();
                let mut ctx = DrawCtx::new(rect, dl, None);
                ctx.clear(Color::rgba(0.06, 0.07, 0.11, 1.0), 12.0);
                if show_glow.get() {
                    paint_glow_halo(&mut ctx, st.system.config.x, st.system.config.y, 72.0, Color::rgba(0.38, 0.65, 1.0, 0.8));
                }
                st.trail.paint(&mut ctx);
                for w in &st.waves {
                    w.paint(&mut ctx);
                }
                st.system.paint(&mut ctx);
            },
            move |ev| {
                let mut st = fx_in.borrow_mut();
                match ev {
                    CanvasPointerEvent::Down { x, y, .. } => {
                        st.system.config.x = x;
                        st.system.config.y = y;
                        st.system.emit_burst(36);
                        st.waves.push(ShockwaveEffect {
                            x,
                            y,
                            start_radius: 6.0,
                            end_radius: 95.0,
                            age: 0.0,
                            duration: 0.55,
                            color: Color::rgba(0.45, 0.82, 1.0, 0.9),
                        });
                        st.shake.add_trauma(0.5);
                        st.step_all(0.032);
                        tick.update(|n| *n += 1);
                    }
                    CanvasPointerEvent::Drag { x, y, .. } => {
                        st.trail.push_point(x, y);
                        st.step_all(0.016);
                        tick.update(|n| *n += 1);
                    }
                    _ => {}
                }
            },
        );

        let preset_btn = |label: &'static str, preset: ParticlePreset| {
            let fx = Rc::clone(&fx);
            button(label).style(ButtonStyle::Secondary).on_click(move || {
                fx.borrow_mut().set_preset(preset);
                tick.update(|n| *n += 1);
            })
        };

        let controls = HStack::new(8.0)
            .push(preset_btn("Confetti", ParticlePreset::Confetti))
            .push(preset_btn("Firework", ParticlePreset::Firework))
            .push(preset_btn("Ember Fire", ParticlePreset::EmberFire))
            .push(preset_btn("Magic Aura", ParticlePreset::MagicAura))
            .push(preset_btn("Snow", ParticlePreset::Snow))
            .push(button("Step +50ms").style(ButtonStyle::Primary).on_click({
                let fx = Rc::clone(&fx);
                move || {
                    fx.borrow_mut().step_all(0.05);
                    tick.update(|n| *n += 1);
                }
            }));

        let rate = emit_rate.get();
        fx.borrow_mut().system.config.rate_per_sec = rate;
        let live_count = fx.borrow().system.particles.len();
        VStack::new(10.0)
            .push(controls)
            .push(
                HStack::new(14.0)
                    .push(switch_bind("Glow Halo", show_glow))
                    .push(txt!("Rate: {:.0}/s", rate).font_size(11.5).muted())
                    .push(slider_bind(emit_rate, 0.0, 150.0).width(160.0)),
            )
            .push(stage)
            .push(Text::new(format!("Active particles: {live_count} • Click canvas to burst, drag to paint ribbon")).font_size(12.0))
            .pad(16.0)
    });
}
