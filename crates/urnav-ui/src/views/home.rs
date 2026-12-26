//! Atoll `NotchHomeView` adapted for Urnav Jarvis v2:
//! Hero command input, dual-brain model picker pill, executive response area,
//! compact media pill with reactive waveform & `VolumeCapsuleSlider`, and quick system tiles.

use egui::{Align, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::state::{IslandApp, OsdKind};
use crate::theme::ThemeTokens;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let pad = 14.0;
    let inner = rect.shrink2(vec2(pad, 8.0));

    // Row 1: Hero command bar + Model selector pill + Send button
    let cmd_h = 36.0;
    let cmd_rect = Rect::from_min_size(inner.min, vec2(inner.width(), cmd_h));
    ui.painter().rect_filled(cmd_rect, 12.0, t.input_bg);
    ui.painter().rect_stroke(
        cmd_rect,
        12.0,
        Stroke::new(
            1.0_f32,
            if app.brain_busy {
                t.accent
            } else {
                t.card_border
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Leading spark icon
    let spark_rect = Rect::from_min_size(pos2(cmd_rect.left() + 8.0, cmd_rect.center().y - 9.0), vec2(18.0, 18.0));
    icons::draw(ui.painter(), spark_rect, Icon::Spark, t.accent);

    // Text input inside command capsule
    let input_rect = Rect::from_min_max(
        pos2(spark_rect.right() + 6.0, cmd_rect.top() + 5.0),
        pos2(cmd_rect.right() - 156.0, cmd_rect.bottom() - 5.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(input_rect).layout(Layout::left_to_right(Align::Center)));
    let resp = child.add(
        egui::TextEdit::singleline(&mut app.command_input)
            .desired_width(input_rect.width())
            .frame(false)
            .text_color(t.text_primary)
            .hint_text(
                RichText::new("Ask Urnav or run gated action...")
                    .color(t.text_secondary)
                    .size(12.2),
            ),
    );
    if app.request_focus_input {
        resp.request_focus();
        app.request_focus_input = false;
    }
    if resp.lost_focus() && child.input(|i| i.key_pressed(egui::Key::Enter)) {
        app.submit_command();
    }

    // Model selection pill
    let model_rect = Rect::from_min_size(pos2(cmd_rect.right() - 146.0, cmd_rect.center().y - 12.0), vec2(106.0, 24.0));
    let model_resp = ui.interact(model_rect, ui.id().with("model_pill"), Sense::click());
    ui.painter().rect_filled(
        model_rect,
        12.0,
        if model_resp.hovered() {
            t.card_bg_hover
        } else {
            t.accent_soft
        },
    );
    let model_label = match app.config.brain.strategy {
        urnav_core::config::BrainStrategy::LocalOnly => "Ollama Local",
        urnav_core::config::BrainStrategy::LocalFirst => "Local First",
        urnav_core::config::BrainStrategy::Hybrid => "Hybrid Brain",
        urnav_core::config::BrainStrategy::CloudFirst | urnav_core::config::BrainStrategy::CloudOnly => {
            app.config.brain.cloud_provider.label()
        }
    };
    ui.painter().text(
        model_rect.center(),
        egui::Align2::CENTER_CENTER,
        model_label,
        egui::FontId::proportional(10.5),
        t.accent,
    );
    if model_resp.clicked() {
        app.cycle_model_strategy();
    }

    // Send / Stop circle button with tactile hover/press bounce
    let send_hit = Rect::from_min_size(pos2(cmd_rect.right() - 33.0, cmd_rect.center().y - 12.5), vec2(25.0, 25.0));
    let send_resp = ui.interact(send_hit, ui.id().with("send_btn"), Sense::click());
    let s_scale = if send_resp.is_pointer_button_down_on() { 0.92 } else if send_resp.hovered() { 1.07 } else { 1.0 };
    let send_rect = Rect::from_center_size(send_hit.center(), send_hit.size() * s_scale);
    let btn_fill = if app.brain_busy {
        t.red
    } else if send_resp.hovered() {
        t.accent_hover
    } else {
        t.accent
    };
    ui.painter().circle_filled(send_rect.center(), send_rect.width() * 0.5, btn_fill);
    if app.brain_busy {
        ui.painter().rect_filled(Rect::from_center_size(send_rect.center(), vec2(8.5, 8.5)), 2.0, egui::Color32::WHITE);
    } else {
        icons::draw(ui.painter(), send_rect.shrink(4.0), Icon::Send, t.on_accent);
    }
    if send_resp.clicked() {
        if app.brain_busy {
            app.cancel_agent();
        } else {
            app.submit_command();
        }
    }

    // Row 2: Two-column hero body — Left: Streaming Response + Status, Right: Media Pill
    let body_top = cmd_rect.bottom() + 10.0;
    let body_h = (inner.bottom() - body_top - 42.0).max(86.0);
    let gap = 10.0;
    let left_w = inner.width() * 0.57;
    let left_rect = Rect::from_min_size(pos2(inner.left(), body_top), vec2(left_w, body_h));
    let right_rect = Rect::from_min_size(
        pos2(left_rect.right() + gap, body_top),
        vec2(inner.width() - left_w - gap, body_h),
    );

    // Response surface (single flat glass card, no nested border soup)
    ui.painter().rect_filled(left_rect, 12.0, t.card_bg);
    ui.painter().rect_stroke(left_rect, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let hdr_y = left_rect.top() + 11.0;
    let (pscale, _) = app.motion.pulse_scale_alpha();
    let dot_r = if app.brain_busy { 3.6 * pscale } else { 3.5 };
    ui.painter().circle_filled(
        pos2(left_rect.left() + 13.0, hdr_y + 4.0),
        dot_r,
        if app.brain_busy { t.accent } else { t.green },
    );
    // Strict non-overlapping flex layout for status (left) and model/latency (right)
    let status_max_w = (left_rect.width() * 0.36).clamp(72.0, 130.0);
    let status_clip = Rect::from_min_max(
        pos2(left_rect.left() + 22.0, hdr_y - 4.0),
        pos2(left_rect.left() + 22.0 + status_max_w, hdr_y + 13.0),
    );
    let status_str = truncate(&app.assistant_status, 18);
    let mut s_ui = ui.new_child(egui::UiBuilder::new().max_rect(status_clip));
    s_ui.set_clip_rect(status_clip);
    s_ui.painter().text(
        pos2(status_clip.left(), hdr_y + 4.0),
        egui::Align2::LEFT_CENTER,
        status_str,
        egui::FontId::proportional(10.5),
        t.text_secondary,
    );

    let prov_clip = Rect::from_min_max(
        pos2(status_clip.right() + 8.0, hdr_y - 4.0),
        pos2(left_rect.right() - 10.0, hdr_y + 13.0),
    );
    let max_chars = ((prov_clip.width() / 5.7).floor() as usize).clamp(10, 38);
    let prov_str = truncate(&app.response_provider, max_chars);
    let mut p_ui = ui.new_child(egui::UiBuilder::new().max_rect(prov_clip));
    p_ui.set_clip_rect(prov_clip);
    p_ui.painter().text(
        pos2(prov_clip.right(), hdr_y + 4.0),
        egui::Align2::RIGHT_CENTER,
        prov_str,
        egui::FontId::monospace(9.4),
        t.text_muted,
    );

    let resp_body = Rect::from_min_max(
        pos2(left_rect.left() + 12.0, left_rect.top() + 25.0),
        pos2(left_rect.right() - 12.0, left_rect.bottom() - 40.0),
    );
    let mut r_ui = ui.new_child(egui::UiBuilder::new().max_rect(resp_body));
    r_ui.label(
        RichText::new(&app.response_text)
            .size(11.6)
            .color(t.text_primary),
    );

    // Live Action Feed strip directly on Home with spring slide-in offset
    let feed_y = left_rect.bottom() - 32.0 + app.motion.feed_pop_y.value;
    ui.painter().line_segment(
        [pos2(left_rect.left() + 10.0, left_rect.bottom() - 36.0), pos2(left_rect.right() - 10.0, left_rect.bottom() - 36.0)],
        Stroke::new(0.6_f32, t.card_border),
    );
    if let Some(last) = app.action_feed.back() {
        let tag_col = if last.ok { t.green } else { t.red };
        ui.painter().text(
            pos2(left_rect.left() + 12.0, feed_y + 10.0),
            egui::Align2::LEFT_CENTER,
            format!("[{}] {}", last.tag, truncate(&last.detail, 42)),
            egui::FontId::monospace(9.3),
            tag_col,
        );
    }
    if let Some(prev) = app.action_feed.iter().rev().nth(1) {
        ui.painter().text(
            pos2(left_rect.left() + 12.0, feed_y + 22.0),
            egui::Align2::LEFT_CENTER,
            format!("[{}] {}", prev.tag, truncate(&prev.detail, 42)),
            egui::FontId::monospace(8.5),
            t.text_muted,
        );
    }

    // Right: Compact Atoll Media Pill
    ui.painter().rect_filled(right_rect, 12.0, t.card_bg);
    ui.painter().rect_stroke(right_rect, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let art_rect = Rect::from_min_size(pos2(right_rect.left() + 10.0, right_rect.top() + 10.0), vec2(44.0, 44.0));
    let art_resp = ui.interact(art_rect, ui.id().with("home_art_jump"), Sense::click());
    let bleed = egui::Color32::from_rgb(app.artwork_rgb[0], app.artwork_rgb[1], app.artwork_rgb[2]);
    if let Some(tex) = app.artwork_tex.as_ref() {
        ui.painter().image(
            tex.id(),
            art_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    } else {
        ui.painter().rect_filled(art_rect, 11.0, crate::theme::blend_rgb(t.card_bg, bleed, 0.30));
        icons::draw(ui.painter(), art_rect.shrink(10.0), Icon::Spark, ThemeTokens::ensure_min_brightness(bleed, 0.58));
    }
    if art_resp.clicked() {
        app.select_tab(crate::state::HubTab::Music);
    }

    // Reactive 4-bar AudioSpectrum inside top-right of media card
    let bars = app.spectrum.compact_four_bars();
    let viz_x = right_rect.right() - 28.0;
    for (i, &h_norm) in bars.iter().enumerate() {
        let bar_h = 14.0 * h_norm;
        let bx = viz_x + i as f32 * 4.5;
        let bar_rect = Rect::from_center_size(pos2(bx, art_rect.top() + 10.0), vec2(2.6, bar_h));
        ui.painter().rect_filled(bar_rect, 1.3, if app.media.playing || app.brain_busy { t.accent } else { t.text_muted });
    }

    ui.painter().text(
        pos2(art_rect.right() + 9.0, art_rect.top() + 12.0),
        egui::Align2::LEFT_CENTER,
        truncate(&app.media.title, 20),
        egui::FontId::proportional(12.0),
        t.text_primary,
    );
    ui.painter().text(
        pos2(art_rect.right() + 9.0, art_rect.top() + 29.0),
        egui::Align2::LEFT_CENTER,
        truncate(&app.media.artist, 22),
        egui::FontId::proportional(10.5),
        t.text_secondary,
    );

    // Media transport buttons + VolumeCapsuleSlider
    let ctrl_y = art_rect.bottom() + 14.0;
    for (idx, icon) in [Icon::SkipPrev, if app.media.playing { Icon::Pause } else { Icon::Play }, Icon::SkipNext]
        .iter()
        .enumerate()
    {
        let br = Rect::from_center_size(pos2(right_rect.left() + 24.0 + idx as f32 * 26.0, ctrl_y), vec2(22.0, 22.0));
        let r = ui.interact(br, ui.id().with(("media_ctl", idx)), Sense::click());
        if r.hovered() {
            ui.painter().circle_filled(br.center(), 11.0, t.card_bg_hover);
        }
        icons::draw(ui.painter(), br.shrink(3.5), *icon, t.text_primary);
        if r.clicked() {
            match idx {
                0 => {
                    let _ = urnav_core::tools::media_prev();
                    app.refresh_media_soon();
                }
                1 => {
                    app.media.playing = !app.media.playing;
                    let _ = urnav_core::tools::media_play_pause();
                }
                _ => {
                    let _ = urnav_core::tools::media_next();
                    app.refresh_media_soon();
                }
            }
        }
    }

    // VolumeCapsuleSlider
    let vol_track = Rect::from_min_size(
        pos2(right_rect.left() + 102.0, ctrl_y - 5.0),
        vec2((right_rect.width() - 114.0).max(40.0), 10.0),
    );
    let vol_resp = ui.interact(vol_track.expand(4.0), ui.id().with("vol_capsule"), Sense::click_and_drag());
    ui.painter().rect_filled(vol_track, 5.0, t.accent_soft);
    if (vol_resp.dragged() || vol_resp.clicked())
        && let Some(p) = vol_resp.interact_pointer_pos()
    {
        app.media.volume = ((p.x - vol_track.left()) / vol_track.width()).clamp(0.0, 1.0);
        let _ = urnav_core::tools::media_set_volume(app.media.volume);
        app.trigger_osd(OsdKind::CircularVolume, "Volume", app.media.volume);
    }
    let fill_w = (vol_track.width() * app.media.volume).max(vol_track.height());
    let fill_rect = Rect::from_min_size(vol_track.min, vec2(fill_w, vol_track.height()));
    ui.painter().rect_filled(fill_rect, 5.0, t.accent);

    // Row 3: Quick System Tiles
    let tiles_y = inner.bottom() - 32.0;
    let mode_tile = if app.is_live() { "LIVE" } else { "Dry-Run" };
    let tiles: [(&str, Icon, usize); 5] = [
        (mode_tile, Icon::Shield, 0),
        ("Snip", Icon::Camera, 1),
        ("Voice", Icon::Mic, 2),
        ("Mute", Icon::VolumeMute, 3),
        ("Lock", Icon::Lock, 4),
    ];
    let tile_gap = 8.0;
    let tile_w = (inner.width() - tile_gap * (tiles.len() - 1) as f32) / tiles.len() as f32;
    for (i, (label, icon, action)) in tiles.iter().enumerate() {
        let tr_hit = Rect::from_min_size(pos2(inner.left() + i as f32 * (tile_w + tile_gap), tiles_y), vec2(tile_w, 30.0));
        let r = ui.interact(tr_hit, ui.id().with(("home_tile", i)), Sense::click());
        let scale = if r.is_pointer_button_down_on() { 0.96 } else if r.hovered() { 1.03 } else { 1.0 };
        let tr = Rect::from_center_size(tr_hit.center(), tr_hit.size() * scale);
        let active = *action == 2 && app.privacy_mic;
        ui.painter().rect_filled(
            tr,
            10.0,
            if active {
                t.accent_soft
            } else if r.hovered() {
                t.card_bg_hover
            } else {
                t.card_bg
            },
        );
        ui.painter().rect_stroke(
            tr,
            10.0,
            Stroke::new(
                if r.hovered() { 1.05_f32 } else { 0.75_f32 },
                if active || r.hovered() { t.accent } else { t.card_border },
            ),
            egui::StrokeKind::Inside,
        );
        let ir = Rect::from_min_size(pos2(tr.left() + 10.0, tr.center().y - 7.5), vec2(15.0, 15.0));
        icons::draw(ui.painter(), ir, *icon, if active { t.accent } else { t.text_secondary });
        ui.painter().text(
            pos2(ir.right() + 6.0, tr.center().y),
            egui::Align2::LEFT_CENTER,
            *label,
            egui::FontId::proportional(11.0),
            t.text_primary,
        );
        if r.clicked() {
            match action {
                0 => {
                    let next = if app.is_live() {
                        urnav_core::config::ExecutionMode::DryRun
                    } else {
                        urnav_core::config::ExecutionMode::Live
                    };
                    app.config.automation.execution_mode = next;
                    app.assistant_status = format!("Ready · {}", next.label());
                    app.live_activity_title = format!("Urnav {} · Tier-0 Ready", next.label());
                    app.show_toast(format!("Execution mode: {}", next.label()), false);
                }
                1 => {
                    app.privacy_capture = true;
                    match urnav_core::tools::capture_screen_snip() {
                        Ok(p) => app.show_toast(format!("Captured {}", p.file_name().unwrap_or_default().to_string_lossy()), false),
                        Err(e) => app.show_toast(e, true),
                    }
                    app.privacy_capture = false;
                }
                2 => {
                    app.privacy_mic = !app.privacy_mic;
                    app.show_toast(if app.privacy_mic { "Listening active (mic dot on)" } else { "Microphone stopped" }, false);
                }
                3 => {
                    let _ = urnav_core::tools::toggle_mute();
                    app.trigger_osd(OsdKind::VerticalBrightness, "Audio Mute", 0.0);
                }
                4 => {
                    app.trigger_consent_capsule(
                        "Lock Workstation",
                        "Lock active desktop session immediately?",
                        "SYSTEM",
                        "loginctl lock-session",
                    );
                }
                _ => {}
            }
        }
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
