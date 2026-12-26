//! Procedural crisp vector icon library — zero Unicode emojis, consistent stroke weight.

use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Stats,
    Timer,
    Clipboard,
    Tools,
    Mic,
    Camera,
    Settings,
    Spark,
    Play,
    Pause,
    SkipNext,
    SkipPrev,
    Volume,
    VolumeMute,
    Lock,
    Shield,
    Pin,
    Copy,
    Trash,
    Terminal,
    Palette,
    Notes,
    Folder,
    Send,
    Close,
    Check,
    Reset,
    Bell,
}

pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.38;
    let stroke = Stroke::new((rect.width() * 0.095).clamp(1.25, 2.0), color);

    match icon {
        Icon::Home => {
            let top = pos2(c.x, c.y - s);
            let l = pos2(c.x - s, c.y - s * 0.08);
            let r = pos2(c.x + s, c.y - s * 0.08);
            painter.line_segment([l, top], stroke);
            painter.line_segment([top, r], stroke);
            painter.line_segment([pos2(c.x - s * 0.72, c.y - s * 0.1), pos2(c.x - s * 0.72, c.y + s * 0.85)], stroke);
            painter.line_segment([pos2(c.x + s * 0.72, c.y - s * 0.1), pos2(c.x + s * 0.72, c.y + s * 0.85)], stroke);
            painter.line_segment([pos2(c.x - s * 0.72, c.y + s * 0.85), pos2(c.x + s * 0.72, c.y + s * 0.85)], stroke);
        }
        Icon::Stats => {
            for (i, h) in [0.45f32, 0.92, 0.65].iter().enumerate() {
                let x = c.x + (i as f32 - 1.0) * s * 0.72;
                painter.line_segment([pos2(x, c.y + s * 0.82), pos2(x, c.y + s * 0.82 - s * 1.65 * h)], Stroke::new(stroke.width * 1.15, color));
            }
        }
        Icon::Timer => {
            painter.circle_stroke(pos2(c.x, c.y + s * 0.12), s * 0.82, stroke);
            painter.line_segment([pos2(c.x - s * 0.28, c.y - s * 0.95), pos2(c.x + s * 0.28, c.y - s * 0.95)], stroke);
            painter.line_segment([pos2(c.x, c.y + s * 0.12), pos2(c.x + s * 0.36, c.y - s * 0.25)], stroke);
        }
        Icon::Clipboard => {
            let body = Rect::from_center_size(pos2(c.x, c.y + s * 0.12), vec2(s * 1.45, s * 1.65));
            painter.rect_stroke(body, 2.5, stroke, egui::StrokeKind::Inside);
            let clip = Rect::from_center_size(pos2(c.x, c.y - s * 0.72), vec2(s * 0.75, s * 0.36));
            painter.rect_filled(clip, 1.5, color);
        }
        Icon::Tools => {
            let off = s * 0.45;
            for (dx, dy) in [(-off, -off), (off, -off), (-off, off), (off, off)] {
                let b = Rect::from_center_size(pos2(c.x + dx, c.y + dy), vec2(s * 0.62, s * 0.62));
                painter.rect_stroke(b, 2.0, stroke, egui::StrokeKind::Inside);
            }
        }
        Icon::Mic => {
            let cap = Rect::from_center_size(pos2(c.x, c.y - s * 0.22), vec2(s * 0.78, s * 1.15));
            painter.rect_stroke(cap, s * 0.39, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x, c.y + s * 0.56), pos2(c.x, c.y + s * 0.95)], stroke);
            painter.line_segment([pos2(c.x - s * 0.38, c.y + s * 0.95), pos2(c.x + s * 0.38, c.y + s * 0.95)], stroke);
        }
        Icon::Camera => {
            let body = Rect::from_center_size(pos2(c.x, c.y + s * 0.1), vec2(s * 1.8, s * 1.25));
            painter.rect_stroke(body, 2.5, stroke, egui::StrokeKind::Inside);
            painter.circle_stroke(pos2(c.x, c.y + s * 0.1), s * 0.36, stroke);
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.46, stroke);
            for i in 0..8 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_4;
                let p0 = pos2(c.x + ang.cos() * s * 0.68, c.y + ang.sin() * s * 0.68);
                let p1 = pos2(c.x + ang.cos() * s * 0.98, c.y + ang.sin() * s * 0.98);
                painter.line_segment([p0, p1], stroke);
            }
        }
        Icon::Spark => {
            let pts = [
                pos2(c.x, c.y - s),
                pos2(c.x + s * 0.28, c.y - s * 0.28),
                pos2(c.x + s, c.y),
                pos2(c.x + s * 0.28, c.y + s * 0.28),
                pos2(c.x, c.y + s),
                pos2(c.x - s * 0.28, c.y + s * 0.28),
                pos2(c.x - s, c.y),
                pos2(c.x - s * 0.28, c.y - s * 0.28),
            ];
            painter.add(egui::Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
        }
        Icon::Play => {
            let pts = vec![
                pos2(c.x - s * 0.55, c.y - s * 0.78),
                pos2(c.x + s * 0.80, c.y),
                pos2(c.x - s * 0.55, c.y + s * 0.78),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Pause => {
            let bar_w = (s * 0.42).max(2.5);
            painter.rect_filled(Rect::from_center_size(pos2(c.x - s * 0.42, c.y), vec2(bar_w, s * 1.4)), 1.5, color);
            painter.rect_filled(Rect::from_center_size(pos2(c.x + s * 0.42, c.y), vec2(bar_w, s * 1.4)), 1.5, color);
        }
        Icon::SkipNext => {
            let pts = vec![
                pos2(c.x - s * 0.7, c.y - s * 0.65),
                pos2(c.x + s * 0.35, c.y),
                pos2(c.x - s * 0.7, c.y + s * 0.65),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment([pos2(c.x + s * 0.62, c.y - s * 0.62), pos2(c.x + s * 0.62, c.y + s * 0.62)], stroke);
        }
        Icon::SkipPrev => {
            let pts = vec![
                pos2(c.x + s * 0.7, c.y - s * 0.65),
                pos2(c.x - s * 0.35, c.y),
                pos2(c.x + s * 0.7, c.y + s * 0.65),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment([pos2(c.x - s * 0.62, c.y - s * 0.62), pos2(c.x - s * 0.62, c.y + s * 0.62)], stroke);
        }
        Icon::Volume | Icon::VolumeMute => {
            let box_pts = vec![
                pos2(c.x - s * 0.85, c.y - s * 0.32),
                pos2(c.x - s * 0.38, c.y - s * 0.32),
                pos2(c.x + s * 0.08, c.y - s * 0.72),
                pos2(c.x + s * 0.08, c.y + s * 0.72),
                pos2(c.x - s * 0.38, c.y + s * 0.32),
                pos2(c.x - s * 0.85, c.y + s * 0.32),
            ];
            painter.add(egui::Shape::convex_polygon(box_pts, color, Stroke::NONE));
            if icon == Icon::Volume {
                painter.line_segment([pos2(c.x + s * 0.42, c.y - s * 0.35), pos2(c.x + s * 0.42, c.y + s * 0.35)], stroke);
                painter.line_segment([pos2(c.x + s * 0.78, c.y - s * 0.58), pos2(c.x + s * 0.78, c.y + s * 0.58)], stroke);
            } else {
                painter.line_segment([pos2(c.x + s * 0.38, c.y - s * 0.34), pos2(c.x + s * 0.92, c.y + s * 0.34)], stroke);
                painter.line_segment([pos2(c.x + s * 0.92, c.y - s * 0.34), pos2(c.x + s * 0.38, c.y + s * 0.34)], stroke);
            }
        }
        Icon::Lock => {
            let body = Rect::from_center_size(pos2(c.x, c.y + s * 0.25), vec2(s * 1.4, s * 1.1));
            painter.rect_stroke(body, 2.5, stroke, egui::StrokeKind::Inside);
            painter.circle_stroke(pos2(c.x, c.y - s * 0.35), s * 0.42, stroke);
        }
        Icon::Shield => {
            let pts = [
                pos2(c.x, c.y - s),
                pos2(c.x + s * 0.82, c.y - s * 0.55),
                pos2(c.x + s * 0.65, c.y + s * 0.45),
                pos2(c.x, c.y + s),
                pos2(c.x - s * 0.65, c.y + s * 0.45),
                pos2(c.x - s * 0.82, c.y - s * 0.55),
            ];
            for w in 0..pts.len() {
                painter.line_segment([pts[w], pts[(w + 1) % pts.len()]], stroke);
            }
        }
        Icon::Pin => {
            painter.circle_stroke(pos2(c.x, c.y - s * 0.25), s * 0.45, stroke);
            painter.line_segment([pos2(c.x, c.y + s * 0.2), pos2(c.x, c.y + s * 0.95)], stroke);
        }
        Icon::Copy => {
            let back = Rect::from_center_size(pos2(c.x - s * 0.22, c.y - s * 0.22), vec2(s * 1.0, s * 1.1));
            let front = Rect::from_center_size(pos2(c.x + s * 0.22, c.y + s * 0.22), vec2(s * 1.0, s * 1.1));
            painter.rect_stroke(back, 2.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(front, 2.0, stroke, egui::StrokeKind::Inside);
        }
        Icon::Trash => {
            painter.line_segment([pos2(c.x - s * 0.78, c.y - s * 0.48), pos2(c.x + s * 0.78, c.y - s * 0.48)], stroke);
            let body = Rect::from_center_size(pos2(c.x, c.y + s * 0.24), vec2(s * 1.1, s * 1.2));
            painter.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Inside);
        }
        Icon::Terminal => {
            painter.line_segment([pos2(c.x - s * 0.75, c.y - s * 0.45), pos2(c.x - s * 0.22, c.y)], stroke);
            painter.line_segment([pos2(c.x - s * 0.22, c.y), pos2(c.x - s * 0.75, c.y + s * 0.45)], stroke);
            painter.line_segment([pos2(c.x + s * 0.05, c.y + s * 0.45), pos2(c.x + s * 0.78, c.y + s * 0.45)], stroke);
        }
        Icon::Palette => {
            painter.circle_stroke(c, s * 0.85, stroke);
            for (dx, dy) in [(-0.32, -0.22), (0.28, -0.28), (-0.2, 0.34)] {
                painter.circle_filled(pos2(c.x + dx * s, c.y + dy * s), (s * 0.16).max(1.5), color);
            }
        }
        Icon::Notes => {
            let b = Rect::from_center_size(c, vec2(s * 1.45, s * 1.7));
            painter.rect_stroke(b, 2.0, stroke, egui::StrokeKind::Inside);
            for dy in [-0.36, 0.0, 0.36] {
                painter.line_segment([pos2(c.x - s * 0.38, c.y + dy * s), pos2(c.x + s * 0.38, c.y + dy * s)], stroke);
            }
        }
        Icon::Folder => {
            let b = Rect::from_center_size(pos2(c.x, c.y + s * 0.15), vec2(s * 1.75, s * 1.15));
            painter.rect_stroke(b, 2.0, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x - s * 0.85, c.y - s * 0.45), pos2(c.x - s * 0.15, c.y - s * 0.45)], stroke);
        }
        Icon::Send => {
            painter.line_segment([pos2(c.x - s * 0.75, c.y), pos2(c.x + s * 0.78, c.y)], stroke);
            painter.line_segment([pos2(c.x + s * 0.18, c.y - s * 0.56), pos2(c.x + s * 0.78, c.y)], stroke);
            painter.line_segment([pos2(c.x + s * 0.18, c.y + s * 0.56), pos2(c.x + s * 0.78, c.y)], stroke);
        }
        Icon::Close => {
            painter.line_segment([pos2(c.x - s * 0.62, c.y - s * 0.62), pos2(c.x + s * 0.62, c.y + s * 0.62)], stroke);
            painter.line_segment([pos2(c.x + s * 0.62, c.y - s * 0.62), pos2(c.x - s * 0.62, c.y + s * 0.62)], stroke);
        }
        Icon::Check => {
            painter.line_segment([pos2(c.x - s * 0.72, c.y + s * 0.05), pos2(c.x - s * 0.18, c.y + s * 0.62)], stroke);
            painter.line_segment([pos2(c.x - s * 0.18, c.y + s * 0.62), pos2(c.x + s * 0.78, c.y - s * 0.56)], stroke);
        }
        Icon::Reset => {
            painter.circle_stroke(c, s * 0.68, stroke);
            painter.line_segment([pos2(c.x + s * 0.35, c.y - s * 0.75), pos2(c.x + s * 0.75, c.y - s * 0.35)], stroke);
        }
        Icon::Bell => {
            let pts = [
                Pos2::new(c.x, c.y - s * 0.85),
                Pos2::new(c.x + s * 0.65, c.y + s * 0.45),
                Pos2::new(c.x - s * 0.65, c.y + s * 0.45),
            ];
            painter.line_segment([pts[0], pts[1]], stroke);
            painter.line_segment([pts[1], pts[2]], stroke);
            painter.line_segment([pts[2], pts[0]], stroke);
            painter.circle_filled(pos2(c.x, c.y + s * 0.75), (s * 0.18).max(1.5), color);
        }
    }
}
