//! Unique Caelestia × Instagram-Stories Music Player tab:
//! - Smoothly rotating circular album art / vinyl disc (`vinyl_angle` + velocity damping)
//! - Instagram-Stories gradient progress ring orbiting the spinning disc + glowing spindle
//! - Dynamic ambient radial glow extracted from real `file://` or `https://` MPRIS artwork
//! - Player source pill (`Spotify` / `Firefox` / `Chromium` / `YouTube Music`)
//! - 28-band reactive equalizer, pill scrubber, spring-bouncing transport, volume capsule

use std::f32::consts::TAU;

use egui::{Align2, Color32, FontId, Mesh, Rect, Sense, Shape, Stroke, TextureId, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::state::{IslandApp, OsdKind};
use crate::theme::{ThemeTokens, blend_rgb};
use crate::views::stats::draw_arc;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(14.0, 8.0));
    let bleed = Color32::from_rgb(
        app.motion.ambient_r.value.clamp(0.0, 255.0).round() as u8,
        app.motion.ambient_g.value.clamp(0.0, 255.0).round() as u8,
        app.motion.ambient_b.value.clamp(0.0, 255.0).round() as u8,
    );
    let eq_col = ThemeTokens::ensure_min_brightness(bleed, 0.58);
    let card_bg = if t.is_light {
        blend_rgb(t.card_bg, bleed, 0.06)
    } else {
        blend_rgb(t.card_bg, bleed, 0.10)
    };
    let card_border = blend_rgb(t.card_border, bleed, 0.28);

    ui.painter().rect_filled(inner, 16.0, card_bg);

    let disc_diam = (inner.height() - 36.0).clamp(108.0, 152.0);
    let disc_r = disc_diam * 0.5;
    let disc_center = pos2(inner.left() + 26.0 + disc_r, inner.center().y);

    // Clipped smooth quadratic-falloff ambient aura behind spinning vinyl
    let glow_pulse = 1.0 + (app.elapsed * 1.4).sin() * if app.media.playing { 0.06 } else { 0.02 };
    let clip_inner = inner.shrink(1.0);
    let mut glow_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_inner));
    glow_ui.set_clip_rect(clip_inner);
    draw_smooth_radial_glow(
        glow_ui.painter(),
        disc_center + vec2(8.0, 0.0),
        (inner.height() * 0.58).max(disc_diam * 0.92) * glow_pulse,
        card_bg,
        bleed,
        if t.is_light { 0.20 } else { 0.36 },
    );

    // Instagram-Stories style outer progress halo ring orbiting the spinning disc
    let story_r = disc_r + 7.5;
    let track_ring_col = blend_rgb(card_bg, bleed, 0.20);
    draw_arc(ui.painter(), disc_center, story_r, 0.0, TAU, 3.0, track_ring_col);
    let prog = app.media.progress.clamp(0.02, 1.0);
    let story_col = blend_rgb(eq_col, t.accent, 0.28);
    draw_arc(ui.painter(), disc_center, story_r, -std::f32::consts::FRAC_PI_2, prog * TAU, 3.4, story_col);
    // Bright story head bead
    let head_a = -std::f32::consts::FRAC_PI_2 + prog * TAU;
    ui.painter().circle_filled(
        pos2(disc_center.x + head_a.cos() * story_r, disc_center.y + head_a.sin() * story_r),
        3.5,
        Color32::WHITE,
    );

    // Upload pre-decoded artwork image if supplied (e.g. snapshot verification)
    if let Some((ci, rgb)) = app.artwork_pending_ci.take() {
        app.artwork_rgb = rgb;
        app.artwork_tex = Some(ui.ctx().load_texture("urnav_album_art_snap", ci, egui::TextureOptions::LINEAR));
    }

    // Rotating circular album disc (real UV-rotated texture mesh OR spinning grooved vinyl)
    let angle = app.vinyl_angle;
    if let Some(tex) = app.artwork_tex.as_ref() {
        draw_rotating_textured_disc(ui.painter(), disc_center, disc_r, angle, tex.id());
    } else {
        draw_rotating_vinyl_fallback(ui.painter(), disc_center, disc_r, angle, bleed);
    }

    // Center glowing spindle ring
    ui.painter().circle_stroke(
        disc_center,
        14.0,
        Stroke::new(2.0_f32, blend_rgb(eq_col, Color32::WHITE, 0.35)),
    );
    ui.painter().circle_filled(disc_center, 12.0, card_bg);
    ui.painter().circle_filled(disc_center, 4.5, eq_col);

    // Card outer hairline drawn above clipped aura
    ui.painter().rect_stroke(
        inner,
        16.0,
        Stroke::new(0.85_f32, card_border),
        egui::StrokeKind::Inside,
    );

    // Right column: source pill + metadata + equalizer + scrubber + transport & volume
    let right_left = disc_center.x + story_r + 24.0;
    let right_right = inner.right() - 20.0;
    let col_w = (right_right - right_left).max(180.0);

    // Player Source Pill (Spotify / Firefox / Chromium / YouTube Music) + live state dot
    let source_text = format!(
        "{} · {}",
        app.media.player_name.to_uppercase(),
        if app.media.playing { "PLAYING" } else { "PAUSED" }
    );
    let badge_w = (source_text.len() as f32 * 6.0 + 24.0).clamp(96.0, 210.0);
    let badge_r = Rect::from_min_size(pos2(right_left, inner.top() + 18.0), vec2(badge_w, 19.0));
    ui.painter().rect_filled(badge_r, 9.5, blend_rgb(card_bg, eq_col, 0.22));
    ui.painter().circle_filled(
        pos2(badge_r.left() + 9.0, badge_r.center().y),
        3.0,
        if app.media.playing { eq_col } else { t.text_muted },
    );
    ui.painter().text(
        pos2(badge_r.left() + 17.0, badge_r.center().y),
        Align2::LEFT_CENTER,
        source_text,
        FontId::monospace(8.8),
        eq_col,
    );

    ui.painter().text(
        pos2(right_left, badge_r.bottom() + 18.0),
        Align2::LEFT_CENTER,
        truncate(&app.media.title, 32),
        FontId::proportional(17.5),
        t.text_primary,
    );
    let sub = if app.media.album.is_empty() {
        app.media.artist.clone()
    } else {
        format!("{} · {}", app.media.artist, app.media.album)
    };
    ui.painter().text(
        pos2(right_left, badge_r.bottom() + 38.0),
        Align2::LEFT_CENTER,
        truncate(&sub, 42),
        FontId::proportional(11.6),
        t.text_secondary,
    );

    // 28-bar reactive audio equalizer
    let eq_rect = Rect::from_min_size(pos2(right_left, badge_r.bottom() + 52.0), vec2(col_w, 34.0));
    let bar_count = 28usize;
    let gap = 5.0;
    let bw = ((eq_rect.width() - gap * (bar_count - 1) as f32) / bar_count as f32).clamp(2.5, 5.5);
    let stride = (eq_rect.width() - bw) / (bar_count - 1) as f32;
    let eq_dim = blend_rgb(t.card_border, bleed, 0.30);
    let bands = app.spectrum.bands();
    for i in 0..bar_count {
        let idx = (i * bands.len()) / bar_count;
        let energy = bands.get(idx).copied().unwrap_or(0.22);
        let wave = if app.media.playing {
            let x = i as f32 / bar_count as f32;
            let env = (x * std::f32::consts::PI).sin().powf(0.6);
            ((app.elapsed * 4.4 + i as f32 * 0.56).sin() * 0.35 + 0.55) * (0.35 + 0.65 * env)
        } else {
            0.14
        };
        let norm = (energy * 0.48 + wave * 0.64).clamp(0.14, 1.0);
        let bh = (eq_rect.height() * norm).max(4.0);
        let bx = eq_rect.left() + i as f32 * stride;
        let bar = Rect::from_center_size(pos2(bx + bw * 0.5, eq_rect.center().y), vec2(bw, bh));
        let col = if i as f32 / bar_count as f32 <= app.media.progress.max(0.08) {
            eq_col
        } else {
            eq_dim
        };
        ui.painter().rect_filled(bar, bw * 0.5, col);
    }

    // Pill progress scrubber
    let scrub_y = eq_rect.bottom() + 14.0;
    let track_r = Rect::from_min_size(pos2(right_left, scrub_y), vec2(col_w, 6.0));
    let scrub_resp = ui.interact(track_r.expand2(vec2(0.0, 8.0)), ui.id().with("music_scrub"), Sense::click_and_drag());
    ui.painter().rect_filled(track_r, 3.0, t.card_border);
    let fill_w = (track_r.width() * app.media.progress.clamp(0.0, 1.0)).max(6.0);
    ui.painter().rect_filled(Rect::from_min_size(track_r.min, vec2(fill_w, 6.0)), 3.0, eq_col);
    let knob_x = (track_r.left() + track_r.width() * app.media.progress.clamp(0.0, 1.0))
        .clamp(track_r.left() + 4.0, track_r.right() - 4.0);
    let knob_r = if scrub_resp.hovered() || scrub_resp.dragged() { 6.2 } else { 4.8 };
    ui.painter().circle_filled(pos2(knob_x, track_r.center().y), knob_r, Color32::WHITE);

    if (scrub_resp.drag_stopped() || scrub_resp.clicked())
        && let Some(p) = scrub_resp.interact_pointer_pos()
    {
        let frac = ((p.x - track_r.left()) / track_r.width()).clamp(0.0, 1.0);
        app.media.progress = frac;
        if app.media.length_secs > 1.0 {
            let target = frac * app.media.length_secs;
            app.media.position_secs = target;
            let _ = urnav_core::tools::media_seek(target);
        }
    }

    ui.painter().text(pos2(track_r.left(), track_r.bottom() + 9.0), Align2::LEFT_CENTER, fmt_secs(app.media.position_secs), FontId::monospace(9.5), t.text_muted);
    ui.painter().text(
        pos2(track_r.right(), track_r.bottom() + 9.0),
        Align2::RIGHT_CENTER,
        fmt_secs(if app.media.length_secs > 0.5 { app.media.length_secs } else { 214.0 }),
        FontId::monospace(9.5),
        t.text_muted,
    );

    // Transport controls + Volume capsule
    let ctrl_y = inner.bottom() - 26.0;
    let btn_specs: [(Icon, f32, usize); 3] = [
        (Icon::SkipPrev, 29.0, 0),
        (if app.media.playing { Icon::Pause } else { Icon::Play }, 40.0, 1),
        (Icon::SkipNext, 29.0, 2),
    ];
    let mut cx = right_left + 10.0;
    for (icon, size, action) in btn_specs {
        let br = Rect::from_center_size(pos2(cx + size * 0.5, ctrl_y), vec2(size, size));
        let resp = ui.interact(br, ui.id().with(("music_btn", action)), Sense::click());
        let scale = if resp.is_pointer_button_down_on() { 0.88 } else if resp.hovered() { 1.09 } else { 1.0 };
        let draw_r = Rect::from_center_size(br.center(), br.size() * scale);
        if action == 1 {
            ui.painter().circle_filled(draw_r.center(), draw_r.width() * 0.5, eq_col);
            icons::draw(ui.painter(), draw_r.shrink(9.5), icon, t.on_accent);
        } else {
            ui.painter().circle_filled(draw_r.center(), draw_r.width() * 0.5, if resp.hovered() { t.card_bg_hover } else { t.control_bg });
            icons::draw(ui.painter(), draw_r.shrink(7.0), icon, t.text_primary);
        }
        if resp.clicked() {
            match action {
                0 => {
                    let _ = urnav_core::tools::media_prev();
                    app.push_action("Media", "Previous track", true);
                    app.refresh_media_soon();
                }
                1 => {
                    app.media.playing = !app.media.playing;
                    let _ = urnav_core::tools::media_play_pause();
                    app.push_action("Media", if app.media.playing { "Playing" } else { "Paused" }, true);
                }
                _ => {
                    let _ = urnav_core::tools::media_next();
                    app.push_action("Media", "Next track", true);
                    app.refresh_media_soon();
                }
            }
        }
        cx += size + 12.0;
    }

    let vol_w = (right_right - (cx + 30.0)).clamp(90.0, 168.0);
    let vol_r = Rect::from_min_size(pos2(right_right - vol_w, ctrl_y - 5.5), vec2(vol_w, 11.0));
    icons::draw(ui.painter(), Rect::from_center_size(pos2(vol_r.left() - 14.0, ctrl_y), vec2(14.0, 14.0)), Icon::Volume, t.text_secondary);
    let vol_resp = ui.interact(vol_r.expand(5.0), ui.id().with("music_vol"), Sense::click_and_drag());
    ui.painter().rect_filled(vol_r, 5.5, t.card_border);
    let vfill = (vol_r.width() * app.media.volume.clamp(0.0, 1.0)).max(vol_r.height());
    ui.painter().rect_filled(Rect::from_min_size(vol_r.min, vec2(vfill, vol_r.height())), 5.5, eq_col);
    if (vol_resp.dragged() || vol_resp.clicked())
        && let Some(p) = vol_resp.interact_pointer_pos()
    {
        let v = ((p.x - vol_r.left()) / vol_r.width()).clamp(0.0, 1.0);
        app.media.volume = v;
        let _ = urnav_core::tools::media_set_volume(v);
        app.trigger_osd(OsdKind::CircularVolume, "Volume", v);
    }
}

