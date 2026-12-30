use super::*;

impl GalleryApp {
    pub(super) fn render(&mut self) {
        let t0 = Instant::now();
        self.fps.record_frame(t0);
        let (fps_min, fps_max, fps_avg, fps_med) = self.fps.summary();
        let (w, h) = self.size;
        let max_s = self.max_scroll();
        self.scroll = self.scroll.clamp(0.0, max_s);
        let Some(ref mut backend) = self.backend else {
            return;
        };

        let bg = ColorRgba {
            r: 0.075,
            g: 0.082,
            b: 0.102,
            a: 1.0,
        };
        let card_bg = ColorRgba {
            r: 0.125,
            g: 0.135,
            b: 0.165,
            a: 1.0,
        };
        let header_bg = ColorRgba {
            r: 0.10,
            g: 0.11,
            b: 0.135,
            a: 1.0,
        };
        let border = ColorRgba {
            r: 0.22,
            g: 0.24,
            b: 0.30,
            a: 1.0,
        };
        let text_hi = ColorRgba {
            r: 0.94,
            g: 0.95,
            b: 0.98,
            a: 1.0,
        };
        let text_lo = ColorRgba {
            r: 0.64,
            g: 0.68,
            b: 0.76,
            a: 1.0,
        };
        let accent = ColorRgba {
            r: 0.23,
            g: 0.51,
            b: 0.96,
            a: 1.0,
        };

        let content_clip = Rect::new(0.0, HEADER_H, w, (h - HEADER_H).max(1.0));
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, w, HEADER_H),
            color: header_bg,
        });
        dl.push(DrawCommand::Hairline {
            x0: 0.0,
            y0: HEADER_H - 0.5,
            x1: w,
            y1: HEADER_H - 0.5,
            color: border,
        });

        let mut visible_count = 0usize;
        let first_visible;
        dl.push(DrawCommand::PushClip { rect: content_clip });

        let vp_w = (w - PAD * 2.0).max(200.0);
        let vp_h = (h - HEADER_H - PAD * 2.0).max(200.0);
        match self.mode {
            LayoutMode::Grid => {
                let grid = GridTemplate::auto_fit(vp_w, 220.0, GAP, GAP, 178.0);
                let cols = grid.columns.max(1) as usize;
                let stride_y = grid.row_height + grid.row_gap;
                let start_row = ((self.scroll / stride_y).floor() as usize).saturating_sub(1);
                let end_row = ((self.scroll + vp_h) / stride_y).ceil() as usize + 1;
                let start_idx = (start_row * cols).min(TOTAL_ITEMS);
                let end_idx = ((end_row + 1) * cols).min(TOTAL_ITEMS);
                first_visible = start_idx;
                let container = LayoutRect {
                    x: PAD,
                    y: HEADER_H + PAD - self.scroll,
                    width: vp_w,
                    height: vp_h,
                };
                for idx in start_idx..end_idx {
                    let cell = grid.cell_rect(container, idx);
                    let card = Rect::new(cell.x, cell.y, cell.width, cell.height);
                    let thumb = Rect::new(
                        card.x,
                        card.y,
                        card.width,
                        (card.height - CARD_CAPTION_H).max(40.0),
                    );
                    if card.y + card.height < HEADER_H || card.y > h {
                        continue;
                    }
                    self.cache.ensure_uploaded(backend, idx as u64);
                    dl.push(DrawCommand::RoundedRect {
                        rect: card,
                        radius: 10.0,
                        color: card_bg,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: card,
                        radius: 10.0,
                        width: 1.0,
                        color: border,
                    });
                    dl.push(DrawCommand::RoundedImage {
                        rect: thumb,
                        radius: 10.0,
                        texture_id: idx as u64,
                        tint: ColorRgba {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        },
                    });
                    dl.push(DrawCommand::AlignedTextRun {
                        rect: Rect::new(
                            card.x + 10.0,
                            thumb.y + thumb.height,
                            card.width - 20.0,
                            CARD_CAPTION_H,
                        ),
                        text: format!("Item #{idx:04}  ({TEX_W}×{TEX_H})"),
                        font_size: 11.5,
                        style: TextWeightStyle::SansMedium,
                        align: TextAlign::Start,
                        color: text_lo,
                    });
                    visible_count += 1;
                }
            }
            LayoutMode::Row => {
                let card_w = 260.0;
                let card_h = (vp_h - 40.0).clamp(180.0, 260.0);
                let stride_x = card_w + GAP;
                let start_idx = ((self.scroll / stride_x).floor() as usize).saturating_sub(1);
                let end_idx =
                    (((self.scroll + vp_w) / stride_x).ceil() as usize + 2).min(TOTAL_ITEMS);
                first_visible = start_idx;
                let y = HEADER_H + (h - HEADER_H - card_h) * 0.5;
                for idx in start_idx..end_idx {
                    let x = PAD + idx as f32 * stride_x - self.scroll;
                    if x + card_w < 0.0 || x > w {
                        continue;
                    }
                    let card = Rect::new(x, y, card_w, card_h);
                    let thumb = Rect::new(
                        card.x,
                        card.y,
                        card.width,
                        (card.height - CARD_CAPTION_H).max(40.0),
                    );
                    self.cache.ensure_uploaded(backend, idx as u64);
                    dl.push(DrawCommand::RoundedRect {
                        rect: card,
                        radius: 10.0,
                        color: card_bg,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: card,
                        radius: 10.0,
                        width: 1.0,
                        color: border,
                    });
                    dl.push(DrawCommand::RoundedImage {
                        rect: thumb,
                        radius: 10.0,
                        texture_id: idx as u64,
                        tint: ColorRgba {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        },
                    });
                    dl.push(DrawCommand::AlignedTextRun {
                        rect: Rect::new(
                            card.x + 10.0,
                            thumb.y + thumb.height,
                            card.width - 20.0,
                            CARD_CAPTION_H,
                        ),
                        text: format!("Item #{idx:04}  ({TEX_W}×{TEX_H})"),
                        font_size: 11.5,
                        style: TextWeightStyle::SansMedium,
                        align: TextAlign::Start,
                        color: text_lo,
                    });
                    visible_count += 1;
                }
            }
        }
        dl.push(DrawCommand::PopClip);

        // Header HUD + GPU counters + layout toggle button
        let vram_mb = (self.cache.len() * TEX_BYTES) as f32 / (1024.0 * 1024.0);
        let st = &backend.stats;
        let full_renders = st.full_backdrop_renders;
        let dmg_hits = st.backdrop_cache_hits;
        let dmg_pct = if st.total_pixels > 0 {
            st.damage_pixels as f32 / st.total_pixels as f32 * 100.0
        } else {
            0.0
        };
        let rss_mb = self.res.rss_mb();
        let cpu_pct = self.res.cpu_pct();
        let hud = format!(
            "Vis {visible_count} (#{first_visible}) · LRU {}/{MAX_GPU_TEXTURES} ({vram_mb:.0}MB) · RSS {rss_mb:.0}MB CPU {cpu_pct:.0}% · Work {:.2}ms / Frame {:.1}ms · FPS avg {fps_avg:.0} med {fps_med:.0} min {fps_min:.0} max {fps_max:.0}",
            self.cache.len(),
            self.last_cpu_ms,
            self.last_frame_ms,
        );
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(PAD, 0.0, (w - 156.0).max(120.0), HEADER_H),
            text: hud,
            font_size: 11.0,
            style: TextWeightStyle::SansMedium,
            align: TextAlign::Start,
            color: text_hi,
        });
        let toggle_lbl = match self.mode {
            LayoutMode::Grid => "Switch to Row",
            LayoutMode::Row => "Switch to Grid",
        };
        self.toggle_rect = Rect::new(w - PAD - 128.0, 11.0, 128.0, 30.0);
        dl.push(DrawCommand::RoundedRect {
            rect: self.toggle_rect,
            radius: 7.0,
            color: accent,
        });
        dl.push(DrawCommand::AlignedTextRun {
            rect: self.toggle_rect,
            text: toggle_lbl.into(),
            font_size: 12.0,
            style: TextWeightStyle::SansMedium,
            align: TextAlign::Center,
            color: text_hi,
        });

        backend.set_clear_color(f64::from(bg.r), f64::from(bg.g), f64::from(bg.b), 1.0);
        backend.begin_frame();
        backend.begin_overlay();
        backend.submit_overlay_styled(&dl, w, h, FontStyle::Sans);
        self.last_cpu_ms = t0.elapsed().as_secs_f32() * 1000.0;
        backend.present();
        self.last_frame_ms = t0.elapsed().as_secs_f32() * 1000.0;

        if t0.duration_since(self.last_log) >= Duration::from_millis(500) {
            self.last_log = t0;
            let mode_s = match self.mode {
                LayoutMode::Grid => "grid",
                LayoutMode::Row => "row",
            };
            let line = format!(
                "mode={mode_s} first={first_visible} vis={visible_count} lru={} vram_mb={vram_mb:.1} rss_mb={rss_mb:.1} cpu_pct={cpu_pct:.1} work_ms={:.2} frame_ms={:.2} fps_avg={fps_avg:.1} fps_med={fps_med:.1} fps_min={fps_min:.1} fps_max={fps_max:.1} full={} dmg_hits={} dmg_pct={dmg_pct:.1}\n",
                self.cache.len(),
                self.last_cpu_ms,
                self.last_frame_ms,
                full_renders,
                dmg_hits,
            );
            print!("{line}");
            if let Some(ref mut f) = self.log_file {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
        }
    }
}
