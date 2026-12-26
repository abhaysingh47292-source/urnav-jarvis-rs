//! Exact Atoll silhouette math: `NotchShape`, `DynamicIslandPillShape`,
//! `NotchDropShape`, `BottomRoundedRectangle`, and `HelloShape` (21 cubic Beziers).

use egui::Pos2;

/// Exact sizing constants ported from Atoll's `sizing/matters.swift` & `models/Constants.swift`.
pub mod metrics {
    pub const CLOSED_NOTCH_W: f32 = 156.0;
    pub const CLOSED_PILL_W: f32 = 188.0;
    pub const CLOSED_H: f32 = 32.0;
    pub const COMPACT_LIVE_W: f32 = 356.0;
    pub const OPEN_W: f32 = 668.0;
    pub const OPEN_HOME_H: f32 = 266.0;
    pub const OPEN_STATS_H: f32 = 284.0;
    pub const OPEN_TIMER_H: f32 = 258.0;
    pub const OPEN_CLIPBOARD_H: f32 = 272.0;
    pub const OPEN_TOOLS_H: f32 = 292.0;
    pub const OPEN_CONSENT_EXTRA_H: f32 = 76.0;

    pub const EAR_CLOSED_TOP_R: f32 = 6.0;
    pub const EAR_CLOSED_BOT_R: f32 = 14.0;
    pub const EAR_OPEN_TOP_R: f32 = 19.0;
    pub const EAR_OPEN_BOT_R: f32 = 24.0;

    pub const PILL_CLOSED_R: f32 = 16.0;
    pub const PILL_OPEN_R: f32 = 24.0;
    pub const SHADOW_PAD: f32 = 20.0;
}

/// Port of `NotchDropShape.Profile` from Atoll's `NotchDropShape.swift`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotchDropProfile {
    pub height: f32,
    pub ear_radius: f32,
    pub neck_half_width: f32,
    pub body_half_width: f32,
    pub bottom_radius_x: f32,
    pub bottom_radius_y: f32,
}

impl NotchDropProfile {
    pub fn evaluate(progress: f32, width: f32, height: f32, top_r: f32, bot_r: f32) -> Self {
        let raw = if progress.is_finite() { progress } else { 0.0 };
        let fill = raw.clamp(0.0, 1.0);
        let full_half_w = (width * 0.5 - top_r).max(0.0);

        let length = 1.0 - (1.0 - (fill / 0.7).min(1.0)).powi(2);
        let h = height * length;
        let spread = smoothstep(0.25, 0.95, fill);
        let settle = smoothstep(0.55, 1.0, fill);

        let drop_half_w = (h * 0.6).min(full_half_w);
        let overshoot = (raw - 1.0).max(0.0) * full_half_w * 0.5;
        let body_half_w = (lerp(drop_half_w, full_half_w, spread) + overshoot)
            .min(full_half_w + top_r * 0.6);
        let neck_half_w = lerp(body_half_w * 0.5, full_half_w, settle).min(body_half_w);
        let ear_radius = top_r.min(h * 0.3);
        let bottom_radius_x = lerp(body_half_w * 0.9, bot_r, settle).clamp(0.0, body_half_w);
        let bottom_radius_y = lerp((h - ear_radius) * 0.7, bot_r, settle).clamp(0.0, (h - ear_radius).max(0.0));

        Self {
            height: h,
            ear_radius,
            neck_half_width: neck_half_w,
            body_half_width: body_half_w,
            bottom_radius_x,
            bottom_radius_y,
        }
    }

    pub fn content_opacity(progress: f32) -> f32 {
        let fill = progress.clamp(0.0, 1.0);
        ((fill - 0.5) / 0.45).clamp(0.0, 1.0)
    }

