#![allow(dead_code)]

use egui::{Color32, Context, Pos2, Rect, Vec2};

/// Exact curves ported from https://github.com/guanmo-ai/ui-moments:
/// - `--ease`: cubic-bezier(0.16, 1, 0.3, 1)
/// - `--spring`: cubic-bezier(0.3, 1.45, 0.5, 1)
/// - `--press-ease`: cubic-bezier(0.2, 0.8, 0.2, 1)
/// - `--return-ease`: cubic-bezier(0.2, 0.9, 0.34, 1.16)
#[derive(Clone, Copy, Debug)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const EASE: Self = Self {
        x1: 0.16,
        y1: 1.0,
        x2: 0.30,
        y2: 1.0,
    };
    pub const SPRING: Self = Self {
        x1: 0.30,
        y1: 1.45,
        x2: 0.50,
        y2: 1.0,
    };
    pub const PRESS: Self = Self {
        x1: 0.20,
        y1: 0.80,
        x2: 0.20,
        y2: 1.0,
    };
    pub const RETURN: Self = Self {
        x1: 0.20,
        y1: 0.90,
        x2: 0.34,
        y2: 1.16,
    };
    /// Gentle macOS/iOS-style sheet slide curve: smooth takeoff with long cushioned settle.
    pub const SHEET: Self = Self {
        x1: 0.32,
        y1: 0.72,
        x2: 0.0,
        y2: 1.0,
    };

    #[inline]
    fn sample_curve(a: f32, b: f32, t: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    }

    #[inline]
    fn sample_derivative(a: f32, b: f32, t: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * a + 6.0 * u * t * (b - a) + 3.0 * t * t * (1.0 - b)
    }

    pub fn eval(&self, x: f32) -> f32 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let mut t = x;
        for _ in 0..6 {
            let err = Self::sample_curve(self.x1, self.x2, t) - x;
            if err.abs() < 1e-4 {
                return Self::sample_curve(self.y1, self.y2, t);
            }
            let d = Self::sample_derivative(self.x1, self.x2, t);
            if d.abs() < 1e-5 {
                break;
            }
            t = (t - err / d).clamp(0.0, 1.0);
        }
        let mut lo = 0.0_f32;
        let mut hi = 1.0_f32;
        t = x;
        for _ in 0..10 {
            let val = Self::sample_curve(self.x1, self.x2, t);
            if (val - x).abs() < 1e-4 {
                break;
            }
            if x > val {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        Self::sample_curve(self.y1, self.y2, t)
    }
}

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

/// Critically-damped smooth tracker (no overshoot) for scrolls, page fades, and glows.
#[derive(Clone, Copy, Debug)]
pub struct SmoothValue {
    pub value: f32,
    pub target: f32,
}

impl SmoothValue {
    pub fn new(v: f32) -> Self {
        Self {
            value: v,
            target: v,
        }
    }

    pub fn step(&mut self, dt: f32, speed: f32) -> bool {
        let diff = self.target - self.value;
        if diff.abs() < 0.0008 {
            self.value = self.target;
            return false;
        }
        let dt = dt.clamp(0.0005, 0.05);
        let alpha = 1.0 - (-speed * dt).exp();
        self.value += diff * alpha;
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

#[inline]
pub fn offset_rect(rect: Rect, delta: Vec2) -> Rect {
    Rect::from_min_size(rect.min + delta, rect.size())
}

#[inline]
pub fn lerp_pos(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    Pos2::new(lerp(a.x, b.x, t), lerp(a.y, b.y, t))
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

pub fn anim_smooth(ctx: &Context, id: egui::Id, target: f32, speed: f32) -> f32 {
    let dt = ctx.input(|i| i.unstable_dt).max(1.0 / 120.0);
    let mut s = ctx.data_mut(|d| {
        d.get_temp::<SmoothValue>(id)
            .unwrap_or_else(|| SmoothValue::new(target))
    });
    s.target = target;
    let active = s.step(dt, speed);
    ctx.data_mut(|d| d.insert_temp(id, s));
    if active {
        ctx.request_repaint();
    }
    s.value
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

    #[test]
    fn cubic_bezier_boundaries_match() {
        assert!((CubicBezier::EASE.eval(0.0) - 0.0).abs() < 1e-4);
        assert!((CubicBezier::EASE.eval(1.0) - 1.0).abs() < 1e-4);
        assert!((CubicBezier::SHEET.eval(0.0) - 0.0).abs() < 1e-4);
        assert!((CubicBezier::SHEET.eval(1.0) - 1.0).abs() < 1e-4);
        assert!(CubicBezier::SHEET.eval(0.15) < CubicBezier::EASE.eval(0.15));
        assert!(CubicBezier::SPRING.eval(0.45) > 1.0);
    }
}
