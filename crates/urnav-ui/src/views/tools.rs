//! Atoll Tools / Shelf Hub:
//! Sub-tabs for **Notes**, **Mini Terminal** (gated by Freefall safety rules!),
//! **Color Picker** (dual-border circle swatches + HEX/RGB copy), and **Shelf**
//! (dashed drop zone + File Intelligence 5-section summary trigger).

use std::path::PathBuf;

use egui::{Align, Color32, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::state::{IslandApp, ToolSubTab};
use crate::theme::ThemeTokens;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(14.0, 8.0));

    // Sub-tab segmented switcher
    let pill_bar = Rect::from_min_size(inner.min, vec2(320.0, 26.0));
    ui.painter().rect_filled(pill_bar, 13.0, t.card_bg);
    let sw = (pill_bar.width() - 4.0) / ToolSubTab::ALL.len() as f32;
    for (i, sub) in ToolSubTab::ALL.iter().enumerate() {
        let sr = Rect::from_min_size(pos2(pill_bar.left() + 2.0 + i as f32 * sw, pill_bar.top() + 2.0), vec2(sw, 22.0));
        let r = ui.interact(sr, ui.id().with(("tool_sub", i)), Sense::click());
        let active = app.tool_tab == *sub;
        if active {
            ui.painter().rect_filled(sr, 11.0, t.accent_soft);
        } else if r.hovered() {
            ui.painter().rect_filled(sr, 11.0, t.card_bg_hover);
        }
        ui.painter().text(sr.center(), egui::Align2::CENTER_CENTER, sub.label(), egui::FontId::proportional(11.0), if active { t.accent } else { t.text_secondary });
        if r.clicked() {
            app.tool_tab = *sub;
        }
    }

    let body = Rect::from_min_max(pos2(inner.left(), pill_bar.bottom() + 10.0), inner.max);
    match app.tool_tab {
        ToolSubTab::Notes => render_notes(ui, app, t, body),
        ToolSubTab::Terminal => render_terminal(ui, app, t, body),
        ToolSubTab::ColorPicker => render_color_picker(ui, app, t, body),
        ToolSubTab::Shelf => render_shelf(ui, app, t, body),
    }
}

fn render_notes(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let gap = 10.0;
    let list_w = rect.width() * 0.40;
    let list_r = Rect::from_min_size(rect.min, vec2(list_w, rect.height()));
    let edit_r = Rect::from_min_size(pos2(list_r.right() + gap, rect.top()), vec2(rect.width() - list_w - gap, rect.height()));

    for (i, note) in app.notes.iter().enumerate().take(3) {
        let nr = Rect::from_min_size(pos2(list_r.left(), list_r.top() + i as f32 * 56.0), vec2(list_w, 48.0));
        let r = ui.interact(nr, ui.id().with(("note_row", note.id)), Sense::click());
        let active = app.active_note_idx == i;
        ui.painter().rect_filled(nr, 12.0, if active || r.hovered() { t.card_bg_hover } else { t.card_bg });
        ui.painter().rect_stroke(nr, 12.0, Stroke::new(0.75_f32, if active { note.color } else { t.card_border }), egui::StrokeKind::Inside);
        // 3px colored left indicator bar (Atoll NoteRow)
        ui.painter().rect_filled(Rect::from_min_size(pos2(nr.left() + 8.0, nr.top() + 9.0), vec2(3.5, nr.height() - 18.0)), 2.0, note.color);
        ui.painter().text(pos2(nr.left() + 19.0, nr.top() + 16.0), egui::Align2::LEFT_CENTER, &note.title, egui::FontId::proportional(12.0), t.text_primary);
        let snip: String = note.body.chars().take(28).collect();
        ui.painter().text(pos2(nr.left() + 19.0, nr.top() + 33.0), egui::Align2::LEFT_CENTER, snip, egui::FontId::proportional(10.0), t.text_secondary);
        if r.clicked() {
            app.active_note_idx = i;
        }
    }

    // Editor panel
    ui.painter().rect_filled(edit_r, 12.0, t.card_bg);
    ui.painter().rect_stroke(edit_r, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);
    if let Some(note) = app.notes.get_mut(app.active_note_idx) {
        let header_r = Rect::from_min_size(pos2(edit_r.left() + 12.0, edit_r.top() + 8.0), vec2(edit_r.width() - 24.0, 22.0));
        ui.painter().text(pos2(header_r.left(), header_r.center().y), egui::Align2::LEFT_CENTER, &note.title, egui::FontId::proportional(13.5), t.text_primary);
        ui.painter().text(pos2(header_r.right(), header_r.center().y), egui::Align2::RIGHT_CENTER, format!("{} chars", note.body.len()), egui::FontId::monospace(9.5), t.text_muted);

        let text_r = Rect::from_min_max(pos2(edit_r.left() + 12.0, edit_r.top() + 36.0), pos2(edit_r.right() - 12.0, edit_r.bottom() - 10.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_r));
        child.add(
            egui::TextEdit::multiline(&mut note.body)
                .desired_width(text_r.width())
                .desired_rows(5)
                .frame(false)
                .text_color(t.text_primary),
        );
    }
}

