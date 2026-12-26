//! Atoll `NotchClipboardView`: search bar (`28px`, r=`9`), segmented filter pills,
//! frosted 2-column cards with colored type badges (`34×34`, r=`9`), copy/pin/delete actions.

use egui::{Align, Color32, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use urnav_core::tools::ClipboardKind;

use crate::icons::{self, Icon};
use crate::state::IslandApp;
use crate::theme::ThemeTokens;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(16.0, 8.0));

    // Row 1: Search bar + Segmented filter tabs
    let search_w = 240.0;
    let search_rect = Rect::from_min_size(inner.min, vec2(search_w, 28.0));
    ui.painter().rect_filled(search_rect, 9.0, t.input_bg);
    ui.painter().rect_stroke(search_rect, 9.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let s_inner = Rect::from_min_max(
        pos2(search_rect.left() + 10.0, search_rect.top() + 3.0),
        pos2(search_rect.right() - 8.0, search_rect.bottom() - 3.0),
    );
    let mut s_ui = ui.new_child(egui::UiBuilder::new().max_rect(s_inner).layout(Layout::left_to_right(Align::Center)));
    s_ui.add(
        egui::TextEdit::singleline(&mut app.clipboard_query)
            .desired_width(s_inner.width())
            .frame(false)
            .text_color(t.text_primary)
            .hint_text(RichText::new("Search clipboard...").size(11.5).color(t.text_muted)),
    );

    // Segmented tabs
    let tabs = ["All", "Text", "URL", "Code", "File"];
    let seg_rect = Rect::from_min_size(pos2(search_rect.right() + 12.0, inner.top()), vec2(inner.width() - search_w - 12.0, 28.0));
    ui.painter().rect_filled(seg_rect, 9.0, t.card_bg);
    let tw = (seg_rect.width() - 4.0) / tabs.len() as f32;
    for (i, label) in tabs.iter().enumerate() {
        let tr = Rect::from_min_size(pos2(seg_rect.left() + 2.0 + i as f32 * tw, seg_rect.top() + 2.0), vec2(tw, 24.0));
        let resp = ui.interact(tr, ui.id().with(("cb_seg", i)), Sense::click());
        let active = app.clipboard_filter == i;
        if active {
            ui.painter().rect_filled(tr, 7.0, t.accent_soft);
        } else if resp.hovered() {
            ui.painter().rect_filled(tr, 7.0, t.card_bg_hover);
        }
        ui.painter().text(
            tr.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            egui::FontId::proportional(11.0),
            if active { t.accent } else { t.text_secondary },
        );
        if resp.clicked() {
            app.clipboard_filter = i;
        }
    }

    // Row 2: 2-column frosted clipboard cards
    let query = app.clipboard_query.to_ascii_lowercase();
    let filter_kind = match app.clipboard_filter {
        1 => Some(ClipboardKind::Text),
        2 => Some(ClipboardKind::Url),
        3 => Some(ClipboardKind::Code),
        4 => Some(ClipboardKind::File),
        _ => None,
    };

    let filtered: Vec<usize> = app
        .clipboard
        .items
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            (filter_kind.is_none() || filter_kind == Some(e.kind))
                && (query.is_empty() || e.content.to_ascii_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .take(6)
        .collect();

    let grid_top = search_rect.bottom() + 10.0;
    if filtered.is_empty() {
        let empty_center = pos2(inner.center().x, grid_top + 74.0);
        ui.painter().circle_filled(empty_center, 26.0, t.card_bg);
        icons::draw(ui.painter(), Rect::from_center_size(empty_center, vec2(26.0, 26.0)), Icon::Clipboard, t.text_muted);
        ui.painter().text(pos2(empty_center.x, empty_center.y + 38.0), egui::Align2::CENTER_CENTER, "No matching clipboard cards", egui::FontId::proportional(12.5), t.text_secondary);
        return;
    }

    let col_gap = 10.0;
    let row_gap = 8.0;
    let card_w = (inner.width() - col_gap) * 0.5;
    let card_h = 54.0;
    let mut copy_idx = None;
    let mut pin_idx = None;
    let mut del_idx = None;

    for (slot, &idx) in filtered.iter().enumerate() {
        let col = slot % 2;
        let row = slot / 2;
        let cr = Rect::from_min_size(
            pos2(inner.left() + col as f32 * (card_w + col_gap), grid_top + row as f32 * (card_h + row_gap)),
            vec2(card_w, card_h),
        );
        let resp = ui.interact(cr, ui.id().with(("cb_card", app.clipboard.items[idx].id)), Sense::click());
        let item = &app.clipboard.items[idx];
        let badge_color = match item.kind {
            ClipboardKind::Url => Color32::from_rgb(89, 143, 235),
            ClipboardKind::File => Color32::from_rgb(235, 168, 76),
            ClipboardKind::Code => Color32::from_rgb(168, 122, 230),
            ClipboardKind::Text => Color32::from_rgb(92, 184, 158),
        };
        ui.painter().rect_filled(cr, 12.0, if resp.hovered() { t.card_bg_hover } else { t.card_bg });
        ui.painter().rect_stroke(
            cr,
            12.0,
            Stroke::new(0.85_f32, if item.pinned { t.accent } else if resp.hovered() { t.card_border_hover } else { t.card_border }),
            egui::StrokeKind::Inside,
        );

        let badge = Rect::from_min_size(pos2(cr.left() + 10.0, cr.center().y - 17.0), vec2(34.0, 34.0));
        ui.painter().rect_filled(badge, 9.0, Color32::from_rgba_unmultiplied(badge_color.r(), badge_color.g(), badge_color.b(), 44));
        ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, item.kind.label(), egui::FontId::monospace(8.5), badge_color);

        let preview: String = item.content.replace('\n', " ").chars().take(28).collect();
        ui.painter().text(pos2(badge.right() + 9.0, cr.center().y - 7.0), egui::Align2::LEFT_CENTER, preview, egui::FontId::proportional(11.8), t.text_primary);
        ui.painter().text(pos2(badge.right() + 9.0, cr.center().y + 9.0), egui::Align2::LEFT_CENTER, format!("{} · {}", item.kind.label(), item.timestamp), egui::FontId::monospace(9.5), t.text_muted);

        // Quick actions on right
        let pin_r = Rect::from_center_size(pos2(cr.right() - 40.0, cr.center().y), vec2(20.0, 20.0));
        let del_r = Rect::from_center_size(pos2(cr.right() - 16.0, cr.center().y), vec2(20.0, 20.0));
        let pin_resp = ui.interact(pin_r, ui.id().with(("cb_pin", item.id)), Sense::click());
        let del_resp = ui.interact(del_r, ui.id().with(("cb_del", item.id)), Sense::click());
        icons::draw(ui.painter(), pin_r.shrink(3.0), Icon::Pin, if item.pinned { t.accent } else { t.text_muted });
        icons::draw(ui.painter(), del_r.shrink(3.0), Icon::Trash, if del_resp.hovered() { t.red } else { t.text_muted });

        if pin_resp.clicked() {
            pin_idx = Some(idx);
        } else if del_resp.clicked() {
            del_idx = Some(idx);
        } else if resp.clicked() {
            copy_idx = Some(idx);
        }
    }

    if let Some(i) = pin_idx {
        app.clipboard.items[i].pinned = !app.clipboard.items[i].pinned;
    }
    if let Some(i) = del_idx {
        app.clipboard.items.remove(i);
    }
    if let Some(i) = copy_idx {
        let text = app.clipboard.items[i].content.clone();
        match app.clipboard.copy_to_system(&text) {
            Ok(()) => app.show_toast("Copied card to clipboard", false),
            Err(e) => app.show_toast(e, true),
        }
    }
}