fn draw_rotating_textured_disc(painter: &egui::Painter, center: egui::Pos2, radius: f32, angle: f32, tex: TextureId) {
    let segs = 48usize;
    let mut mesh = Mesh::with_texture(tex);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: pos2(0.5, 0.5),
        color: Color32::WHITE,
    });
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * TAU;
        let screen_a = a + angle;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pos2(center.x + screen_a.cos() * radius, center.y + screen_a.sin() * radius),
            uv: pos2(0.5 + a.cos() * 0.5, 0.5 + a.sin() * 0.5),
            color: Color32::WHITE,
        });
    }
    for i in 0..segs {
        mesh.add_triangle(0, 1 + i as u32, 1 + ((i + 1) % segs) as u32);
    }
    painter.add(Shape::mesh(mesh));
    // Subtle pressed picture-disc outer groove bevel
    painter.circle_stroke(center, radius * 0.94, Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34)));
    painter.circle_stroke(center, radius, Stroke::new(1.2_f32, Color32::from_rgb(56, 64, 78)));
}

fn draw_rotating_vinyl_fallback(painter: &egui::Painter, center: egui::Pos2, radius: f32, angle: f32, bleed: Color32) {
    let base_dark = blend_rgb(Color32::from_rgb(13, 16, 22), bleed, 0.24);
    let sheen = blend_rgb(base_dark, Color32::WHITE, 0.22);
    painter.circle_filled(center, radius, base_dark);
    for frac in [0.90, 0.78, 0.66, 0.54] {
        painter.circle_stroke(center, radius * frac, Stroke::new(0.8_f32, blend_rgb(base_dark, Color32::WHITE, 0.14)));
    }
    // Rotating specular glint arcs so motion is clearly visible even without artwork
    for offset in [0.0_f32, std::f32::consts::PI] {
        draw_arc(painter, center, radius * 0.76, angle + offset, 0.62, 5.0, sheen);
        draw_arc(painter, center, radius * 0.56, angle + offset + 0.22, 0.45, 2.5, blend_rgb(bleed, Color32::WHITE, 0.30));
    }
    // Center vinyl label disc tinted to album accent
    painter.circle_filled(center, radius * 0.36, bleed);
    painter.circle_stroke(center, radius, Stroke::new(1.2_f32, blend_rgb(base_dark, bleed, 0.55)));
}

