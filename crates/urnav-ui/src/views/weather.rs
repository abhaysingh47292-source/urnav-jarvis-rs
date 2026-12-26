//! Dedicated Weather tab powered by Open-Meteo (zero API key!) with 60fps
//! condition-driven particles clipped smoothly inside the frosted card.

use egui::{Align2, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};
use urnav_core::tools::weather::WeatherCondition;

use crate::state::IslandApp;
use crate::theme::{ThemeTokens, blend_rgb};
use crate::views::music::draw_smooth_radial_glow;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(14.0, 8.0));
    let w = &app.weather;

    ui.painter().rect_filled(inner, 16.0, t.card_bg);

    // Clipped atmospheric ambient glow + live flowing weather particles
    let clip_r = inner.shrink(1.0);
    let mut fx_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_r));
    fx_ui.set_clip_rect(clip_r);
    let aura_col = match w.condition {
        WeatherCondition::Clear => egui::Color32::from_rgb(255, 194, 96),
        WeatherCondition::Rain | WeatherCondition::Drizzle => t.blue,
        WeatherCondition::Thunderstorm => t.purple,
        WeatherCondition::Snow => egui::Color32::from_rgb(198, 224, 255),
        WeatherCondition::Cloudy | WeatherCondition::Fog => t.text_secondary,
    };
    draw_smooth_radial_glow(
        fx_ui.painter(),
        pos2(inner.left() + 128.0, inner.center().y - 16.0),
        118.0,
        t.card_bg,
        blend_rgb(aura_col, t.accent, 0.25),
        0.24,
    );
    app.weather_particles
        .render(fx_ui.painter(), clip_r, w.condition, t, app.elapsed);

    ui.painter().rect_stroke(inner, 16.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    // Top row: city pill + status + refresh button
    ui.painter().text(
        pos2(inner.left() + 20.0, inner.top() + 24.0),
        Align2::LEFT_CENTER,
        w.city.to_uppercase(),
        FontId::monospace(10.0),
        t.accent,
    );
    let ref_r = Rect::from_center_size(pos2(inner.right() - 26.0, inner.top() + 24.0), vec2(26.0, 26.0));
    let ref_resp = ui.interact(ref_r, ui.id().with("weather_refresh"), Sense::click());
    // Replace plain ring with crisp open-arc refresh icon matching the Clock tab
    let ref_col = if ref_resp.hovered() { t.accent } else { t.text_primary };
    ui.painter().circle_filled(
        ref_r.center(),
        12.0,
        if ref_resp.hovered() { t.card_bg_hover } else { t.control_bg },
    );
    crate::views::stats::draw_arc(ui.painter(), ref_r.center(), 5.2, -0.45, std::f32::consts::PI * 1.55, 1.5, ref_col);
    let tip = pos2(
        ref_r.center().x + 5.2 * (-0.45_f32).cos(),
        ref_r.center().y + 5.2 * (-0.45_f32).sin(),
    );
    ui.painter().circle_filled(tip, 1.5, ref_col);
    let refresh_clicked = ref_resp.clicked();

    // Main temperature + condition label
    ui.painter().text(
        pos2(inner.left() + 20.0, inner.top() + 86.0),
        Align2::LEFT_CENTER,
        format!("{:.0}°", w.temp_c),
        FontId::proportional(58.0),
        t.text_primary,
    );
    ui.painter().text(
        pos2(inner.left() + 148.0, inner.top() + 74.0),
        Align2::LEFT_CENTER,
        w.condition.label(),
        FontId::proportional(17.0),
        t.text_primary,
    );
    ui.painter().text(
        pos2(inner.left() + 148.0, inner.top() + 97.0),
        Align2::LEFT_CENTER,
        format!(
            "Feels {:.0}°C  ·  {}%  ·  {:.0} km/h",
            w.feels_like_c, w.humidity_pct, w.wind_kmh
        ),
        FontId::monospace(10.2),
        t.text_secondary,
    );

    if let Some(ref err) = app.weather_error {
        ui.painter().text(
            pos2(inner.right() - 48.0, inner.top() + 24.0),
            Align2::RIGHT_CENTER,
            err,
            FontId::monospace(9.0),
            t.yellow,
        );
    }

    // Bottom 4-hour mini forecast strip
    let strip_y = inner.bottom() - 78.0;
    let gap = 10.0;
    let card_w = ((inner.width() - 40.0 - gap * 3.0) / 4.0).max(80.0);
    for (i, h) in w.hourly.iter().take(4).enumerate() {
        let cr = Rect::from_min_size(
            pos2(inner.left() + 20.0 + i as f32 * (card_w + gap), strip_y),
            vec2(card_w, 58.0),
        );
        let fill = blend_rgb(t.card_bg, t.control_bg, 0.72);
        ui.painter().rect_filled(cr, 12.0, fill);
        ui.painter().rect_stroke(cr, 12.0, Stroke::new(0.7_f32, t.card_border), egui::StrokeKind::Inside);
        ui.painter().text(
            pos2(cr.center().x, cr.top() + 14.0),
            Align2::CENTER_CENTER,
            &h.hour_label,
            FontId::monospace(9.5),
            t.text_muted,
        );
        ui.painter().text(
            pos2(cr.center().x, cr.top() + 33.0),
            Align2::CENTER_CENTER,
            format!("{:.0}°", h.temp_c),
            FontId::proportional(16.0),
            t.text_primary,
        );
        ui.painter().text(
            pos2(cr.center().x, cr.bottom() - 10.0),
            Align2::CENTER_CENTER,
            h.condition.label(),
            FontId::proportional(8.8),
            t.accent,
        );
    }

    if refresh_clicked {
        app.fetch_weather_now();
    }
}
