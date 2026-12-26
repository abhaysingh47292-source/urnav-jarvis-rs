//! Atoll-faithful damped-spring & cubic-bezier animation engine (60-120fps, interruptible,
//! zero idle redraw when settled).
//!
//! Matches SwiftUI's `(response, dampingFraction)` parameterization verbatim:
//! - $\omega_0 = 2\pi / \text{response}$
//! - $k = \omega_0^2$, $c = 2 \zeta \omega_0$

use std::f32::consts::PI;

#[derive(Debug, Clone, Copy)]
pub struct SpringParams {
    pub response: f32,
    pub damping_fraction: f32,
}

impl SpringParams {
    pub const fn new(response: f32, damping_fraction: f32) -> Self {
        Self {
            response,
            damping_fraction,
        }
    }

    // Exact Atoll presets from `DESIGN_SYSTEM.md` §3
    pub const NOTCH_HOVER: Self = Self::new(0.28, 0.68);
    pub const NOTCH_OPEN: Self = Self::new(0.42, 1.00);
    pub const NOTCH_CLOSE: Self = Self::new(0.45, 1.00);
    pub const DROP_REVEAL: Self = Self::new(0.52, 0.80);
    pub const DROP_DISMISS: Self = Self::new(0.40, 0.95);
    pub const LIVE_ACTIVITY_IN: Self = Self::new(0.34, 0.88);
    pub const TAB_INDICATOR: Self = Self::new(0.32, 0.82);
    pub const BUTTON_BOUNCE: Self = Self::new(0.30, 0.30);
    pub const PARALLAX_IN: Self = Self::new(0.10, 0.50);
    pub const PARALLAX_OUT: Self = Self::new(0.35, 0.60);
    pub const NUDGE_OUT: Self = Self::new(0.20, 0.55);
    pub const NUDGE_BACK: Self = Self::new(0.28, 0.72);
    pub const WIGGLE_OUT: Self = Self::new(0.18, 0.50);
    pub const WIGGLE_BACK: Self = Self::new(0.32, 0.72);
    pub const HUD_CIRCULAR: Self = Self::new(0.35, 0.85);
    pub const HUD_ICON: Self = Self::new(0.30, 0.60);
    pub const HUD_VERTICAL: Self = Self::new(0.55, 0.85);
    pub const HUD_NUMERIC: Self = Self::new(0.35, 0.75);
    pub const VOLUME_DRAG: Self = Self::new(0.28, 0.80);
    pub const VOLUME_RELEASE: Self = Self::new(0.32, 0.80);
    pub const NOTES_PANEL: Self = Self::new(0.35, 0.80);
    pub const CONSENT_POP: Self = Self::new(0.38, 0.78);
}

/// Interruptible single-axis damped harmonic oscillator.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub params: SpringParams,
}

impl Spring {
    pub const fn new(initial: f32, params: SpringParams) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            params,
        }
    }

    /// Retargets smoothly while preserving instantaneous velocity (interruptible).
    pub fn set_target(&mut self, target: f32, params: SpringParams) {
        self.target = target;
        self.params = params;
    }

    /// Retargets keeping existing spring curve.
    pub fn to(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Advances using semi-implicit substeps (stable even on 60Hz spikes or stiff springs).
    pub fn step(&mut self, dt: f32, speed: f32, reduce_motion: bool) -> bool {
        if reduce_motion {
            let changed = (self.value - self.target).abs() > 0.001;
            self.snap(self.target);
            return changed;
        }
        if self.is_settled(0.01) {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let clamped_dt = (dt * speed.clamp(0.5, 2.0)).clamp(0.0, 0.05);
        let response = self.params.response.max(0.04);
        let omega = 2.0 * PI / response;
        let stiffness = omega * omega;
        let damping = 2.0 * self.params.damping_fraction.max(0.1) * omega;

        let substeps = 4;
        let h = clamped_dt / substeps as f32;
        for _ in 0..substeps {
            let displacement = self.value - self.target;
            let accel = -stiffness * displacement - damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        if self.is_settled(0.01) {
            self.value = self.target;
            self.velocity = 0.0;
            return true;
        }
        true
    }

    pub fn is_settled(&self, eps: f32) -> bool {
        (self.value - self.target).abs() <= eps && self.velocity.abs() <= eps * 2.5
    }
}

/// Exact cubic-bezier easing solver (Newton-Raphson) matching Atoll's `(0.16, 1.0, 0.3, 1.0)`.
#[derive(Debug, Clone, Copy)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const ATOLL_PILL_MORPH: Self = Self {
        x1: 0.16,
        y1: 1.0,
        x2: 0.30,
        y2: 1.0,
    };

    pub const EASE_IN_OUT: Self = Self {
        x1: 0.42,
        y1: 0.0,
        x2: 0.58,
        y2: 1.0,
    };

    pub fn sample(&self, progress: f32) -> f32 {
        let x = progress.clamp(0.0, 1.0);
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let mut t = x;
        for _ in 0..6 {
            let cx = Self::coord(t, self.x1, self.x2) - x;
            let dx = Self::deriv(t, self.x1, self.x2);
            if dx.abs() < 1e-5 {
                break;
            }
            t = (t - cx / dx).clamp(0.0, 1.0);
        }
        Self::coord(t, self.y1, self.y2)
    }

    fn coord(t: f32, p1: f32, p2: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    }

    fn deriv(t: f32, p1: f32, p2: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * p1 + 6.0 * u * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
    }
}