fn render_terminal(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    // Atoll NotchTerminalView: dark recessed bottom-rounded inner console
    let term_bg = if t.is_light { Color32::from_rgb(28, 25, 22) } else { Color32::from_rgb(8, 10, 14) };
    ui.painter().rect_filled(rect, 12.0, term_bg);
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let out_r = Rect::from_min_max(pos2(rect.left() + 12.0, rect.top() + 10.0), pos2(rect.right() - 12.0, rect.bottom() - 36.0));
    let mut o_ui = ui.new_child(egui::UiBuilder::new().max_rect(out_r));
    for (line, is_err) in app.terminal_lines.iter().rev().take(6).rev() {
        o_ui.label(
            RichText::new(line)
                .monospace()
                .size(11.0)
                .color(if *is_err { Color32::from_rgb(242, 92, 76) } else { Color32::from_rgb(218, 226, 238) }),
        );
    }

    let input_bar = Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 31.0), pos2(rect.right() - 10.0, rect.bottom() - 6.0));
    ui.painter().rect_filled(input_bar, 7.0, Color32::from_rgb(22, 26, 34));
    ui.painter().text(pos2(input_bar.left() + 8.0, input_bar.center().y), egui::Align2::LEFT_CENTER, "$", egui::FontId::monospace(11.5), t.accent);
    let te_r = Rect::from_min_max(pos2(input_bar.left() + 22.0, input_bar.top() + 2.0), pos2(input_bar.right() - 8.0, input_bar.bottom() - 2.0));
    let mut i_ui = ui.new_child(egui::UiBuilder::new().max_rect(te_r).layout(Layout::left_to_right(Align::Center)));
    let resp = i_ui.add(
        egui::TextEdit::singleline(&mut app.terminal_input)
            .desired_width(te_r.width())
            .frame(false)
            .font(egui::FontId::monospace(11.0))
            .text_color(Color32::from_rgb(245, 247, 250))
            .hint_text(RichText::new("Run gated shell command...").monospace().color(Color32::from_rgb(130, 141, 158))),
    );
    if resp.lost_focus() && i_ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let cmd = app.terminal_input.trim().to_string();
        app.terminal_input.clear();
        if !cmd.is_empty() {
            app.terminal_lines.push((format!("$ {cmd}"), false));
            match urnav_core::tools::run_gated_shell(&cmd, false) {
                Ok(out) => {
                    let first = if out.is_empty() { "(ok, no output)".into() } else { out };
                    app.terminal_lines.push((first, false));
                }
                Err(err) => {
                    if err.starts_with("CONFIRM_REQUIRED:") {
                        app.trigger_consent_capsule("Terminal Command", err.clone(), "CONFIRM", cmd);
                    }
                    app.terminal_lines.push((err, true));
                }
            }
        }
    }
}

