//! Atoll `NotchTimerView`: interactive `RulerTimerPicker` (`0..90 min`),
//! animated `110×110` timer ring, presets (`Focus 25m`, `Break 5m`, `Deep Work 45m`),
//! and tactile circular control buttons.

use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::state::{IslandApp, TimerState};
use crate::theme::ThemeTokens;
use crate::views::stats::draw_arc;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(16.0, 10.0));
    let gap = 16.0;
    let left_w = inner.width() * 0.60;
    let left_rect = Rect::from_min_size(inner.min, vec2(left_w, inner.height()));
    let right_rect = Rect::from_min_size(
        pos2(left_rect.right() + gap, inner.top()),
        vec2(inner.width() - left_w - gap, inner.height()),
    );

    // Left panel: Animated Ring OR RulerTimerPicker
    ui.painter().rect_filled(left_rect, 14.0, t.card_bg);
    ui.painter().rect_stroke(left_rect, 14.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    if app.timer.running || app.timer.remaining_secs < app.timer.total_secs - 0.5 {
        // Active countdown ring (110×110, stroke 8px)
        let center = pos2(left_rect.left() + 82.0, left_rect.center().y);
        let track = Color32::from_rgba_unmultiplied(t.text_primary.r(), t.text_primary.g(), t.text_primary.b(), 28);
        draw_arc(ui.painter(), center, 50.0, 0.0, std::f32::consts::TAU, 8.0, track);
        let sweep = (1.0 - app.timer.progress()) * std::f32::consts::TAU;
        draw_arc(ui.painter(), center, 50.0, -std::f32::consts::FRAC_PI_2, sweep, 8.0, t.accent);
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            app.timer.formatted(),
            egui::FontId::monospace(24.0),
            t.text_primary,
        );

        let tx = center.x + 76.0;
        ui.painter().text(pos2(tx, left_rect.top() + 36.0), egui::Align2::LEFT_CENTER, &app.timer.active_name, egui::FontId::proportional(17.0), t.text_primary);
        let status = if app.timer.running { "Running" } else { "Paused" };
        let badge_rect = Rect::from_min_size(pos2(tx, left_rect.top() + 54.0), vec2(66.0, 20.0));
        ui.painter().rect_filled(badge_rect, 10.0, t.accent_soft);
        ui.painter().text(badge_rect.center(), egui::Align2::CENTER_CENTER, status, egui::FontId::proportional(10.5), t.accent);

        // Play/Pause + Reset 46x46 circles
        let btn_y = left_rect.bottom() - 46.0;
        let pp_rect = Rect::from_center_size(pos2(tx + 24.0, btn_y), vec2(44.0, 44.0));
        let pp_resp = ui.interact(pp_rect, ui.id().with("timer_pp"), Sense::click());
        ui.painter().circle_filled(pp_rect.center(), 22.0, if pp_resp.hovered() { t.accent_hover } else { t.accent });
        icons::draw(ui.painter(), pp_rect.shrink(11.0), if app.timer.running { Icon::Pause } else { Icon::Play }, t.on_accent);
        if pp_resp.clicked() {
            app.timer.running = !app.timer.running;
            app.timer.last_tick = std::time::Instant::now();
        }

        let rs_rect = Rect::from_center_size(pos2(tx + 80.0, btn_y), vec2(44.0, 44.0));
        let rs_resp = ui.interact(rs_rect, ui.id().with("timer_reset"), Sense::click());
        ui.painter().circle_filled(rs_rect.center(), 22.0, if rs_resp.hovered() { t.card_bg_hover } else { t.control_bg });
        icons::draw(ui.painter(), rs_rect.shrink(11.0), Icon::Reset, t.text_primary);
        if rs_resp.clicked() {
            app.timer.running = false;
            app.timer.remaining_secs = app.timer.total_secs;
        }
    } else {
        // Atoll RulerTimerPicker (0..90 min, interactive drag)
        ui.painter().text(
            pos2(left_rect.center().x, left_rect.top() + 30.0),
            egui::Align2::CENTER_CENTER,
            format!("{:02} min", app.timer.selected_minutes.round() as u32),
            egui::FontId::monospace(28.0),
            t.text_primary,
        );

        let ruler = Rect::from_min_size(pos2(left_rect.left() + 18.0, left_rect.top() + 56.0), vec2(left_rect.width() - 36.0, 56.0));
        let r_resp = ui.interact(ruler, ui.id().with("timer_ruler"), Sense::click_and_drag());
        if r_resp.dragged() {
            app.timer.selected_minutes = (app.timer.selected_minutes - r_resp.drag_delta().x * 0.14).clamp(1.0, 90.0);
        }

        let tick_spacing = 11.0;
        let center_x = ruler.center().x;
        let selected = app.timer.selected_minutes;
        for m in 0..=90 {
            let x = center_x + (m as f32 - selected) * tick_spacing;
            if x < ruler.left() + 4.0 || x > ruler.right() - 4.0 {
                continue;
            }
            let edge_fade = ((x - ruler.left()).min(ruler.right() - x) / 42.0).clamp(0.0, 1.0);
            let major = m % 5 == 0;
            let h = if major { 20.0 } else { 11.0 };
            let w = if major { 2.0 } else { 1.4 };
            let alpha = ((if major { 225.0 } else { 125.0 }) * edge_fade) as u8;
            let col = Color32::from_rgba_unmultiplied(t.text_primary.r(), t.text_primary.g(), t.text_primary.b(), alpha);
            ui.painter().rect_filled(Rect::from_center_size(pos2(x, ruler.top() + 26.0), vec2(w, h)), 1.0, col);
            if major && edge_fade > 0.35 {
                ui.painter().text(
                    pos2(x, ruler.top() + 8.0),
                    egui::Align2::CENTER_CENTER,
                    format!("{m}"),
                    egui::FontId::monospace(9.5),
                    Color32::from_rgba_unmultiplied(t.text_secondary.r(), t.text_secondary.g(), t.text_secondary.b(), (210.0 * edge_fade) as u8),
                );
            }
        }
        // Center indicator triangle
        let tri = vec![
            pos2(center_x, ruler.bottom() - 10.0),
            pos2(center_x - 5.5, ruler.bottom() - 1.0),
            pos2(center_x + 5.5, ruler.bottom() - 1.0),
        ];
        ui.painter().add(egui::Shape::convex_polygon(tri, t.accent, Stroke::NONE));

        // Start Timer pill
        let start_rect = Rect::from_center_size(pos2(left_rect.center().x, left_rect.bottom() - 28.0), vec2(124.0, 34.0));
        let sr = ui.interact(start_rect, ui.id().with("timer_start"), Sense::click());
        ui.painter().rect_filled(start_rect, 17.0, if sr.hovered() { t.start_green } else { t.accent_soft });
        ui.painter().rect_stroke(start_rect, 17.0, Stroke::new(1.2_f32, t.accent), egui::StrokeKind::Inside);
        ui.painter().text(
            start_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Start Timer",
            egui::FontId::proportional(12.5),
            if sr.hovered() { Color32::WHITE } else { t.accent },
        );
        if sr.clicked() {
            let mins = app.timer.selected_minutes;
            app.timer.start_minutes("Focus Session", mins);
        }
    }

    // Right column: Timer presets
    ui.painter().text(pos2(right_rect.left() + 4.0, right_rect.top() + 10.0), egui::Align2::LEFT_CENTER, "Presets", egui::FontId::proportional(12.0), t.text_secondary);
    for (i, preset) in TimerState::presets().iter().enumerate() {
        let pr = Rect::from_min_size(pos2(right_rect.left(), right_rect.top() + 26.0 + i as f32 * 52.0), vec2(right_rect.width(), 44.0));
        let resp = ui.interact(pr, ui.id().with(("timer_preset", i)), Sense::click());
        ui.painter().rect_filled(pr, 13.0, if resp.hovered() { t.card_bg_hover } else { t.card_bg });
        ui.painter().rect_stroke(pr, 13.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

        ui.painter().circle_filled(pos2(pr.left() + 22.0, pr.center().y), 11.0, Color32::from_rgb(
            (preset.color.r() as f32 * 0.22 + 18.0) as u8,
            (preset.color.g() as f32 * 0.22 + 20.0) as u8,
            (preset.color.b() as f32 * 0.22 + 26.0) as u8,
        ));
        ui.painter().circle_filled(pos2(pr.left() + 22.0, pr.center().y), 5.0, preset.color);

        ui.painter().text(pos2(pr.left() + 42.0, pr.center().y - 6.0), egui::Align2::LEFT_CENTER, preset.name, egui::FontId::proportional(12.5), t.text_primary);
        ui.painter().text(pos2(pr.left() + 42.0, pr.center().y + 9.0), egui::Align2::LEFT_CENTER, format!("{}:00", preset.minutes), egui::FontId::monospace(10.0), t.text_muted);

        if resp.clicked() {
            app.timer.start_minutes(preset.name, preset.minutes as f32);
        }
    }
}
