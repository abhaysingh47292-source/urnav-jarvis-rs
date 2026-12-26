//! Top-level Atoll Dynamic Island UI composer:
//! - Collapsed Idle Pill (breathing mark + pulsing privacy mic/cam dot + clock)
//! - Compact Live Activity (AudioSpectrum / Timer ring + MarqueeText + status)
//! - Expanded Hub (`DynamicIslandHeader` with spring-sliding active tab pill + views)
//! - Freefall Consent Capsule (`Allow once` / `Always` / `Deny` + countdown bar)
//! - Inline OSD HUD overlays (`CircularHUDView`, `VerticalHUDView`, `CustomOSDView`)
//! - Launch `HelloShape` triple-pass glowing snake animation

pub mod clipboard;
pub mod clock;
pub mod home;
pub mod music;
pub mod settings;
pub mod stats;
pub mod timer;
pub mod tools;
pub mod weather;

use chrono::Local;
use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::shapes::{NotchDropProfile, sample_hello_path};
use crate::state::{HubTab, IslandApp, IslandShellState, OsdKind};
use crate::theme::ThemeTokens;
use crate::views::stats::draw_arc;

pub fn render_island(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, panel_rect: Rect) {
    let click_id = ui.id().with("island_surface");
    let surf_resp = ui.interact(panel_rect, click_id, Sense::hover());
    // Use pointer containment on the active pill/panel rect so child widgets never steal hover state
    let pointer_inside = ui
        .ctx()
        .pointer_latest_pos()
        .is_some_and(|p| panel_rect.expand(4.0).contains(p));
    app.is_hovered = surf_resp.hovered() || pointer_inside;
    app.input_focused = ui.ctx().wants_keyboard_input();

    match app.shell {
        IslandShellState::Collapsed => render_collapsed(ui, app, t, panel_rect),
        IslandShellState::CompactLive => render_compact_live(ui, app, t, panel_rect),
        IslandShellState::Expanded => render_expanded(ui, app, t, panel_rect),
    }

    // Launch HelloAnimation glowing snake sweep across collapsed/expanding shell
    if app.motion.hello_active {
        let hello_rect = panel_rect.shrink2(vec2(30.0, 6.0));
        let pts = sample_hello_path(hello_rect, 6);
        let prog = app.motion.hello_progress.clamp(0.0, 1.0);
        let end_i = ((pts.len() - 1) as f32 * prog) as usize;
        let start_i = end_i.saturating_sub(pts.len() / 2);
        if end_i > start_i + 1 {
            let slice = &pts[start_i..=end_i];
            let glow_col = Color32::from_rgba_unmultiplied(t.accent.r(), t.accent.g(), t.accent.b(), 80);
            ui.painter().add(egui::Shape::line(slice.to_vec(), Stroke::new(7.0_f32, glow_col)));
            ui.painter().add(egui::Shape::line(slice.to_vec(), Stroke::new(3.0_f32, t.accent)));
        }
    }

    // Inline OSD overlay (appears gracefully over edge when triggered)
    if let Some(osd) = app.osd.clone() {
        render_osd(ui, app, t, panel_rect, &osd);
    }

    // Toast feedback pill (readable even beneath collapsed 156pt pill; never min > max)
    if let Some((toast, _)) = &app.toast {
        let max_w = 540.0_f32;
        let w = (toast.text.len() as f32 * 6.4 + 28.0).clamp(140.0, max_w);
        let tr = Rect::from_center_size(pos2(panel_rect.center().x, panel_rect.bottom() + 20.0), vec2(w, 26.0));
        let bg = if toast.is_error { t.red } else { t.control_bg };
        let fg = if toast.is_error { Color32::WHITE } else { t.text_primary };
        ui.painter().rect_filled(tr, 13.0, bg);
        ui.painter().rect_stroke(tr, 13.0, Stroke::new(0.75_f32, t.card_border_hover), egui::StrokeKind::Inside);
        ui.painter().text(tr.center(), egui::Align2::CENTER_CENTER, &toast.text, egui::FontId::proportional(11.0), fg);
    }
}