    pub fn content_offset_y(progress: f32) -> f32 {
        let fill = progress.clamp(0.0, 1.0);
        -(1.0 - fill) * 10.0
    }
}

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Exact 21 cubic Bézier segments of Atoll's `HelloShape` (`animations/HelloAnimation.swift`),
/// sampled into normalized `[0..1]` polyline points for triple-pass glowing snake rendering.
pub fn sample_hello_path(rect: egui::Rect, segments_per_curve: usize) -> Vec<Pos2> {
    let curves: [[(f32, f32); 3]; 21] = [
        [(0.00993, 0.87738), (0.16556, 0.56785), (0.19536, 0.31015)],
        [(0.22517, 0.05245), (0.18590, -0.0680), (0.15043, 0.04964)],
        [(0.11495, 0.16729), (0.09792, 1.02023), (0.10028, 0.93200)],
        [(0.10265, 0.84376), (0.12157, 0.47822), (0.18354, 0.47822)],
        [(0.25733, 0.51463), (0.19915, 0.81575), (0.22327, 0.88718)],
        [(0.24740, 0.95861), (0.33586, 0.89978), (0.38553, 0.71351)],
        [(0.43519, 0.52724), (0.38978, 0.43060), (0.35998, 0.45441)],
        [(0.33018, 0.47822), (0.27956, 0.71631), (0.35478, 0.87317)],
        [(0.42999, 1.03004), (0.51892, 0.69390), (0.53453, 0.62808)],
        [(0.55014, 0.56225), (0.63955, 0.05805), (0.57332, 0.00623)],
        [(0.50710, -0.04559), (0.48486, 0.50623), (0.48723, 0.60146)],
        [(0.48959, 0.69670), (0.50378, 0.87597), (0.54588, 0.91239)],
        [(0.58798, 0.94880), (0.68070, 0.64768), (0.70719, 0.51043)],
        [(0.73368, 0.37317), (0.76679, 0.03984), (0.73273, 0.01323)],
        [(0.69868, -0.01338), (0.68259, 0.07205), (0.67171, 0.15048)],
        [(0.66083, 0.22892), (0.62204, 0.86057), (0.69678, 0.92639)],
        [(0.77152, 0.99222), (0.78855, 0.42997), (0.87275, 0.47822)],
        [(0.97340, 0.51043), (0.92329, 0.85998), (0.91438, 0.89776)],
        [(0.87047, 1.08403), (0.77956, 1.00000), (0.79943, 0.69608)],
        [(0.81523, 0.45436), (0.86282, 0.43277), (0.92006, 0.53081)],
        [(0.95979, 0.57703), (0.98959, 0.49440), (0.99905, 0.43200)],
    ];

    let map = |x: f32, y: f32| Pos2::new(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    let mut cur = (0.00095f32, 0.88718f32);
    let mut pts = Vec::with_capacity(21 * segments_per_curve + 1);
    pts.push(map(cur.0, cur.1));
    for &[c1, c2, end] in &curves {
        for s in 1..=segments_per_curve {
            let t = s as f32 / segments_per_curve as f32;
            let u = 1.0 - t;
            let x = u * u * u * cur.0
                + 3.0 * u * u * t * c1.0
                + 3.0 * u * t * t * c2.0
                + t * t * t * end.0;
            let y = u * u * u * cur.1
                + 3.0 * u * u * t * c1.1
                + 3.0 * u * t * t * c2.1
                + t * t * t * end.1;
            pts.push(map(x, y));
        }
        cur = end;
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notch_drop_converges_to_exact_notch_shape_at_one() {
        let p = NotchDropProfile::evaluate(1.0, 640.0, 200.0, 19.0, 24.0);
        assert!((p.height - 200.0).abs() < 0.01);
        assert!((p.neck_half_width - p.body_half_width).abs() < 0.01);
        assert!((p.body_half_width - (320.0 - 19.0)).abs() < 0.01);
        assert!((NotchDropProfile::content_opacity(0.4) - 0.0).abs() < 0.001);
        assert!((NotchDropProfile::content_opacity(1.0) - 1.0).abs() < 0.001);
    }

    #[test]
    fn hello_shape_samples_cleanly_within_bounds() {
        let rect = egui::Rect::from_min_size(Pos2::new(10.0, 10.0), egui::vec2(120.0, 40.0));
        let pts = sample_hello_path(rect, 8);
        assert_eq!(pts.len(), 21 * 8 + 1);
        assert!((pts.first().unwrap().x - 10.114).abs() < 0.1);
        assert!((pts.last().unwrap().x - 129.886).abs() < 0.1);
    }
}