/// Complete animated geometry state of the Dynamic Island shell.
#[derive(Debug, Clone)]
pub struct IslandMotion {
    pub width: Spring,
    pub height: Spring,
    pub top_radius: Spring,
    pub bottom_radius: Spring,
    pub drop_progress: Spring,
    pub content_opacity: Spring,
    pub tab_indicator_x: Spring,
    pub tab_indicator_w: Spring,
    pub tab_content_offset_x: Spring,
    pub tab_content_opacity: Spring,
    pub feed_pop_y: Spring,
    pub ambient_r: Spring,
    pub ambient_g: Spring,
    pub ambient_b: Spring,
    pub hover_scale: Spring,
    pub consent_pop: Spring,
    pub osd_progress: Spring,
    pub osd_opacity: Spring,
    pub tilt_x: Spring,
    pub tilt_y: Spring,
    pub hello_progress: f32,
    pub hello_active: bool,
    pub pulse_phase: f32,
    pub spinner_angle: f32,
}

impl IslandMotion {
    pub fn new(width: f32, height: f32, top_r: f32, bot_r: f32) -> Self {
        Self {
            width: Spring::new(width, SpringParams::NOTCH_CLOSE),
            height: Spring::new(height, SpringParams::NOTCH_CLOSE),
            top_radius: Spring::new(top_r, SpringParams::NOTCH_CLOSE),
            bottom_radius: Spring::new(bot_r, SpringParams::NOTCH_CLOSE),
            drop_progress: Spring::new(1.0, SpringParams::DROP_REVEAL),
            content_opacity: Spring::new(0.0, SpringParams::LIVE_ACTIVITY_IN),
            tab_indicator_x: Spring::new(0.0, SpringParams::TAB_INDICATOR),
            tab_indicator_w: Spring::new(58.0, SpringParams::TAB_INDICATOR),
            tab_content_offset_x: Spring::new(0.0, SpringParams::TAB_INDICATOR),
            tab_content_opacity: Spring::new(1.0, SpringParams::LIVE_ACTIVITY_IN),
            feed_pop_y: Spring::new(0.0, SpringParams::CONSENT_POP),
            ambient_r: Spring::new(255.0, SpringParams::DROP_REVEAL),
            ambient_g: Spring::new(107.0, SpringParams::DROP_REVEAL),
            ambient_b: Spring::new(0.0, SpringParams::DROP_REVEAL),
            hover_scale: Spring::new(1.0, SpringParams::NOTCH_HOVER),
            consent_pop: Spring::new(0.0, SpringParams::CONSENT_POP),
            osd_progress: Spring::new(0.0, SpringParams::HUD_CIRCULAR),
            osd_opacity: Spring::new(0.0, SpringParams::LIVE_ACTIVITY_IN),
            tilt_x: Spring::new(0.0, SpringParams::PARALLAX_OUT),
            tilt_y: Spring::new(0.0, SpringParams::PARALLAX_OUT),
            hello_progress: 0.0,
            hello_active: false,
            pulse_phase: 0.0,
            spinner_angle: 0.0,
        }
    }

    pub fn trigger_hello(&mut self) {
        self.hello_progress = 0.0;
        self.hello_active = true;
    }