fn render_collapsed(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let r = ui.interact(rect, ui.id().with("collapsed_click"), Sense::click());
    if r.clicked() {
        app.set_shell_state(IslandShellState::Expanded);
        app.request_focus_input = true;
    }

    let (pulse_scale, pulse_alpha) = app.motion.pulse_scale_alpha();
    // Auto-hide slim peek capsule at screen edge
    if app.config.appearance.auto_hide && !app.is_hovered && rect.height() < 18.0 {
        let dot_col = if app.is_live() { t.green } else { t.yellow };
        ui.painter().circle_filled(rect.center(), 2.5, dot_col);
        return;
    }
    // Left status dot: green for LIVE, amber for DRY-RUN, orange pulse when mic active
    let dot_col = if app.privacy_mic {
        t.orange
    } else if app.is_live() {
        t.green
    } else {
        t.yellow
    };
    let alpha = if app.privacy_mic || app.brain_busy {
        (pulse_alpha * 255.0) as u8
    } else {
        235
    };
    let rad = if app.privacy_mic || app.brain_busy {
        4.2 * pulse_scale
    } else {
        3.5
    };
    let left_pt = pos2(rect.left() + 20.0, rect.center().y);
    ui.painter().circle_filled(
        left_pt,
        rad + 3.0,
        Color32::from_rgba_unmultiplied(dot_col.r(), dot_col.g(), dot_col.b(), 44),
    );
    ui.painter().circle_filled(
        left_pt,
        rad,
        Color32::from_rgba_unmultiplied(dot_col.r(), dot_col.g(), dot_col.b(), alpha),
    );

    // Center brand mark
    ui.painter().text(
        pos2(rect.center().x - 6.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "URNAV",
        egui::FontId::proportional(10.5),
        t.text_primary,
    );

    // Right clock + optional privacy mic/cam dot
    let now_str = Local::now().format("%H:%M").to_string();
    ui.painter().text(
        pos2(rect.right() - 16.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        now_str,
        egui::FontId::monospace(10.5),
        t.text_secondary,
    );
    if app.config.appearance.show_privacy_dot && (app.privacy_mic || app.privacy_cam) {
        let pcol = if app.privacy_cam { t.green } else { t.orange };
        ui.painter().circle_filled(pos2(rect.right() - 56.0, rect.center().y), 3.0, pcol);
    }
}

fn render_compact_live(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let r = ui.interact(rect, ui.id().with("compact_click"), Sense::click());
    if r.clicked() {
        app.set_shell_state(IslandShellState::Expanded);
    }

    // Left: Timer ring if running, else reactive 4-bar AudioSpectrum
    let left_c = pos2(rect.left() + 24.0, rect.center().y);
    if app.timer.running {
        draw_arc(ui.painter(), left_c, 9.0, 0.0, std::f32::consts::TAU, 2.5, t.card_border);
        draw_arc(ui.painter(), left_c, 9.0, -std::f32::consts::FRAC_PI_2, (1.0 - app.timer.progress()) * std::f32::consts::TAU, 2.8, t.accent);
    } else {
        let bars = app.spectrum.compact_four_bars();
        for (i, &h_norm) in bars.iter().enumerate() {
            let bh = 14.0 * h_norm;
            let bx = left_c.x - 7.0 + i as f32 * 4.5;
            ui.painter().rect_filled(Rect::from_center_size(pos2(bx, left_c.y), vec2(2.4, bh)), 1.2, t.accent);
        }
    }

    // Center: Clipped MarqueeText
    let clip_r = Rect::from_min_max(pos2(rect.left() + 44.0, rect.top() + 4.0), pos2(rect.right() - 78.0, rect.bottom() - 4.0));
    let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(clip_r));
    clipped.set_clip_rect(clip_r);
    clipped.painter().text(
        pos2(clip_r.left() - app.marquee.offset, clip_r.center().y),
        egui::Align2::LEFT_CENTER,
        &app.live_activity_title,
        egui::FontId::proportional(11.8),
        t.text_primary,
    );

    // Right: Active timer or LIVE / DRY-RUN badge
    let right_label = if app.timer.running {
        app.timer.formatted()
    } else {
        app.exec_mode_label().to_string()
    };
    let badge_col = if app.timer.running {
        t.accent
    } else if app.is_live() {
        t.green
    } else {
        t.yellow
    };
    ui.painter().text(
        pos2(rect.right() - 16.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        right_label,
        egui::FontId::monospace(10.5),
        badge_col,
    );
}

fn render_expanded(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let opacity = NotchDropProfile::content_opacity(app.motion.drop_progress.value)
        .min(app.motion.content_opacity.value)
        .clamp(0.0, 1.0);
    if opacity < 0.05 {
        return;
    }

    // Exact Atoll inner safe-area inside NotchShape ears (body_w = width - 2 * ear_r)
    let is_notch = matches!(app.config.appearance.island_style, urnav_core::config::IslandStyle::Notch);
    let safe_inset_x = if is_notch {
        app.motion.top_radius.value + 12.0
    } else {
        14.0
    };
    let safe_rect = Rect::from_min_max(
        pos2(rect.left() + safe_inset_x, rect.top() + 8.0),
        pos2(rect.right() - safe_inset_x, rect.bottom() - 10.0),
    );

    // Header band (32pt high) fitting all 8 compact tabs cleanly with breathing room
    let hdr = Rect::from_min_size(safe_rect.min, vec2(safe_rect.width(), 32.0));
    let tab_bar_w = 452.0_f32.min((safe_rect.width() - 196.0).max(280.0));
    let tab_bar = Rect::from_min_size(pos2(hdr.left(), hdr.center().y - 13.0), vec2(tab_bar_w, 26.0));
    ui.painter().rect_filled(tab_bar, 13.0, t.card_bg);

    let tab_w = (tab_bar.width() - 4.0) / HubTab::ALL.len() as f32;
    let active_idx = HubTab::ALL.iter().position(|x| *x == app.tab).unwrap_or(0);
    let target_x = tab_bar.left() + 2.0 + active_idx as f32 * tab_w;
    if (app.motion.tab_indicator_x.target - target_x).abs() > 0.5 {
        app.motion.tab_indicator_x.to(target_x);
        app.motion.tab_indicator_w.to(tab_w);
    }
    if app.motion.tab_indicator_x.value < tab_bar.left() {
        app.motion.tab_indicator_x.snap(target_x);
        app.motion.tab_indicator_w.snap(tab_w);
    }

    // Liquid spring-sliding active tab capsule with subtle velocity stretch
    if app.tab != HubTab::Settings {
        let stretch = (app.motion.tab_indicator_x.velocity.abs() * 0.030).min(16.0);
        let cx = app.motion.tab_indicator_x.value + app.motion.tab_indicator_w.value * 0.5;
        let w = app.motion.tab_indicator_w.value + stretch;
        let ind_r = Rect::from_min_size(pos2(cx - w * 0.5, tab_bar.top() + 2.0), vec2(w, 22.0));
        ui.painter().rect_filled(ind_r, 11.0, t.accent_soft);
    }

    for (i, tab) in HubTab::ALL.iter().enumerate() {
        let tr = Rect::from_min_size(pos2(tab_bar.left() + 2.0 + i as f32 * tab_w, tab_bar.top() + 2.0), vec2(tab_w, 22.0));
        let r = ui.interact(tr, ui.id().with(("hub_tab", i)), Sense::click());
        let active = app.tab == *tab;
        ui.painter().text(
            tr.center(),
            egui::Align2::CENTER_CENTER,
            tab.label(),
            egui::FontId::proportional(10.6),
            if active { t.accent } else if r.hovered() { t.text_primary } else { t.text_secondary },
        );
        if r.clicked() {
            app.select_tab(*tab);
        }
    }

    // Header LIVE/DRY-RUN dot + port/status pill + trailing quick buttons (Pin, Spark, Settings, Close)
    let port_short = app.brain_url_label.rsplit(':').next().and_then(|s| s.split('/').next()).unwrap_or("8765");
    let status_dot_col = if app.is_live() { t.green } else { t.yellow };
    ui.painter().circle_filled(pos2(hdr.right() - 178.0, hdr.center().y), 3.2, status_dot_col);
    ui.painter().text(
        pos2(hdr.right() - 114.0, hdr.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{} :{port_short}", app.exec_mode_label()),
        egui::FontId::monospace(9.0),
        if app.port_notice.is_some() { t.yellow } else { status_dot_col },
    );

    let trailing: [(Icon, usize); 4] = [(Icon::Pin, 3), (Icon::Spark, 0), (Icon::Settings, 1), (Icon::Close, 2)];
    for (i, (icon, act)) in trailing.iter().enumerate() {
        let br = Rect::from_center_size(pos2(hdr.right() - 94.0 + i as f32 * 27.0, hdr.center().y), vec2(23.0, 23.0));
        let r = ui.interact(br, ui.id().with(("hdr_act", i)), Sense::click());
        let is_active = (*act == 1 && app.tab == HubTab::Settings) || (*act == 3 && app.pinned_open);
        ui.painter().circle_filled(
            br.center(),
            11.5,
            if is_active {
                t.accent_soft
            } else if r.hovered() {
                t.card_bg_hover
            } else {
                t.card_bg
            },
        );
        icons::draw(ui.painter(), br.shrink(4.5), *icon, if is_active { t.accent } else { t.text_primary });
        if r.clicked() {
            match act {
                0 => app.set_shell_state(IslandShellState::CompactLive),
                1 => app.toggle_in_app_settings(),
                3 => {
                    app.pinned_open = !app.pinned_open;
                    app.config.appearance.pinned_open = app.pinned_open;
                    app.hover_leave_at = None;
                    app.show_toast(
                        if app.pinned_open { "Island pinned open" } else { "Island unpinned" },
                        false,
                    );
                }
                _ => {
                    app.pinned_open = false;
                    app.set_shell_state(IslandShellState::Collapsed);
                }
            }
        }
    }

    let mut content_top = hdr.bottom() + 4.0;

    // Delicate animated 2-color edge-light divider separating top bar from active content
    if app.config.appearance.edge_lighting && app.config.appearance.edge_light_intensity > 0.02 {
        let div_y = hdr.bottom() + 1.0;
        let active_acc = if app.media.playing {
            Color32::from_rgb(app.artwork_rgb[0], app.artwork_rgb[1], app.artwork_rgb[2])
        } else {
            t.accent
        };
        let gain = app.config.appearance.edge_light_intensity.clamp(0.0, 1.5);
        let segs = 28usize;
        let seg_w = safe_rect.width() / segs as f32;
        let travel = (app.elapsed * if app.brain_busy { 0.85 } else { 0.22 }).rem_euclid(1.0);
        for i in 0..segs {
            let f = (i as f32 + 0.5) / segs as f32;
            let edge_fade = (1.0 - ((f - 0.5).abs() * 2.0)).clamp(0.0, 1.0);
            let dist = ((f - travel).abs()).min(1.0 - (f - travel).abs());
            let glint = (1.0 - (dist * 5.0)).clamp(0.0, 1.0);
            let strength = (0.16 + glint * if app.brain_busy { 0.72 } else { 0.34 }) * edge_fade * gain;
            let col = crate::theme::blend_rgb(t.card_border, active_acc, strength.clamp(0.0, 1.0));
            ui.painter().line_segment(
                [
                    pos2(safe_rect.left() + i as f32 * seg_w, div_y),
                    pos2(safe_rect.left() + (i + 1) as f32 * seg_w, div_y),
                ],
                Stroke::new(if glint > 0.3 { 1.4_f32 } else { 0.85_f32 }, col),
            );
        }
    }

    // Animated Freefall Consent Capsule
    if let Some(consent) = app.consent.clone() {
        let c_rect = Rect::from_min_size(pos2(safe_rect.left() + 14.0, content_top + 2.0), vec2(safe_rect.width() - 28.0, 62.0));
        render_consent_capsule(ui, app, t, c_rect, &consent);
        content_top = c_rect.bottom() + 4.0;
    }

    // Active tab body with directional spring slide + clipping strictly inside safe_rect
    let raw_body = Rect::from_min_max(pos2(safe_rect.left(), content_top), safe_rect.max);
    let slide_x = app.motion.tab_content_offset_x.value;
    let body_rect = raw_body.translate(vec2(slide_x, 0.0));
    let mut tab_ui = ui.new_child(egui::UiBuilder::new().max_rect(raw_body));
    tab_ui.set_clip_rect(raw_body);
    match app.tab {
        HubTab::Home => home::render(&mut tab_ui, app, t, body_rect),
        HubTab::Music => music::render(&mut tab_ui, app, t, body_rect),
        HubTab::Clock => clock::render(&mut tab_ui, app, t, body_rect),
        HubTab::Weather => weather::render(&mut tab_ui, app, t, body_rect),
        HubTab::Stats => stats::render(&mut tab_ui, app, t, body_rect),
        HubTab::Timer => timer::render(&mut tab_ui, app, t, body_rect),
        HubTab::Clipboard => clipboard::render(&mut tab_ui, app, t, body_rect),
        HubTab::Tools => tools::render(&mut tab_ui, app, t, body_rect),
        HubTab::Settings => settings::render(&mut tab_ui, app, t, body_rect),
    }
}

fn render_consent_capsule(
    ui: &mut Ui,
    app: &mut IslandApp,
    t: &ThemeTokens,
    rect: Rect,
    consent: &crate::state::ConsentCapsule,
) {
    let consent_bg = if t.is_light {
        Color32::from_rgb(252, 238, 226)
    } else {
        Color32::from_rgb(38, 22, 12)
    };
    ui.painter().rect_filled(rect, 14.0, consent_bg);
    ui.painter().rect_stroke(rect, 14.0, Stroke::new(1.1_f32, t.accent), egui::StrokeKind::Inside);

    let sh_r = Rect::from_min_size(pos2(rect.left() + 12.0, rect.top() + 12.0), vec2(20.0, 20.0));
    icons::draw(ui.painter(), sh_r, Icon::Shield, t.accent);

    ui.painter().text(
        pos2(sh_r.right() + 8.0, rect.top() + 18.0),
        egui::Align2::LEFT_CENTER,
        format!("{} · {}", consent.risk_badge, consent.title),
        egui::FontId::proportional(11.8),
        t.text_primary,
    );
    ui.painter().text(
        pos2(sh_r.right() + 8.0, rect.top() + 36.0),
        egui::Align2::LEFT_CENTER,
        &consent.command_preview,
        egui::FontId::monospace(10.0),
        t.text_secondary,
    );

    // Countdown thin bar along bottom edge
    let elapsed = consent.created_at.elapsed().as_secs_f32();
    let frac = (1.0 - elapsed / consent.timeout_secs).clamp(0.0, 1.0);
    ui.painter().rect_filled(
        Rect::from_min_size(pos2(rect.left() + 14.0, rect.bottom() - 6.0), vec2((rect.width() - 28.0) * frac, 2.5)),
        1.25,
        t.accent,
    );

    let btns: [(&str, &str, Color32, Color32); 3] = [
        ("Allow once", "once", t.accent, t.on_accent),
        ("Always", "always", t.card_bg_hover, t.text_primary),
        (
            "Deny",
            "deny",
            if t.is_light { Color32::from_rgb(250, 224, 222) } else { Color32::from_rgb(64, 22, 22) },
            t.red,
        ),
    ];
    let mut decision = None;
    for (i, (label, key, bg, fg)) in btns.iter().enumerate() {
        let br = Rect::from_min_size(pos2(rect.right() - 226.0 + i as f32 * 74.0, rect.center().y - 13.0), vec2(68.0, 26.0));
        let resp = ui.interact(br, ui.id().with(("consent_btn", i)), Sense::click());
        ui.painter().rect_filled(br, 9.0, *bg);
        ui.painter().text(br.center(), egui::Align2::CENTER_CENTER, *label, egui::FontId::proportional(10.5), *fg);
        if resp.clicked() {
            decision = Some(*key);
        }
    }
    if let Some(d) = decision {
        app.resolve_consent(d);
    }
}

fn render_osd(ui: &mut Ui, app: &IslandApp, t: &ThemeTokens, panel_rect: Rect, osd: &crate::state::OsdBanner) {
    let pct = (app.motion.osd_progress.value * 100.0).round() as u32;
    match osd.kind {
        OsdKind::CircularVolume => {
            // Atoll CircularHUDView (65px, 252° arc starting at 144°)
            let c = pos2(panel_rect.right() + 56.0, panel_rect.top() + 48.0);
            ui.painter().circle_filled(c, 32.5, t.control_bg);
            ui.painter().circle_stroke(c, 32.5, Stroke::new(1.0_f32, t.card_border));
            let start = 144.0f32.to_radians();
            let sweep_total = 252.0f32.to_radians();
            draw_arc(ui.painter(), c, 24.0, start, sweep_total, 5.5, t.card_border);
            draw_arc(ui.painter(), c, 24.0, start, sweep_total * app.motion.osd_progress.value, 5.5, t.accent);
            let ball_ang = start + sweep_total * app.motion.osd_progress.value;
            ui.painter().circle_filled(pos2(c.x + ball_ang.cos() * 24.0, c.y + ball_ang.sin() * 24.0), 4.2, Color32::WHITE);
            icons::draw(ui.painter(), Rect::from_center_size(c - vec2(0.0, 2.0), vec2(20.0, 20.0)), Icon::Volume, t.text_primary);
            ui.painter().text(pos2(c.x, c.y + 15.0), egui::Align2::CENTER_CENTER, format!("{pct}"), egui::FontId::monospace(9.5), t.text_secondary);
        }
        OsdKind::VerticalBrightness => {
            // Atoll VerticalHUDView (36x130 capsule)
            let vr = Rect::from_center_size(pos2(panel_rect.right() + 34.0, panel_rect.top() + 72.0), vec2(36.0, 128.0));
            ui.painter().rect_filled(vr, 18.0, t.control_bg);
            ui.painter().rect_stroke(vr, 18.0, Stroke::new(1.0_f32, t.card_border), egui::StrokeKind::Inside);
            let fill_h = ((vr.height() - 12.0) * app.motion.osd_progress.value).max(6.0);
            ui.painter().rect_filled(Rect::from_min_max(pos2(vr.left() + 6.0, vr.bottom() - 6.0 - fill_h), pos2(vr.right() - 6.0, vr.bottom() - 6.0)), 12.0, t.accent);
            icons::draw(ui.painter(), Rect::from_center_size(pos2(vr.center().x, vr.top() + 20.0), vec2(15.0, 15.0)), Icon::VolumeMute, t.text_primary);
        }
        OsdKind::SegmentedFocus => {
            // Atoll CustomOSDView (16 segments)
            let cr = Rect::from_center_size(pos2(panel_rect.center().x, panel_rect.bottom() + 68.0), vec2(180.0, 96.0));
            ui.painter().rect_filled(cr, 18.0, t.control_bg);
            ui.painter().rect_stroke(cr, 18.0, Stroke::new(1.0_f32, t.card_border), egui::StrokeKind::Inside);
            ui.painter().text(pos2(cr.center().x, cr.top() + 28.0), egui::Align2::CENTER_CENTER, &osd.label, egui::FontId::proportional(13.0), t.text_primary);
            let active_segs = (app.motion.osd_progress.value * 16.0).round() as usize;
            for i in 0..16 {
                let sr = Rect::from_min_size(pos2(cr.left() + 18.0 + i as f32 * 9.0, cr.bottom() - 28.0), vec2(6.0, 8.0));
                ui.painter().rect_filled(sr, 3.0, if i < active_segs { t.accent } else { t.card_bg_hover });
            }
        }
    }
}