/// Multi-ring quadratic-falloff opaque-blended radial gradient mesh (zero non-sRGB alpha blowout).
pub fn draw_smooth_radial_glow(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    base_bg: Color32,
    tint: Color32,
    peak_strength: f32,
) {
    let segs = 48usize;
    let rings = 6usize;
    let mut mesh = Mesh::default();
    let c0 = blend_rgb(base_bg, tint, peak_strength.clamp(0.0, 0.55));
    mesh.colored_vertex(center, c0);
    for r_i in 1..=rings {
        let t = r_i as f32 / rings as f32;
        let rad = radius * t;
        let falloff = (1.0 - t) * (1.0 - t);
        let col = blend_rgb(base_bg, tint, (peak_strength * falloff).clamp(0.0, 0.55));
        for s in 0..segs {
            let ang = (s as f32 / segs as f32) * TAU;
            mesh.colored_vertex(pos2(center.x + ang.cos() * rad, center.y + ang.sin() * rad), col);
        }
    }
    for s in 0..segs {
        let next = (s + 1) % segs;
        mesh.add_triangle(0, 1 + s as u32, 1 + next as u32);
    }
    for r_i in 1..rings {
        let inner_base = 1 + (r_i - 1) * segs;
        let outer_base = 1 + r_i * segs;
        for s in 0..segs {
            let next = (s + 1) % segs;
            let i0 = (inner_base + s) as u32;
            let i1 = (inner_base + next) as u32;
            let o0 = (outer_base + s) as u32;
            let o1 = (outer_base + next) as u32;
            mesh.add_triangle(i0, o0, o1);
            mesh.add_triangle(i0, o1, i1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn fmt_secs(secs: f32) -> String {
    let s = secs.max(0.0).floor() as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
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
