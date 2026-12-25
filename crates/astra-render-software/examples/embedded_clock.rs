//! Simulates a 320x240 RGB565 SPI industrial clock/thermostat driven by Astra UI's
//! retained `RenderTree` + `no_std` `astra-embedded` partial strip renderer.

use astra_embedded::{
    EmbeddedInputEvent, MemoryDisplayDriver, PixelFormat, RgbColor, StaticDrawBuffer,
};
use astra_render::{ColorRgba, DisplayList, DrawCommand, FramePlan, LayerId, Rect, RenderTree};
use astra_render_software::SoftwareDisplayBackend;

fn main() {
    let screen = Rect::new(0.0, 0.0, 320.0, 240.0);
    let clock_rect = Rect::new(20.0, 44.0, 96.0, 20.0);
    let setpoint_rect = Rect::new(20.0, 120.0, 120.0, 24.0);
    let bg = RgbColor::new(14, 18, 26);

    let mut display = MemoryDisplayDriver::new(320, 240, PixelFormat::Rgb565);
    let mut strip_buf: StaticDrawBuffer<4096> = StaticDrawBuffer::new();
    let mut tree = RenderTree::new();

    tree.insert_on_layer(1, LayerId::BACKDROP, screen, None);
    tree.insert_on_layer(2, LayerId::OVERLAY, clock_rect, None);
    tree.insert_on_layer(3, LayerId::OVERLAY, setpoint_rect, None);

    let mut time_str = "12:00:00";
    let mut setpoint_c: i32 = 22;

    let run_frame = |tree: &mut RenderTree,
                     display: &mut MemoryDisplayDriver,
                     buf: &mut StaticDrawBuffer<4096>,
                     time_str: &str,
                     setpoint_c: i32|
     -> (FramePlan, u64) {
        let (plan, _) = tree.plan_and_rebuild(screen, |id, rect| {
            let mut dl = DisplayList::new();
            match id {
                1 => {
                    dl.push(DrawCommand::StrokeRect {
                        rect: Rect::new(4.0, 4.0, 312.0, 232.0),
                        width: 1.0,
                        color: ColorRgba {
                            r: 0.24,
                            g: 0.53,
                            b: 0.97,
                            a: 1.0,
                        },
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (20.0, 20.0),
                        text: "ASTRA EMBEDDED PANEL".into(),
                        font_size: 7.0,
                        color: ColorRgba {
                            r: 0.55,
                            g: 0.65,
                            b: 0.80,
                            a: 1.0,
                        },
                    });
                }
                2 => {
                    dl.push(DrawCommand::TextRun {
                        origin: (rect.x, rect.y + 4.0),
                        text: time_str.into(),
                        font_size: 14.0,
                        color: ColorRgba {
                            r: 0.95,
                            g: 0.97,
                            b: 1.0,
                            a: 1.0,
                        },
                    });
                }
                3 => {
                    dl.push(DrawCommand::TextRun {
                        origin: (rect.x, rect.y + 4.0),
                        text: format!("SET: {setpoint_c}C"),
                        font_size: 14.0,
                        color: ColorRgba {
                            r: 0.25,
                            g: 0.85,
                            b: 0.52,
                            a: 1.0,
                        },
                    });
                }
                _ => {}
            }
            dl
        });

        let bytes = match &plan {
            FramePlan::NoOp => 0,
            FramePlan::OverlayPartial { damage_rects, .. } => {
                let ov = tree.compose_layer(LayerId::OVERLAY, screen);
                SoftwareDisplayBackend::flush_damage(display, buf, damage_rects, bg, &ov)
            }
            FramePlan::FullBackdrop { .. } => {
                let all = tree.compose(screen);
                SoftwareDisplayBackend::flush_region(display, buf, screen, bg, &all)
            }
        };
        (plan, bytes)
    };

    // Frame 1: Full initial render
    let (_, full_bytes) = run_frame(
        &mut tree,
        &mut display,
        &mut strip_buf,
        time_str,
        setpoint_c,
    );
    println!("Frame 1 (Full RGB565 SPI frame):  {full_bytes} bytes");

    // Frame 2: Clock tick (ONLY clock_rect damaged!)
    time_str = "12:00:01";
    tree.mark_paint_dirty(2);
    let (_, tick_bytes) = run_frame(
        &mut tree,
        &mut display,
        &mut strip_buf,
        time_str,
        setpoint_c,
    );
    let saved = 100.0 - (tick_bytes as f64 / full_bytes as f64) * 100.0;
    println!("Frame 2 (Clock tick partial SPI): {tick_bytes} bytes ({saved:.1}% bandwidth saved)");

    // Frame 3: Rotary encoder turn (ONLY setpoint_rect damaged!)
    let ev = EmbeddedInputEvent::EncoderRotated(2);
    if let EmbeddedInputEvent::EncoderRotated(delta) = ev {
        setpoint_c += delta;
        tree.mark_paint_dirty(3);
    }
    let (_, enc_bytes) = run_frame(
        &mut tree,
        &mut display,
        &mut strip_buf,
        time_str,
        setpoint_c,
    );
    let enc_saved = 100.0 - (enc_bytes as f64 / full_bytes as f64) * 100.0;
    println!(
        "Frame 3 (Encoder turn partial):   {enc_bytes} bytes ({enc_saved:.1}% bandwidth saved)"
    );
}
