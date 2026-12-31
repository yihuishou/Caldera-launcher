use egui::{Color32, Context, Rect};

/// Interruptible analytical damped spring from ui-moments `springValue`:
/// zeta/omega calibrated to decay = exp(-15 * t), omega_d = 13 rad/s.
#[derive(Clone, Copy, Debug)]
pub struct SpringState {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl SpringState {
    pub fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Advances spring analytically over `dt` seconds. Returns `true` if still settling.
    pub fn step(&mut self, dt: f32) -> bool {
        let distance = self.value - self.target;
        if distance.abs() < 0.0008 && self.velocity.abs() < 0.004 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt.clamp(0.0005, 0.05);
        const DAMPING: f32 = 15.0;
        const FREQ: f32 = 13.0;
        let decay = (-DAMPING * dt).exp();
        let cos = (FREQ * dt).cos();
        let sin = (FREQ * dt).sin();
        let k = (self.velocity + DAMPING * distance) / FREQ;
        self.value = self.target + decay * (distance * cos + k * sin);
        self.velocity = decay * (self.velocity * cos - (DAMPING * k + FREQ * distance) * sin);
        true
    }
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        lerp(a.r() as f32, b.r() as f32, t).round() as u8,
        lerp(a.g() as f32, b.g() as f32, t).round() as u8,
        lerp(a.b() as f32, b.b() as f32, t).round() as u8,
        lerp(a.a() as f32, b.a() as f32, t).round() as u8,
    )
}

#[inline]
pub fn scale_rect_about_center(rect: Rect, scale: f32) -> Rect {
    let half = rect.size() * (0.5 * scale);
    Rect::from_center_size(rect.center(), half * 2.0)
}

/// Lightweight per-widget spring/press animation stored cleanly in egui temp data.
pub fn anim_spring(ctx: &Context, id: egui::Id, target: f32) -> f32 {
    let dt = ctx.input(|i| i.unstable_dt).max(1.0 / 120.0);
    let mut spring = ctx.data_mut(|d| {
        d.get_temp::<SpringState>(id)
            .unwrap_or_else(|| SpringState::new(target))
    });
    spring.set_target(target);
    let active = spring.step(dt);
    ctx.data_mut(|d| d.insert_temp(id, spring));
    if active {
        ctx.request_repaint();
    }
    spring.value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_without_nan() {
        let mut s = SpringState::new(0.0);
        s.set_target(1.0);
        for _ in 0..120 {
            s.step(1.0 / 60.0);
        }
        assert!((s.value - 1.0).abs() < 0.01);
        assert!(s.value.is_finite());
    }
}
