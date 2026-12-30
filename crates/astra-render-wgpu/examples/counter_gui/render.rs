use super::*;

impl AstraShowcaseApp {
    pub(super) fn rebuild_and_present(&mut self) {
        let Some(ref mut backend) = self.backend else {
            return;
        };

        let (w, h) = self.logical_size;
        let theme = if self.dark_mode.get() {
            ThemeTokens::dark()
        } else {
            ThemeTokens::light()
        };
        let is_dark = self.dark_mode.get();
        backend.set_clear_color(
            theme.background.r as f64,
            theme.background.g as f64,
            theme.background.b as f64,
            1.0,
        );

        let card_w = (w - 96.0).clamp(420.0, 820.0);
        let card_x = (w - card_w) * 0.5;
        let subtle = if is_dark {
            ColorRgba {
                r: 0.56,
                g: 0.62,
                b: 0.72,
                a: 1.0,
            }
        } else {
            ColorRgba {
                r: 0.36,
                g: 0.41,
                b: 0.48,
                a: 1.0,
            }
        };
        let border = if is_dark {
            ColorRgba {
                r: 0.24,
                g: 0.28,
                b: 0.35,
                a: 1.0,
            }
        } else {
            ColorRgba {
                r: 0.80,
                g: 0.83,
                b: 0.88,
                a: 1.0,
            }
        };
        let accent = Self::c(theme.accent);
        let surface = Self::c(theme.surface);
        let fg = Self::c(theme.foreground);
        let white = ColorRgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };

        // Button layout (used for both drawing and hit-testing)
        let row1_y = 336.0;
        let btn_h = 46.0;
        let gap = 14.0;
        let btn_w = (card_w - gap * 2.0) / 3.0;
        let inc_rect = Rect::new(card_x, row1_y, btn_w, btn_h);
        let dec_rect = Rect::new(card_x + btn_w + gap, row1_y, btn_w, btn_h);
        let rst_rect = Rect::new(card_x + (btn_w + gap) * 2.0, row1_y, btn_w, btn_h);

        let row2_y = 398.0;
        let half_w = (card_w - gap) * 0.5;
        let theme_rect = Rect::new(card_x, row2_y, half_w, 40.0);
        let dev_rect = Rect::new(card_x + half_w + gap, row2_y, half_w, 40.0);

        self.hit_boxes = vec![
            ButtonHitBox {
                id: HitButton::Increment,
                rect: inc_rect,
            },
            ButtonHitBox {
                id: HitButton::Decrement,
                rect: dec_rect,
            },
            ButtonHitBox {
                id: HitButton::Reset,
                rect: rst_rect,
            },
            ButtonHitBox {
                id: HitButton::ToggleTheme,
                rect: theme_rect,
            },
            ButtonHitBox {
                id: HitButton::ToggleDevTools,
                rect: dev_rect,
            },
        ];

        // Mark only changed retained render-tree nodes dirty
        if self.header_dirty {
            self.render_tree.mark_paint_dirty(1);
            self.header_dirty = false;
        }
        if self.counter_dirty {
            self.render_tree.mark_paint_dirty(2);
            self.counter_dirty = false;
        }
        if self.buttons_dirty {
            self.render_tree.mark_paint_dirty(3);
            self.buttons_dirty = false;
        }
        if self.devtools_dirty {
            self.render_tree.mark_paint_dirty(4);
            self.devtools_dirty = false;
        }

        let count_val = self.count.get();
        let doubled_val = self.doubled.get();
        let hovered = self.hovered;
        let show_dev = self.show_devtools.get();
        let prev_frame = self.devtools.last_frame().copied();
        let last_quads = backend.last_quad_count;

        let stats = self.render_tree.rebuild_dirty_only(|id, _| {
            let mut dl = DisplayList::new();
            match id {
                1 => {
                    // Header
                    dl.push(DrawCommand::RoundedRect {
                        rect: Rect::new(card_x, 38.0, 148.0, 26.0),
                        radius: 6.0,
                        color: ColorRgba {
                            r: accent.r,
                            g: accent.g,
                            b: accent.b,
                            a: 0.2,
                        },
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + 12.0, 44.0),
                        text: "WGPU + METAL LIVE".into(),
                        font_size: 13.0,
                        color: accent,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x, 76.0),
                        text: "ASTRA UI".into(),
                        font_size: 36.0,
                        color: fg,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x, 120.0),
                        text: "DECLARATIVE  REACTIVE  RETAINED-MODE  GPU-ACCELERATED".into(),
                        font_size: 13.0,
                        color: subtle,
                    });
                }
                2 => {
                    // Counter display card
                    let rect = Rect::new(card_x, 158.0, card_w, 154.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect,
                        radius: 14.0,
                        color: surface,
                    });
                    dl.push(DrawCommand::StrokeRect {
                        rect,
                        width: 1.5,
                        color: border,
                    });

