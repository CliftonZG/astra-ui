use super::*;

impl MetalRetainedBackend {
pub(crate) fn present_direct_to_swapchain(
    &mut self,
    is_full_backdrop: bool,
    physical_damage: &[(u32, u32, u32, u32)],
) {
    let clear = self.clear_mtl_color();
    self.vertex_ring.begin_frame();
    let device = self.backend.device();
    self.backdrop_scene.sync_if_dirty(device, &self.backdrop_cache);
    let cfg_size = self.drawable_size;

    let committed = objc::rc::autoreleasepool(|| {
        let drawable = self.surface.layer().next_drawable()?;
        let tex = drawable.texture();
        let draw_w = cfg_size.0.min(tex.width() as u32);
        let draw_h = cfg_size.1.min(tex.height() as u32);
        if draw_w == 0 || draw_h == 0 {
            return None;
        }
        let pass = RenderPassDescriptor::new();
        let att = pass.color_attachments().object_at(0).expect("att 0");
        att.set_texture(Some(tex));
        att.set_load_action(MTLLoadAction::Clear);
        att.set_store_action(MTLStoreAction::Store);
        att.set_clear_color(clear);

        let cmd = self.backend.command_queue().new_command_buffer();
        let enc = cmd.new_render_command_encoder(pass);
        Self::set_viewport(enc, draw_w, draw_h);
        self.backdrop_scene.encode_all(
            enc,
            &self.quads,
            &self.gradients,
            self.images.as_ref(),
            &self.text_pipe,
            &self.ripples,
            &self.atlas_tex,
            &self.textures,
            (draw_w, draw_h),
            1,
        );
        for batch in &self.overlay_plan.batches {
            Self::encode_single_batch(
                device,
                enc,
                &self.quads,
                &self.gradients,
                self.images.as_ref(),
                &self.text_pipe,
                &self.ripples,
                &self.atlas_tex,
                &self.textures,
                &mut self.vertex_ring,
                batch,
                (draw_w, draw_h),
                None,
                1,
            );
        }
        enc.end_encoding();
        cmd.present_drawable(drawable);
        cmd.commit();
        Some((cmd.to_owned(), draw_w, draw_h))
    });

    if let Some((cmd, draw_w, draw_h)) = committed {
        self.vertex_ring.track_command_buffer(&cmd);
        self.backdrop_scene.track_command_buffer(&cmd);
        let total_px = u64::from(draw_w) * u64::from(draw_h);
        self.frames_presented += 1;
        self.stats.total_pixels = total_px;
        if is_full_backdrop {
            self.stats.last_path = "metal_direct";
            self.stats.full_backdrop_renders += 1;
            self.stats.damage_pixels = total_px;
        } else {
            self.stats.last_path = "metal_direct_overlay";
            self.stats.backdrop_cache_hits += 1;
            self.stats.damage_pixels = physical_damage
                .iter()
                .map(|&(_, _, w, h)| u64::from(w) * u64::from(h))
                .sum();
        }
    }
}
}
