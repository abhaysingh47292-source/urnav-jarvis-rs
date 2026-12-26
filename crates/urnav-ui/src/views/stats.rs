//! Upgraded Live Stats tab:
//! - Animated glowing arc gauges (`cpu_gauge`, `ram_gauge`, `gpu_gauge`) with real temp & GHz
//! - 3 real scrolling 60-second area/sparkline charts (CPU Load, Disk I/O, Network)
//! - Top 3 CPU/RAM Processes strip along the bottom

use egui::{Color32, Pos2, Rect, Stroke, Ui, pos2, vec2};

use crate::state::IslandApp;
use crate::theme::{ThemeTokens, blend_rgb};

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(14.0, 8.0));
    let snap = &app.telemetry.snapshot;

    let gap = 8.0;
    let top_h = 98.0;
    let w3 = (inner.width() - gap * 2.0) / 3.0;

    let cpu_card = Rect::from_min_size(inner.min, vec2(w3, top_h));
    let ram_card = Rect::from_min_size(pos2(cpu_card.right() + gap, inner.top()), vec2(w3, top_h));
    let gpu_card = Rect::from_min_size(pos2(ram_card.right() + gap, inner.top()), vec2(w3, top_h));

    let cpu_sub = match (snap.cpu_temp_c, snap.cpu_freq_ghz) {
        (Some(c), Some(g)) => format!("{c:.0}°C · {g:.1}GHz"),
        (Some(c), None) => format!("{c:.0}°C"),
        (None, Some(g)) => format!("{g:.1} GHz"),
        (None, None) => "CPU Load".into(),
    };
    let gpu_sub = snap
        .gpu_temp_c
        .map(|c| format!("AMD · {c:.0}°C"))
        .unwrap_or_else(|| "AMD / DRM".into());

    draw_gauge_card(
        ui,
        cpu_card,
        t,
        "CPU",
        &cpu_sub,
        app.cpu_gauge.value,
        t.blue,
        &format!("{:.0}%", snap.cpu_percent),
    );
    draw_gauge_card(
        ui,
        ram_card,
        t,
        "Memory",
        &format!("{:.1}/{:.0} GB", snap.ram_used_gb, snap.ram_total_gb),
        app.ram_gauge.value,
        t.green,
        &format!("{:.0}%", snap.ram_percent),
    );
    draw_gauge_card(
        ui,
        gpu_card,
        t,
        "GPU",
        &gpu_sub,
        app.gpu_gauge.value,
        t.purple,
        &format!("{:.0}%", snap.gpu_percent),
    );

    // Row 2: 3 Scrolling 60s Area Charts (CPU Load, Disk I/O, Network)
    let chart_y = cpu_card.bottom() + gap;
    let proc_h = 34.0;
    let chart_h = (inner.bottom() - chart_y - proc_h - gap).max(74.0);
    let cpu_chart = Rect::from_min_size(pos2(inner.left(), chart_y), vec2(w3, chart_h));
    let disk_chart = Rect::from_min_size(pos2(cpu_chart.right() + gap, chart_y), vec2(w3, chart_h));
    let net_chart = Rect::from_min_size(pos2(disk_chart.right() + gap, chart_y), vec2(w3, chart_h));

    let cpu_hist: Vec<f32> = snap.cpu_history.iter().copied().collect();
    draw_single_area_card(ui, cpu_chart, t, "CPU 60s", &format!("{:.0}%", snap.cpu_percent), &cpu_hist, t.blue);

    let disk_r: Vec<f32> = snap.disk_read_history.iter().copied().collect();
    let disk_w: Vec<f32> = snap.disk_write_history.iter().copied().collect();
    draw_dual_timeline_card(
        ui,
        disk_chart,
        t,
        "Disk I/O",
        &format!("R {:.0}", snap.disk_read_kbs),
        &format!("W {:.0}", snap.disk_write_kbs),
        &disk_r,
        &disk_w,
        t.teal,
        t.yellow,
    );

    let net_d: Vec<f32> = snap.net_down_history.iter().copied().collect();
    let net_u: Vec<f32> = snap.net_up_history.iter().copied().collect();
    draw_dual_timeline_card(
        ui,
        net_chart,
        t,
        "Network",
        &format!("D {:.0}", snap.net_down_kbs),
        &format!("U {:.0}", snap.net_up_kbs),
        &net_d,
        &net_u,
        t.orange,
        t.red,
    );

    // Row 3: Top 3 Processes Strip
    let proc_rect = Rect::from_min_size(pos2(inner.left(), inner.bottom() - proc_h), vec2(inner.width(), proc_h));
    ui.painter().rect_filled(proc_rect, 10.0, t.card_bg);
    ui.painter().rect_stroke(proc_rect, 10.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    ui.painter().text(
        pos2(proc_rect.left() + 12.0, proc_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "TOP",
        egui::FontId::monospace(9.0),
        t.accent,
    );
    let slot_w = (proc_rect.width() - 56.0) / 3.0;
    for i in 0..3 {
        let sx = proc_rect.left() + 48.0 + i as f32 * slot_w;
        if let Some(proc) = snap.top_procs.get(i) {
            let short = if proc.name.chars().count() > 14 {
                format!("{}…", proc.name.chars().take(13).collect::<String>())
            } else {
                proc.name.clone()
            };
            ui.painter().text(
                pos2(sx, proc_rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{short}  {:.1}% · {:.0}M", proc.cpu_pct, proc.ram_mb),
                egui::FontId::monospace(9.4),
                if i == 0 { t.text_primary } else { t.text_secondary },
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gauge_card(
    ui: &mut Ui,
    rect: Rect,
    t: &ThemeTokens,
    title: &str,
    subtitle: &str,
    fraction: f32,
    tint: Color32,
    center_label: &str,
) {
    ui.painter().rect_filled(rect, 12.0, t.card_bg);
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let cx = rect.left() + 44.0;
    let cy = rect.center().y;
    let radius = 28.0;
    let stroke_w = 6.5;
    let track_col = if t.is_light {
        Color32::from_rgb(228, 221, 211)
    } else {
        Color32::from_rgb(42, 47, 58)
    };

    draw_arc(ui.painter(), pos2(cx, cy), radius, 0.0, std::f32::consts::TAU, stroke_w, track_col);
    let sweep = fraction.clamp(0.02, 1.0) * std::f32::consts::TAU;
    let start = -std::f32::consts::FRAC_PI_2;
    // Soft glowing outer halo stroke (opaque-blended to avoid non-sRGB blowout)
    let halo = blend_rgb(t.card_bg, tint, 0.36);
    draw_arc(ui.painter(), pos2(cx, cy), radius, start, sweep, stroke_w + 5.0, halo);
    draw_arc(ui.painter(), pos2(cx, cy), radius, start, sweep, stroke_w, tint);

    ui.painter().text(pos2(cx, cy), egui::Align2::CENTER_CENTER, center_label, egui::FontId::monospace(13.0), t.text_primary);

    let tx = cx + radius + 14.0;
    ui.painter().text(pos2(tx, cy - 10.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(13.0), t.text_primary);
    ui.painter().text(pos2(tx, cy + 10.0), egui::Align2::LEFT_CENTER, subtitle, egui::FontId::monospace(9.8), t.text_secondary);
}

fn draw_single_area_card(
    ui: &mut Ui,
    rect: Rect,
    t: &ThemeTokens,
    title: &str,
    stat: &str,
    series: &[f32],
    color: Color32,
) {
    ui.painter().rect_filled(rect, 12.0, t.card_bg);
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    ui.painter().text(pos2(rect.left() + 10.0, rect.top() + 13.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(11.0), t.text_primary);
    ui.painter().text(pos2(rect.right() - 10.0, rect.top() + 13.0), egui::Align2::RIGHT_CENTER, stat, egui::FontId::monospace(9.2), color);

    let graph = Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 26.0), pos2(rect.right() - 8.0, rect.bottom() - 8.0));
    draw_series(ui.painter(), graph.min, graph.size(), series, color, false, t.card_bg);
}

#[allow(clippy::too_many_arguments)]
fn draw_dual_timeline_card(
    ui: &mut Ui,
    rect: Rect,
    t: &ThemeTokens,
    title: &str,
    a_label: &str,
    b_label: &str,
    series_a: &[f32],
    series_b: &[f32],
    color_a: Color32,
    color_b: Color32,
) {
    ui.painter().rect_filled(rect, 12.0, t.card_bg);
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    ui.painter().text(pos2(rect.left() + 10.0, rect.top() + 13.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(11.0), t.text_primary);
    ui.painter().text(pos2(rect.right() - 10.0, rect.top() + 13.0), egui::Align2::RIGHT_CENTER, format!("{a_label} · {b_label}"), egui::FontId::monospace(8.8), t.text_secondary);

    let graph = Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 26.0), pos2(rect.right() - 8.0, rect.bottom() - 8.0));
    let mid_y = graph.center().y;
    ui.painter().line_segment(
        [pos2(graph.left(), mid_y), pos2(graph.right(), mid_y)],
        Stroke::new(0.75_f32, t.card_border),
    );
    draw_series(ui.painter(), graph.min, vec2(graph.width(), graph.height() * 0.45), series_a, color_a, false, t.card_bg);
    draw_series(ui.painter(), pos2(graph.left(), mid_y + 2.0), vec2(graph.width(), graph.height() * 0.45), series_b, color_b, true, t.card_bg);
}

fn draw_series(painter: &egui::Painter, origin: Pos2, size: egui::Vec2, values: &[f32], color: Color32, flip_down: bool, card_bg: Color32) {
    if values.len() < 2 {
        return;
    }
    let n = (values.len() - 1) as f32;
    let mut pts = Vec::with_capacity(values.len());
    for (i, &v) in values.iter().enumerate() {
        let x = origin.x + (i as f32 / n) * size.x;
        let vv = v.clamp(0.04, 1.0);
        let y = if flip_down {
            origin.y + vv * size.y
        } else {
            origin.y + size.y * (1.0 - vv)
        };
        pts.push(pos2(x, y));
    }
    let fill = blend_rgb(card_bg, color, 0.25);
    let base_y = if flip_down { origin.y } else { origin.y + size.y };
    let mut poly = pts.clone();
    poly.push(pos2(origin.x + size.x, base_y));
    poly.push(pos2(origin.x, base_y));
    painter.add(egui::Shape::convex_polygon(poly, fill, Stroke::NONE));
    painter.add(egui::Shape::line(pts, Stroke::new(1.6_f32, color)));
}

pub fn draw_arc(painter: &egui::Painter, center: Pos2, radius: f32, start: f32, sweep: f32, width: f32, color: Color32) {
    let steps = ((sweep.abs() * 26.0) as usize).max(8);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + sweep * (i as f32 / steps as f32);
        pts.push(pos2(center.x + a.cos() * radius, center.y + a.sin() * radius));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(width, color)));
}