fn render_color_picker(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let left_w = rect.width() * 0.56;
    let swatch_area = Rect::from_min_size(rect.min, vec2(left_w, rect.height()));
    let detail_r = Rect::from_min_size(pos2(swatch_area.right() + 14.0, rect.top()), vec2(rect.width() - left_w - 14.0, rect.height()));

    // 6-column circle swatch grid (32x32, dual border)
    let cols = 6;
    let gap = 14.0;
    for (i, &[r, g, b]) in app.color_swatches.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let center = pos2(swatch_area.left() + 20.0 + col as f32 * (32.0 + gap), swatch_area.top() + 34.0 + row as f32 * (32.0 + gap));
        let sr = Rect::from_center_size(center, vec2(34.0, 34.0));
        let resp = ui.interact(sr, ui.id().with(("swatch", i)), Sense::click());
        let color = Color32::from_rgb(r, g, b);
        let rad = if resp.hovered() || app.selected_swatch == i { 17.5 } else { 15.5 };
        ui.painter().circle_filled(center, rad, color);
        ui.painter().circle_stroke(center, rad, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 190)), );
        if app.selected_swatch == i {
            ui.painter().circle_stroke(center, rad + 3.0, Stroke::new(1.5_f32, t.accent));
        }
        if resp.clicked() {
            app.selected_swatch = i;
        }
    }

    // Detail inspector card
    let [r, g, b] = app.color_swatches.get(app.selected_swatch).copied().unwrap_or([255, 107, 0]);
    let sel = Color32::from_rgb(r, g, b);
    let hex = format!("#{r:02X}{g:02X}{b:02X}");
    ui.painter().rect_filled(detail_r, 12.0, t.card_bg);
    ui.painter().rect_stroke(detail_r, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let prev = Rect::from_min_size(pos2(detail_r.left() + 12.0, detail_r.top() + 12.0), vec2(detail_r.width() - 24.0, 62.0));
    ui.painter().rect_filled(prev, 9.0, sel);
    ui.painter().rect_stroke(prev, 9.0, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 190)), egui::StrokeKind::Inside);

    ui.painter().text(pos2(detail_r.left() + 14.0, prev.bottom() + 20.0), egui::Align2::LEFT_CENTER, &hex, egui::FontId::monospace(15.0), t.text_primary);
    ui.painter().text(pos2(detail_r.left() + 14.0, prev.bottom() + 39.0), egui::Align2::LEFT_CENTER, format!("RGB({r}, {g}, {b})"), egui::FontId::monospace(10.5), t.text_secondary);

    let copy_r = Rect::from_min_size(pos2(detail_r.right() - 78.0, prev.bottom() + 16.0), vec2(66.0, 26.0));
    let cr = ui.interact(copy_r, ui.id().with("copy_hex"), Sense::click());
    ui.painter().rect_filled(copy_r, 8.0, if cr.hovered() { t.accent_hover } else { t.accent });
    ui.painter().text(copy_r.center(), egui::Align2::CENTER_CENTER, "Copy", egui::FontId::proportional(11.0), t.on_accent);
    if cr.clicked() {
        let _ = app.clipboard.copy_to_system(&hex);
        app.show_toast(format!("Copied {hex}"), false);
    }
}

fn render_shelf(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    // Atoll ShelfView: dashed r=16 drop zone + item tiles + File Intelligence summary action
    ui.painter().rect_filled(rect, 16.0, Color32::from_rgba_unmultiplied(t.accent.r(), t.accent.g(), t.accent.b(), 14));
    ui.painter().rect_stroke(rect, 16.0, Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(t.accent.r(), t.accent.g(), t.accent.b(), 110)), egui::StrokeKind::Inside);

    let count = app.shelf_items.len().min(4);
    let tile_w = 132.0;
    let gap = 12.0;
    let mut summarize_target: Option<String> = None;

    for (i, item) in app.shelf_items.iter().enumerate().take(count) {
        let tr = Rect::from_min_size(pos2(rect.left() + 16.0 + i as f32 * (tile_w + gap), rect.top() + 18.0), vec2(tile_w, 128.0));
        let resp = ui.interact(tr, ui.id().with(("shelf_item", i)), Sense::click());
        ui.painter().rect_filled(tr, 12.0, if resp.hovered() { t.card_bg_hover } else { t.card_bg });
        ui.painter().rect_stroke(tr, 12.0, Stroke::new(0.75_f32, if resp.hovered() { t.accent } else { t.card_border }), egui::StrokeKind::Inside);

        let icon_box = Rect::from_center_size(pos2(tr.center().x, tr.top() + 42.0), vec2(52.0, 52.0));
        ui.painter().rect_filled(icon_box, 12.0, t.accent_soft);
        icons::draw(ui.painter(), icon_box.shrink(11.0), Icon::Folder, t.accent);

        ui.painter().text(pos2(tr.center().x, tr.top() + 86.0), egui::Align2::CENTER_CENTER, &item.title, egui::FontId::proportional(11.0), t.text_primary);
        ui.painter().text(pos2(tr.center().x, tr.top() + 104.0), egui::Align2::CENTER_CENTER, &item.subtitle, egui::FontId::proportional(9.5), t.text_muted);

        if resp.clicked() {
            summarize_target = item.path.clone();
        }
    }

    if let Some(p) = summarize_target {
        let vault = PathBuf::from(&app.config.tools.summaries_dir);
        match urnav_core::tools::summarize_file_to_vault(std::path::Path::new(&p), &vault) {
            Ok((out, _)) => app.show_toast(format!("Summary saved: {}", out.file_name().unwrap_or_default().to_string_lossy()), false),
            Err(e) => app.show_toast(e, true),
        }
    }
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 16.0),
        egui::Align2::CENTER_CENTER,
        "Click any shelf item to generate a 5-section File Intelligence brief in UrnavVault",
        egui::FontId::proportional(10.0),
        t.text_secondary,
    );
}
