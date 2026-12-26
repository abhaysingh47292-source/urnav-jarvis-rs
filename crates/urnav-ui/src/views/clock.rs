//! Living Nirvara editorial Clock tab:
//! - Exclusive serif font (`FontFamily::Name("nirvara_display")`) loaded solely for this page
//! - Split-weight typography: bold hours, refined minutes, animated vertical-slide seconds
//! - Animated day-progress arc framing the time (% of the 24-hour day elapsed)
//! - Breathing ambient aurora glow inside a seamless sanctuary card
//! - Rotating curated quotes with clickable refresh button + working Start 25m Focus

use chrono::{Datelike, Local, Timelike};
use egui::{Align2, FontFamily, FontId, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::fonts::NIRVARA_FONT_FAMILY;
use crate::icons::{self, Icon};
use crate::state::{HubTab, IslandApp, IslandShellState};
use crate::theme::{ThemeTokens, blend_rgb};
use crate::views::music::draw_smooth_radial_glow;
use crate::views::stats::draw_arc;

const DAILY_QUOTES: &[&str] = &[
    "Clarity grows in the space you protect from noise.",
    "Small steady craft outlasts hurried brilliance.",
    "Move calmly; let precision carry the speed.",
    "Attention is the rarest surface you own.",
    "Finish the quiet step first and the next reveals itself.",
    "Depth rewards a single unhurried hour.",
    "Build tools that lower the room's temperature.",
];

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(14.0, 8.0));
    let now = Local::now();

    let card_bg = t.card_bg;
    ui.painter().rect_filled(inner, 16.0, card_bg);

    // Subtle breathing dual-color aurora glow (Main + Accent wallpaper harmony) clipped inside card
    let breath = 0.5 + 0.5 * (app.elapsed * 0.85).sin();
    let drift = (app.elapsed * 0.42).sin() * 48.0;
    let clip_r = inner.shrink(1.0);
    let mut glow_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_r));
    glow_ui.set_clip_rect(clip_r);
    let pal = &app.wallpaper_watcher.palette;
    let main_aura = blend_rgb(
        egui::Color32::from_rgb(pal.main_rgb[0], pal.main_rgb[1], pal.main_rgb[2]),
        t.accent,
        0.38,
    );
    draw_smooth_radial_glow(
        glow_ui.painter(),
        pos2(inner.center().x - 90.0 + drift, inner.center().y - 6.0),
        (inner.height() * 0.46).max(96.0) + breath * 10.0,
        card_bg,
        main_aura,
        if t.is_light { 0.14 + breath * 0.05 } else { 0.28 + breath * 0.08 },
    );
    draw_smooth_radial_glow(
        glow_ui.painter(),
        pos2(inner.center().x + 92.0 - drift * 0.7, inner.center().y - 18.0),
        (inner.height() * 0.44).max(90.0) + (1.0 - breath) * 10.0,
        card_bg,
        t.accent,
        if t.is_light { 0.12 + (1.0 - breath) * 0.04 } else { 0.24 + (1.0 - breath) * 0.08 },
    );

    // Sleek sweeping day-progress arc gracefully crowning the eyebrow (zero text overlap)
    let secs_today = now.num_seconds_from_midnight() as f32 + now.nanosecond() as f32 * 1e-9;
    let day_frac = (secs_today / 86_400.0).clamp(0.0, 1.0);
    let arc_r = 340.0;
    let arc_center = pos2(inner.center().x, inner.top() + 352.0);
    let arc_start = -std::f32::consts::FRAC_PI_2 - 0.28;
    let arc_sweep_total = 0.56;
    draw_arc(ui.painter(), arc_center, arc_r, arc_start, arc_sweep_total, 2.2, t.card_border);
    draw_arc(
        ui.painter(),
        arc_center,
        arc_r,
        arc_start,
        arc_sweep_total * day_frac,
        3.0,
        t.accent,
    );
    let head_a = arc_start + arc_sweep_total * day_frac;
    ui.painter().circle_filled(
        pos2(arc_center.x + head_a.cos() * arc_r, arc_center.y + head_a.sin() * arc_r),
        3.2,
        t.accent,
    );

    ui.painter().rect_stroke(inner, 16.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let nirvara_font = |size: f32| FontId::new(size, FontFamily::Name(NIRVARA_FONT_FAMILY.into()));

    // Eyebrow: Weekday + live day progress %
    let eyebrow = format!(
        "{} · {:.0}% OF DAY",
        now.format("%A").to_string().to_uppercase(),
        day_frac * 100.0
    );
    ui.painter().text(
        pos2(inner.center().x, inner.top() + 36.0),
        Align2::CENTER_CENTER,
        eyebrow,
        FontId::monospace(9.4),
        t.text_muted,
    );

    // Split-weight editorial typography with smooth vertical digit-roll spring crossfade on HH/MM/SS
    let h_now = now.hour();
    let m_now = now.minute();
    let s_now = now.second();
    let hh = format!("{h_now:02}");
    let prev_hh = format!("{:02}", app.clock_prev_h);
    let mm = format!("{m_now:02}");
    let prev_mm = format!("{:02}", app.clock_prev_m);
    let ss = format!(":{s_now:02}");
    let prev_ss = format!(":{:02}", app.clock_prev_s);

    let hr_t = app.clock_roll_h.value.clamp(0.0, 1.0);
    let mn_t = app.clock_roll_m.value.clamp(0.0, 1.0);
    let sc_t = app.clock_roll_s.value.clamp(0.0, 1.0);
    let sec_tint = blend_rgb(t.text_muted, t.text_secondary, 0.35 + sc_t * 0.65);

    let hh_g = ui.painter().layout_no_wrap(hh.clone(), nirvara_font(64.0), t.text_primary);
    let sep_g = ui.painter().layout_no_wrap(":".to_string(), nirvara_font(50.0), t.accent);
    let mm_g = ui.painter().layout_no_wrap(mm.clone(), nirvara_font(56.0), blend_rgb(t.text_primary, t.text_secondary, 0.22));
    let ss_g = ui.painter().layout_no_wrap(ss.clone(), nirvara_font(20.0), sec_tint);

    let total_w = hh_g.size().x + sep_g.size().x + mm_g.size().x + 6.0 + ss_g.size().x + 8.0;
    let clock_y = inner.top() + 78.0;
    let mut x = inner.center().x - total_w * 0.5;
    draw_rolling_unit(ui, pos2(x, clock_y), hh_g.size(), &prev_hh, &hh, nirvara_font(64.0), t.text_primary, card_bg, hr_t);
    x += hh_g.size().x + 2.0;
    let pulse_sep = 0.55 + 0.45 * (now.nanosecond() as f32 * 1e-9 * std::f32::consts::TAU).cos();
    let sep_col = blend_rgb(card_bg, t.accent, 0.65 + pulse_sep * 0.35);
    ui.painter().galley(pos2(x, clock_y - sep_g.size().y * 0.54), sep_g.clone(), sep_col);
    x += sep_g.size().x + 2.0;
    let mm_col = blend_rgb(t.text_primary, t.text_secondary, 0.22);
    draw_rolling_unit(ui, pos2(x, clock_y + 1.0), mm_g.size(), &prev_mm, &mm, nirvara_font(56.0), mm_col, card_bg, mn_t);
    x += mm_g.size().x + 6.0;
    draw_rolling_unit(ui, pos2(x, clock_y + 10.0), ss_g.size(), &prev_ss, &ss, nirvara_font(20.0), sec_tint, card_bg, sc_t);

    // Full date
    let full_date = now.format("%B %e, %Y").to_string().replace("  ", " ");
    ui.painter().text(
        pos2(inner.center().x, clock_y + 42.0),
        Align2::CENTER_CENTER,
        full_date,
        nirvara_font(14.5),
        t.text_secondary,
    );

    let rule_y = clock_y + 60.0;
    ui.painter().line_segment(
        [pos2(inner.center().x - 54.0, rule_y), pos2(inner.center().x + 54.0, rule_y)],
        Stroke::new(0.75_f32, t.card_border_hover),
    );

    // Rotating curated quote + clickable refresh icon
    let q_idx = (now.ordinal() as usize + app.quote_index) % DAILY_QUOTES.len();
    let quote_txt = format!("\"{}\"", DAILY_QUOTES[q_idx]);
    let q_g = ui.painter().layout_no_wrap(quote_txt, nirvara_font(12.2), t.text_secondary);
    let qw = q_g.size().x;
    ui.painter().galley(pos2(inner.center().x - qw * 0.5 - 8.0, rule_y + 12.0), q_g, t.text_secondary);
    let ref_r = Rect::from_center_size(pos2(inner.center().x + qw * 0.5 + 8.0, rule_y + 20.0), vec2(20.0, 20.0));
    let ref_resp = ui.interact(ref_r, ui.id().with("clock_next_quote"), Sense::click());
    ui.painter().circle_filled(ref_r.center(), 9.0, if ref_resp.hovered() { t.card_bg_hover } else { t.control_bg });
    let ref_col = if ref_resp.hovered() { t.accent } else { t.text_secondary };
    draw_arc(ui.painter(), ref_r.center(), 4.5, -0.4, std::f32::consts::PI * 1.55, 1.4, ref_col);
    let tip = pos2(ref_r.center().x + 4.5 * (-0.4_f32).cos(), ref_r.center().y + 4.5 * (-0.4_f32).sin());
    ui.painter().circle_filled(tip, 1.4, ref_col);
    if ref_resp.clicked() {
        app.next_quote();
    }

    // One-click Timer / Focus + Start 25m Focus (starts timer AND pops to CompactLive!)
    let btn_y = inner.bottom() - 20.0;
    let open_r = Rect::from_center_size(pos2(inner.center().x - 68.0, btn_y), vec2(128.0, 28.0));
    let open_resp = ui.interact(open_r, ui.id().with("clock_open_timer"), Sense::click());
    ui.painter().rect_filled(open_r, 14.0, if open_resp.hovered() { t.card_bg_hover } else { t.control_bg });
    ui.painter().rect_stroke(open_r, 14.0, Stroke::new(0.8_f32, if open_resp.hovered() { t.accent } else { t.card_border }), egui::StrokeKind::Inside);
    icons::draw(ui.painter(), Rect::from_center_size(pos2(open_r.left() + 18.0, open_r.center().y), vec2(13.0, 13.0)), Icon::Timer, t.accent);
    ui.painter().text(pos2(open_r.center().x + 8.0, open_r.center().y), Align2::CENTER_CENTER, "Timer / Focus", FontId::proportional(11.0), t.text_primary);
    if open_resp.clicked() {
        app.select_tab(HubTab::Timer);
    }

    let focus_r = Rect::from_center_size(pos2(inner.center().x + 70.0, btn_y), vec2(124.0, 28.0));
    let focus_resp = ui.interact(focus_r, ui.id().with("clock_quick_focus"), Sense::click());
    ui.painter().rect_filled(focus_r, 14.0, if focus_resp.hovered() { t.accent_hover } else { t.accent });
    ui.painter().text(focus_r.center(), Align2::CENTER_CENTER, "Start 25m Focus", FontId::proportional(11.0), t.on_accent);
    if focus_resp.clicked() {
        app.timer.start_minutes("Focus", 25.0);
        app.live_activity_title = "Focus Session · 25m".into();
        app.push_action("Timer", "Started 25m Focus", true);
        app.set_shell_state(IslandShellState::CompactLive);
        app.show_toast("Focus 25m active in live pill", false);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rolling_unit(
    ui: &mut Ui,
    left_center: egui::Pos2,
    size: egui::Vec2,
    prev: &str,
    curr: &str,
    font: FontId,
    fg: egui::Color32,
    bg: egui::Color32,
    progress: f32,
) {
    let clip = Rect::from_min_size(
        pos2(left_center.x - 2.0, left_center.y - size.y * 0.56),
        vec2(size.x + 6.0, size.y * 1.12),
    );
    let mut c_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip));
    c_ui.set_clip_rect(clip);
    let slide = size.y * 0.62;
    if progress < 0.99 && prev != curr {
        let old_col = blend_rgb(bg, fg, (1.0 - progress).clamp(0.0, 1.0));
        let og = c_ui.painter().layout_no_wrap(prev.to_string(), font.clone(), old_col);
        c_ui.painter().galley(
            pos2(left_center.x, left_center.y - og.size().y * 0.5 - progress * slide),
            og,
            old_col,
        );
    }
    let new_col = if prev != curr { blend_rgb(bg, fg, progress.clamp(0.0, 1.0)) } else { fg };
    let ng = c_ui.painter().layout_no_wrap(curr.to_string(), font, new_col);
    c_ui.painter().galley(
        pos2(left_center.x, left_center.y - ng.size().y * 0.5 + (1.0 - progress) * slide),
        ng,
        new_col,
    );
}
