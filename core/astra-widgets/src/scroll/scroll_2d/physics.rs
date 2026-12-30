use super::*;

impl ScrollState2D {
    /// Computes horizontal overlay scrollbar thumb metrics.
    #[must_use]
    pub fn thumb_metrics_x(
        &self,
        viewport_w: f32,
        content_w: f32,
        track_len: f32,
        min_thumb: f32,
    ) -> ScrollThumbMetrics {
        let content_w = content_w.max(self.measured_content.0);
        compute_thumb(self.offset_x, viewport_w, content_w, track_len, min_thumb)
    }

    /// Computes vertical overlay scrollbar thumb metrics.
    #[must_use]
    pub fn thumb_metrics_y(
        &self,
        viewport_h: f32,
        content_h: f32,
        track_len: f32,
        min_thumb: f32,
    ) -> ScrollThumbMetrics {
        let content_h = content_h.max(self.measured_content.1);
        compute_thumb(self.offset_y, viewport_h, content_h, track_len, min_thumb)
    }

    /// Converts a pointer position along a scrollbar track into a clamped scroll offset.
    #[must_use]
    pub fn offset_from_thumb_drag(
        pointer_pos: f32,
        track_origin: f32,
        track_len: f32,
        thumb_len: f32,
        viewport_len: f32,
        content_len: f32,
    ) -> f32 {
        let max_scroll = (content_len - viewport_len).max(0.0);
        let usable = (track_len - thumb_len).max(0.0);
        if max_scroll <= 0.0 || usable <= 0.0 {
            return 0.0;
        }
        let thumb_pos = (pointer_pos - track_origin - thumb_len * 0.5).clamp(0.0, usable);
        (thumb_pos / usable) * max_scroll
    }

    /// Starts an inertial fling with velocity `(vx, vy)` in logical pixels per second.
    pub fn fling(&mut self, vx: f32, vy: f32) {
        self.velocity_x = if vx.is_finite() { vx } else { 0.0 };
        self.velocity_y = if vy.is_finite() { vy } else { 0.0 };
    }

    /// Advances inertial momentum and elastic spring-back by `dt_secs`.
    /// Returns `false` once settled (zero idle wakeups).
    ///
    /// If `self.effective_content(content)` is `(0.0, 0.0)`, delegates to [`Self::tick_bounce`]
    /// instead of silently clamping `offset_x`/`offset_y` to `0.0`. Call [`Self::tick_bounce`]
    /// directly when you manage your own content bounds.
    pub fn tick_momentum(
        &mut self,
        dt_secs: f32,
        viewport: (f32, f32),
        content: (f32, f32),
    ) -> bool {
        let effective = self.effective_content(content);
        if effective.0 <= 0.0 && effective.1 <= 0.0 {
            return self.tick_bounce(dt_secs);
        }
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return self.velocity_x.abs() > 1.0
                || self.velocity_y.abs() > 1.0
                || self.overscroll_x != 0.0
                || self.overscroll_y != 0.0;
        }
        let prev_x = self.offset_x;
        let prev_y = self.offset_y;
        let prev_ox = self.overscroll_x;
        let prev_oy = self.overscroll_y;
        self.scroll_by(
            self.velocity_x * dt_secs,
            self.velocity_y * dt_secs,
            viewport,
            content,
        );
        let x_hit_bound = (self.offset_x - prev_x).abs() <= f32::EPSILON
            && (self.overscroll_x - prev_ox).abs() <= f32::EPSILON;
        let y_hit_bound = (self.offset_y - prev_y).abs() <= f32::EPSILON
            && (self.overscroll_y - prev_oy).abs() <= f32::EPSILON;
        if x_hit_bound {
            self.velocity_x = 0.0;
        }
        if y_hit_bound {
            self.velocity_y = 0.0;
        }
        // Exponential drag; stronger damping while stretched past bounds so flings rebound gently.
        let vx_rate = if self.overscroll_x != 0.0 { -18.0 } else { -6.0 };
        let vy_rate = if self.overscroll_y != 0.0 { -18.0 } else { -6.0 };
        self.velocity_x *= (vx_rate * dt_secs).exp();
        self.velocity_y *= (vy_rate * dt_secs).exp();
        if self.velocity_x.abs() <= 4.0 {
            self.velocity_x = 0.0;
        }
        if self.velocity_y.abs() <= 4.0 {
            self.velocity_y = 0.0;
        }
        if self.physics == ScrollPhysics::Bouncing {
            // Critically-damped spring starts at v=0 (no frame-1 snap/jumpscare) and glides to 0.
            let dt = dt_secs.min(1.0 / 30.0);
            step_critical_spring(&mut self.overscroll_x, &mut self.overscroll_vx, dt);
            step_critical_spring(&mut self.overscroll_y, &mut self.overscroll_vy, dt);
        } else {
            self.overscroll_x = 0.0;
            self.overscroll_y = 0.0;
            self.overscroll_vx = 0.0;
            self.overscroll_vy = 0.0;
        }
        self.velocity_x != 0.0
            || self.velocity_y != 0.0
            || self.overscroll_x != 0.0
            || self.overscroll_y != 0.0
    }
}

