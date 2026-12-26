//! 60fps condition-driven weather particle engine clipped strictly inside the Weather card.
//! Simulation pauses automatically whenever the Weather tab is hidden (0% idle CPU).

use egui::{Color32, Painter, Rect, Stroke, pos2, vec2};
use urnav_core::tools::weather::WeatherCondition;

use crate::theme::{ThemeTokens, blend_rgb};

#[derive(Debug, Clone, Copy)]
struct Particle {
    x: f32,     // normalized 0..1
    y: f32,     // normalized 0..1
    depth: f32, // 0.35..1.0 parallax weight
    phase: f32,
}

#[derive(Debug, Clone, Copy)]
struct Ripple {
    x: f32,
    age: f32,
    active: bool,
}

pub struct WeatherParticleSystem {
    particles: Vec<Particle>,
    ripples: Vec<Ripple>,
    flash: f32,
    next_flash: f32,
    seed: u32,
}

impl Default for WeatherParticleSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherParticleSystem {
    pub fn new() -> Self {
        let mut seed = 0x5A3E_91C7u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        let mut particles = Vec::with_capacity(64);
        for _ in 0..64 {
            particles.push(Particle {
                x: rand(),
                y: rand(),
                depth: 0.35 + rand() * 0.65,
                phase: rand() * std::f32::consts::TAU,
            });
        }
        let ripples = vec![Ripple { x: 0.5, age: 0.0, active: false }; 10];
        Self {
            particles,
            ripples,
            flash: 0.0,
            next_flash: 4.5,
            seed,
        }
    }

    fn next_rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn step(&mut self, dt: f32, condition: WeatherCondition) {
        let dt = dt.clamp(0.001, 0.05);
        for i in 0..self.particles.len() {
            let mut p = self.particles[i];
            match condition {
                WeatherCondition::Rain | WeatherCondition::Drizzle | WeatherCondition::Thunderstorm => {
                    let speed = match condition {
                        WeatherCondition::Drizzle => 0.72,
                        WeatherCondition::Thunderstorm => 1.85,
                        _ => 1.32,
                    };
                    p.y += dt * speed * p.depth;
                    p.x -= dt * speed * 0.19 * p.depth;
                    if p.y > 1.04 {
                        if matches!(condition, WeatherCondition::Rain | WeatherCondition::Thunderstorm)
                            && self.next_rand() < 0.25
                        {
                            self.spawn_ripple(p.x.clamp(0.05, 0.95));
                        }
                        p.y = -0.06;
                        p.x = self.next_rand() * 1.18;
                    }
                    if p.x < -0.08 {
                        p.x += 1.16;
                    }
                }
                WeatherCondition::Snow => {
                    p.y += dt * 0.17 * p.depth;
                    p.phase += dt * (1.2 + p.depth);
                    p.x += (p.phase.sin() * 0.025 + 0.015) * dt;
                    if p.y > 1.06 {
                        p.y = -0.04;
                        p.x = self.next_rand();
                    }
                    if p.x > 1.05 {
                        p.x -= 1.10;
                    }
                }
                WeatherCondition::Cloudy | WeatherCondition::Fog => {
                    let speed = if condition == WeatherCondition::Fog { 0.028 } else { 0.045 };
                    p.x += dt * speed * p.depth;
                    if p.x > 1.25 {
                        p.x = -0.25;
                        p.y = 0.08 + self.next_rand() * 0.82;
                    }
                }
                WeatherCondition::Clear => {
                    p.phase += dt * 0.9;
                    p.y -= dt * 0.032 * p.depth;
                    p.x += (p.phase.sin() * 0.012 + 0.008) * dt;
                    if p.y < -0.06 {
                        p.y = 1.06;
                        p.x = self.next_rand();
                    }
                    if p.x > 1.04 {
                        p.x -= 1.08;
                    }
                }
            }
            self.particles[i] = p;
        }

        for r in &mut self.ripples {
            if r.active {
                r.age += dt * 1.9;
                if r.age >= 1.0 {
                    r.active = false;
                }
            }
        }

        if condition == WeatherCondition::Thunderstorm {
            self.next_flash -= dt;
            if self.next_flash <= 0.0 {
                self.flash = 0.85;
                self.next_flash = 3.8 + self.next_rand() * 5.2;
            }
            self.flash = (self.flash - dt * 3.4).max(0.0);
        } else {
            self.flash = 0.0;
        }
    }

    fn spawn_ripple(&mut self, x: f32) {
        if let Some(slot) = self.ripples.iter_mut().find(|r| !r.active) {
            slot.x = x;
            slot.age = 0.0;
            slot.active = true;
        }
    }