                    let count_str = format!("{count_val}");
                    let cw = measure_text_width(&count_str, 58.0);
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + (card_w - cw) * 0.5, 182.0),
                        text: count_str,
                        font_size: 58.0,
                        color: fg,
                    });

                    let memo_str = format!("MEMO DOUBLED: {doubled_val}");
                    let mw = measure_text_width(&memo_str, 15.0);
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + (card_w - mw) * 0.5, 258.0),
                        text: memo_str,
                        font_size: 15.0,
                        color: accent,
                    });
                }
                3 => {
                    // Primary + Secondary buttons
                    let draw_btn = |dl: &mut DisplayList,
                                    r: Rect,
                                    label: &str,
                                    bg: ColorRgba,
                                    txt: ColorRgba,
                                    outline: Option<ColorRgba>| {
                        dl.push(DrawCommand::RoundedRect {
                            rect: r,
                            radius: 10.0,
                            color: bg,
                        });
                        if let Some(bc) = outline {
                            dl.push(DrawCommand::StrokeRect {
                                rect: r,
                                width: 1.0,
                                color: bc,
                            });
                        }
                        let tw = measure_text_width(label, 14.0);
                        dl.push(DrawCommand::TextRun {
                            origin: (r.x + (r.width - tw) * 0.5, r.y + (r.height - 14.0) * 0.5),
                            text: label.into(),
                            font_size: 14.0,
                            color: txt,
                        });
                    };

                    let inc_bg = if hovered == Some(HitButton::Increment) {
                        ColorRgba {
                            r: 0.24,
                            g: 0.56,
                            b: 0.98,
                            a: 1.0,
                        }
                    } else {
                        accent
                    };
                    let sec_bg = |id: HitButton| {
                        if hovered == Some(id) {
                            if is_dark {
                                ColorRgba {
                                    r: 0.20,
                                    g: 0.23,
                                    b: 0.29,
                                    a: 1.0,
                                }
                            } else {
                                ColorRgba {
                                    r: 0.91,
                                    g: 0.93,
                                    b: 0.96,
                                    a: 1.0,
                                }
                            }
                        } else {
                            surface
                        }
                    };

                    draw_btn(&mut dl, inc_rect, "+ INCREMENT", inc_bg, white, None);
                    draw_btn(
                        &mut dl,
                        dec_rect,
                        "- DECREMENT",
                        sec_bg(HitButton::Decrement),
                        fg,
                        Some(border),
                    );
                    draw_btn(
                        &mut dl,
                        rst_rect,
                        "RESET",
                        sec_bg(HitButton::Reset),
                        fg,
                        Some(border),
                    );

                    let theme_lbl = if is_dark {
                        "THEME: DARK  (T)"
                    } else {
                        "THEME: LIGHT  (T)"
                    };
                    let dev_lbl = if show_dev {
                        "DEVTOOLS: ON  (D)"
                    } else {
                        "DEVTOOLS: OFF  (D)"
                    };
                    draw_btn(
                        &mut dl,
                        theme_rect,
                        theme_lbl,
                        sec_bg(HitButton::ToggleTheme),
                        fg,
                        Some(border),
                    );
                    draw_btn(
                        &mut dl,
                        dev_rect,
                        dev_lbl,
                        sec_bg(HitButton::ToggleDevTools),
                        fg,
                        Some(border),
                    );
                }
                4 if show_dev => {
                    let rect = Rect::new(card_x, 464.0, card_w, 128.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect,
                        radius: 12.0,
                        color: surface,
                    });
                    dl.push(DrawCommand::StrokeRect {
                        rect,
                        width: 1.0,
                        color: border,
                    });

                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + 18.0, 480.0),
                        text: "ASTRA DEVTOOLS PROFILER".into(),
                        font_size: 13.0,
                        color: accent,
                    });
                    let f = prev_frame.map_or(1, |p| p.frame_index + 1);
                    let line1 = format!("FRAME: #{}   GPU QUADS: {}", f, last_quads);
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + 18.0, 512.0),
                        text: line1,
                        font_size: 13.0,
                        color: fg,
                    });
                    let (repainted, reused) =
                        prev_frame.map_or((4, 0), |p| (p.nodes_repainted, p.nodes_reused));
                    let line2 = format!(
                        "RETAINED PAINT:  {} REPAINTED  /  {} REUSED",
                        repainted, reused
                    );
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + 18.0, 538.0),
                        text: line2,
                        font_size: 13.0,
                        color: subtle,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (card_x + 18.0, 564.0),
                        text:
                            "KEYS: SPACE/+ INC   - DEC   R RESET   T THEME   D DEVTOOLS   ESC QUIT"
                                .into(),
                        font_size: 11.0,
                        color: subtle,
                    });
                }
                _ => {}
            }
            dl
        });

        self.frame_index += 1;
        let composed = self.render_tree.compose(Rect::new(0.0, 0.0, w, h));
        backend.begin_frame();
        backend.submit_display_list_logical(&composed, w, h);
        backend.present();

        self.devtools.record_frame(
            self.frame_index,
            stats.repainted,
            0,
            stats.repainted,
            stats.reused,
            backend.last_quad_count * std::mem::size_of::<astra_render_wgpu::Vertex>() * 6,
        );
    }
}