/// Apple `UIScrollView` / `NSScrollView` rubber-band constant (WWDC 2018 *Designing Fluid Interfaces*).
const RUBBER_BAND_C: f32 = 0.55;
/// Tight desktop visual overscroll cap (px) so panes peek cleanly without floating away.
pub const MAX_RUBBER_BAND_PX: f32 = 32.0;

/// Maps an unbounded pull distance `raw` (in logical px) to a damped visual overscroll distance.
/// Closed-form so `10 × 10px` equals `1 × 100px`.
fn rubber_band(raw: f32, dimension: f32) -> f32 {
    let d = dimension.clamp(1.0, MAX_RUBBER_BAND_PX);
    let abs = raw.abs();
    let damped = (1.0 - (1.0 / ((abs * RUBBER_BAND_C / d) + 1.0))) * d;
    damped.copysign(raw)
}

/// Exact inverse of [`rubber_band`], recovering the unbounded pull distance from visual overscroll.
fn inverse_rubber_band(visual: f32, dimension: f32) -> f32 {
    let d = dimension.clamp(1.0, MAX_RUBBER_BAND_PX);
    let abs = visual.abs().min(d * 0.99);
    if abs <= f32::EPSILON {
        return 0.0;
    }
    let raw = (abs * d) / (RUBBER_BAND_C * (d - abs));
    raw.copysign(visual)
}

/// Advances an overdamped viscous spring toward `0.0` (`zeta = 2.4`) so overscroll oozes
/// smoothly back to rest without snapping or bouncing.
pub(super) fn step_critical_spring(pos: &mut f32, vel: &mut f32, dt: f32) {
    if *pos == 0.0 && *vel == 0.0 {
        return;
    }
    const OMEGA: f32 = 8.5;
    const ZETA: f32 = 2.4;
    let accel = -OMEGA * OMEGA * *pos - 2.0 * ZETA * OMEGA * *vel;
    *vel += accel * dt;
    *pos += *vel * dt;
    if pos.abs() < 0.2 && vel.abs() < 1.0 {
        *pos = 0.0;
        *vel = 0.0;
    }
}

/// Applies one axis of scroll delta using Apple's closed-form rubber-band equation.
pub(super) fn apply_bouncing_axis(
    offset: &mut f32,
    overscroll: &mut f32,
    mut delta: f32,
    max_scroll: f32,
    viewport_len: f32,
) {
    // Returning toward 0 from overscroll consumes overscroll 1:1 for crisp finger tracking.
    if *overscroll != 0.0 && delta.signum() != overscroll.signum() {
        let next = *overscroll + delta;
        if next.signum() == overscroll.signum() {
            *overscroll = next;
            return;
        }
        delta = next;
        *overscroll = 0.0;
    }

    let unclamped = *offset + delta;
    let clamped = unclamped.clamp(0.0, max_scroll);
    *offset = clamped;

    let excess = unclamped - clamped;
    if excess != 0.0 {
        let extent = viewport_len.max(1.0);
        let raw_next = inverse_rubber_band(*overscroll, extent) + excess;
        *overscroll = rubber_band(raw_next, extent);
    }
}

fn compute_thumb(
    offset: f32,
    viewport_len: f32,
    content_len: f32,
    track_len: f32,
    min_thumb: f32,
) -> ScrollThumbMetrics {
    if content_len <= viewport_len || viewport_len <= 0.0 || track_len <= 0.0 {
        return ScrollThumbMetrics {
            offset: 0.0,
            length: 0.0,
            visible: false,
        };
    }
    let length =
        (viewport_len / content_len * track_len).clamp(min_thumb.min(track_len), track_len);
    let progress = (offset / (content_len - viewport_len)).clamp(0.0, 1.0);
    ScrollThumbMetrics {
        offset: progress * (track_len - length),
        length,
        visible: true,
    }
}