    pub fn render(
        &self,
        painter: &Painter,
        rect: Rect,
        condition: WeatherCondition,
        t: &ThemeTokens,
        elapsed: f32,
    ) {
        let base_bg = t.card_bg;
        let w = rect.width();
        let h = rect.height();

        // Subtle lightning ambient tint on thunderstorm flashes (opaque-blended to avoid alpha artifacts)
        if self.flash > 0.02 {
            let f_col = blend_rgb(base_bg, Color32::from_rgb(200, 222, 255), self.flash * 0.24);
            painter.rect_filled(rect, 16.0, f_col);
        }

        match condition {
            WeatherCondition::Clear => {
                // Soft drifting diagonal warm sunbeams + golden dust motes
                let sun = Color32::from_rgb(255, 210, 128);
                for i in 0..3 {
                    let drift = (elapsed * 0.18 + i as f32 * 1.9).sin() * 24.0;
                    let x0 = rect.left() + w * (0.18 + i as f32 * 0.28) + drift;
                    let beam_col = blend_rgb(base_bg, sun, 0.09);
                    let pts = vec![
                        pos2(x0 - 24.0, rect.top()),
                        pos2(x0 + 28.0, rect.top()),
                        pos2(x0 + 96.0, rect.bottom()),
                        pos2(x0 + 36.0, rect.bottom()),
                    ];
                    painter.add(egui::Shape::convex_polygon(pts, beam_col, Stroke::NONE));
                }
                for p in self.particles.iter().take(34) {
                    let pos = pos2(rect.left() + p.x * w, rect.top() + p.y * h);
                    let pulse = 0.55 + 0.45 * p.phase.sin();
                    let col = blend_rgb(base_bg, sun, 0.28 + pulse * 0.36);
                    painter.circle_filled(pos, 1.2 + p.depth * 1.8, col);
                }
            }
            WeatherCondition::Rain | WeatherCondition::Drizzle | WeatherCondition::Thunderstorm => {
                let count = match condition {
                    WeatherCondition::Drizzle => 26,
                    WeatherCondition::Thunderstorm => 58,
                    _ => 42,
                };
                let drop_tint = blend_rgb(t.blue, Color32::from_rgb(210, 232, 255), 0.45);
                let len = match condition {
                    WeatherCondition::Drizzle => 10.0,
                    WeatherCondition::Thunderstorm => 22.0,
                    _ => 16.0,
                };
                for p in self.particles.iter().take(count) {
                    let start = pos2(rect.left() + p.x * w, rect.top() + p.y * h);
                    let end = start + vec2(-len * 0.24 * p.depth, len * p.depth);
                    let col = blend_rgb(base_bg, drop_tint, 0.24 + p.depth * 0.34);
                    painter.line_segment(
                        [start, end],
                        Stroke::new(0.85 + p.depth * 0.9, col),
                    );
                }
                for r in &self.ripples {
                    if !r.active {
                        continue;
                    }
                    let rx = rect.left() + r.x * w;
                    let ry = rect.bottom() - 7.0;
                    let col = blend_rgb(base_bg, drop_tint, (1.0 - r.age) * 0.65);
                    let span = 4.0 + r.age * 14.0;
                    painter.line_segment(
                        [pos2(rx - span, ry), pos2(rx + span, ry)],
                        Stroke::new(1.1 * (1.0 - r.age * 0.5), col),
                    );
                }
            }
            WeatherCondition::Snow => {
                let snow = Color32::from_rgb(232, 240, 255);
                for p in self.particles.iter().take(48) {
                    let pos = pos2(rect.left() + p.x * w, rect.top() + p.y * h);
                    let col = blend_rgb(base_bg, snow, 0.30 + p.depth * 0.58);
                    painter.circle_filled(pos, 1.3 + p.depth * 2.8, col);
                }
            }
            WeatherCondition::Cloudy | WeatherCondition::Fog => {
                let mist = blend_rgb(t.text_secondary, Color32::from_rgb(198, 212, 232), 0.4);
                let count = if condition == WeatherCondition::Fog { 14 } else { 9 };
                for p in self.particles.iter().take(count) {
                    let cx = rect.left() + p.x * w;
                    let cy = rect.top() + p.y * h;
                    let rw = 90.0 + p.depth * 96.0;
                    let rh = 20.0 + p.depth * 18.0;
                    let col = blend_rgb(base_bg, mist, 0.09 + p.depth * 0.08);
                    painter.rect_filled(Rect::from_center_size(pos2(cx, cy), vec2(rw, rh)), rh * 0.5, col);
                }
            }
        }
    }
}