    pub fn step(&mut self, dt: f32, speed: f32, reduce_motion: bool, continuous_active: bool) -> bool {
        let mut animating = false;
        animating |= self.width.step(dt, speed, reduce_motion);
        animating |= self.height.step(dt, speed, reduce_motion);
        animating |= self.top_radius.step(dt, speed, reduce_motion);
        animating |= self.bottom_radius.step(dt, speed, reduce_motion);
        animating |= self.drop_progress.step(dt, speed, reduce_motion);
        animating |= self.content_opacity.step(dt, speed, reduce_motion);
        animating |= self.tab_indicator_x.step(dt, speed, reduce_motion);
        animating |= self.tab_indicator_w.step(dt, speed, reduce_motion);
        animating |= self.tab_content_offset_x.step(dt, speed, reduce_motion);
        animating |= self.tab_content_opacity.step(dt, speed, reduce_motion);
        animating |= self.feed_pop_y.step(dt, speed, reduce_motion);
        animating |= self.ambient_r.step(dt, speed, reduce_motion);
        animating |= self.ambient_g.step(dt, speed, reduce_motion);
        animating |= self.ambient_b.step(dt, speed, reduce_motion);
        animating |= self.hover_scale.step(dt, speed, reduce_motion);
        animating |= self.consent_pop.step(dt, speed, reduce_motion);
        animating |= self.osd_progress.step(dt, speed, reduce_motion);
        animating |= self.osd_opacity.step(dt, speed, reduce_motion);
        animating |= self.tilt_x.step(dt, speed, reduce_motion);
        animating |= self.tilt_y.step(dt, speed, reduce_motion);

        if self.hello_active {
            if reduce_motion {
                self.hello_active = false;
                self.hello_progress = 1.0;
            } else {
                self.hello_progress += dt * speed / 4.0;
                if self.hello_progress >= 1.0 {
                    self.hello_progress = 1.0;
                    self.hello_active = false;
                } else {
                    animating = true;
                }
            }
        }

        if continuous_active && !reduce_motion {
            self.pulse_phase = (self.pulse_phase + dt * PI / 0.8) % (2.0 * PI);
            self.spinner_angle = (self.spinner_angle + dt * 2.0 * PI) % (2.0 * PI);
            animating = true;
        }
        animating
    }

    /// Atoll `PulsingModifier`: scale 1.0..1.2, opacity 0.7..1.0 over 0.8s half-period.
    pub fn pulse_scale_alpha(&self) -> (f32, f32) {
        let wave = self.pulse_phase.sin() * 0.5 + 0.5;
        (1.0 + 0.2 * wave, 0.7 + 0.3 * wave)
    }
}

/// Port of Atoll's `MarqueeTextView` (`30 pt/s`, `20 pt` loop gap, `3.0 s` pause).
#[derive(Debug, Clone)]
pub struct MarqueeState {
    pub offset: f32,
    pause_timer: f32,
    pub speed_pts_per_sec: f32,
    pub loop_spacing: f32,
    pub pause_duration: f32,
}

impl Default for MarqueeState {
    fn default() -> Self {
        Self {
            offset: 0.0,
            pause_timer: 3.0,
            speed_pts_per_sec: 30.0,
            loop_spacing: 20.0,
            pause_duration: 3.0,
        }
    }
}

impl MarqueeState {
    pub fn step(&mut self, dt: f32, text_width: f32, container_width: f32, reduce_motion: bool) -> bool {
        if reduce_motion || text_width <= container_width + 2.0 {
            self.offset = 0.0;
            self.pause_timer = self.pause_duration;
            return false;
        }
        if self.pause_timer > 0.0 {
            self.pause_timer = (self.pause_timer - dt).max(0.0);
            return true;
        }
        let span = text_width + self.loop_spacing;
        self.offset += self.speed_pts_per_sec * dt;
        if self.offset >= span {
            self.offset = 0.0;
            self.pause_timer = self.pause_duration;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_smoothly_and_sleeps_when_settled() {
        let mut s = Spring::new(150.0, SpringParams::NOTCH_OPEN);
        s.to(640.0);
        let mut ticks = 0;
        while s.step(1.0 / 120.0, 1.0, false) {
            ticks += 1;
            assert!(ticks < 600, "spring failed to settle");
        }
        assert!((s.value - 640.0).abs() <= 0.02);
        assert!(!s.step(1.0 / 120.0, 1.0, false), "must sleep at idle");
    }

    #[test]
    fn spring_is_interruptible_preserving_velocity() {
        let mut s = Spring::new(0.0, SpringParams::NOTCH_OPEN);
        s.to(100.0);
        for _ in 0..8 {
            s.step(1.0 / 60.0, 1.0, false);
        }
        let vel_before = s.velocity;
        assert!(vel_before > 10.0);
        s.set_target(20.0, SpringParams::NOTCH_CLOSE);
        assert_eq!(s.velocity, vel_before, "retarget must preserve instantaneous velocity");
    }

    #[test]
    fn reduce_motion_snaps_immediately() {
        let mut s = Spring::new(0.0, SpringParams::NOTCH_OPEN);
        s.to(300.0);
        s.step(1.0 / 60.0, 1.0, true);
        assert_eq!(s.value, 300.0);
        assert_eq!(s.velocity, 0.0);
    }

    #[test]
    fn cubic_bezier_atoll_endpoints_and_fast_out() {
        let curve = CubicBezier::ATOLL_PILL_MORPH;
        assert_eq!(curve.sample(0.0), 0.0);
        assert_eq!(curve.sample(1.0), 1.0);
        assert!(curve.sample(0.25) > 0.65, "expected snappy exponential ease-out");
    }
}
