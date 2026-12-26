//! Full In-App Settings Drawer rendered directly inside the Dynamic Island panel
//! (zero external window spawn dependency on Wayland!), plus an "Open Standalone Config"
//! button using `current_exe().with_file_name("urnav-config")`.

use egui::{Align, Color32, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use urnav_core::config::{
    AccentPreset, BrainStrategy, CloudProvider, ConsentMode, ExecutionMode, IslandStyle,
    PillPosition, ThemePreset,
};
use urnav_core::env_loader;

use crate::state::{HubTab, IslandApp, SettingsSection};
use crate::theme::ThemeTokens;

pub fn render(ui: &mut Ui, app: &mut IslandApp, t: &ThemeTokens, rect: Rect) {
    let inner = rect.shrink2(vec2(12.0, 6.0));
    let nav_w = 132.0;
    let nav_r = Rect::from_min_max(inner.min, pos2(inner.left() + nav_w, inner.bottom() - 34.0));
    ui.painter().rect_filled(nav_r, 12.0, t.card_bg);
    ui.painter().rect_stroke(nav_r, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    for (i, sec) in SettingsSection::ALL.iter().enumerate() {
        let sr = Rect::from_min_size(pos2(nav_r.left() + 8.0, nav_r.top() + 10.0 + i as f32 * 34.0), vec2(nav_r.width() - 16.0, 28.0));
        let resp = ui.interact(sr, ui.id().with(("inapp_set_nav", i)), Sense::click());
        let active = app.settings_section == *sec;
        if active {
            ui.painter().rect_filled(sr, 9.0, t.accent_soft);
        } else if resp.hovered() {
            ui.painter().rect_filled(sr, 9.0, t.card_bg_hover);
        }
        ui.painter().text(
            pos2(sr.left() + 11.0, sr.center().y),
            egui::Align2::LEFT_CENTER,
            sec.label(),
            egui::FontId::proportional(11.2),
            if active { t.accent } else { t.text_secondary },
        );
        if resp.clicked() {
            app.settings_section = *sec;
        }
    }

    // Back to Home button at bottom of sidebar
    let back_r = Rect::from_min_size(pos2(nav_r.left() + 8.0, nav_r.bottom() - 34.0), vec2(nav_r.width() - 16.0, 26.0));
    let back_resp = ui.interact(back_r, ui.id().with("inapp_set_back"), Sense::click());
    ui.painter().rect_filled(back_r, 8.0, if back_resp.hovered() { t.card_bg_hover } else { t.control_bg });
    ui.painter().text(back_r.center(), egui::Align2::CENTER_CENTER, "Back to Home", egui::FontId::proportional(10.5), t.text_primary);
    if back_resp.clicked() {
        app.select_tab(HubTab::Home);
    }

    // Main content card
    let content_r = Rect::from_min_max(pos2(nav_r.right() + 10.0, inner.top()), pos2(inner.right(), inner.bottom() - 34.0));
    ui.painter().rect_filled(content_r, 12.0, t.card_bg);
    ui.painter().rect_stroke(content_r, 12.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

    let form_r = content_r.shrink2(vec2(14.0, 10.0));
    let mut f_ui = ui.new_child(egui::UiBuilder::new().max_rect(form_r).layout(Layout::top_down(Align::Min)));
    f_ui.spacing_mut().item_spacing = vec2(6.0, 6.0);

    match app.settings_section {
        SettingsSection::Brain => {
            f_ui.label(RichText::new("API & Brain (Auto-detects gsk_, AQ./AIza, sk-or-, sk-ant-, sk-)").size(12.0).strong().color(t.text_primary));
            f_ui.horizontal_wrapped(|ui| {
                for s in BrainStrategy::ALL {
                    if pill_btn(ui, t, s.label(), app.config.brain.strategy == s) {
                        app.config.brain.strategy = s;
                    }
                }
            });
            f_ui.horizontal_wrapped(|ui| {
                for p in CloudProvider::ALL {
                    if pill_btn(ui, t, p.label(), app.config.brain.cloud_provider == p) {
                        app.config.brain.cloud_provider = p;
                    }
                }
            });
            let p = app.config.brain.cloud_provider;
            f_ui.horizontal(|ui| {
                ui.label(RichText::new("Key:").size(10.8).color(t.text_secondary));
                let resp = ui.add(
                    egui::TextEdit::singleline(app.config.brain.stored_key_mut(p))
                        .password(true)
                        .hint_text("Paste key or use .env / OS env")
                        .desired_width(225.0),
                );
                if resp.changed()
                    && let Some(det) = env_loader::detect_provider_from_key(app.config.brain.stored_key(p))
                    && det != p
                {
                    let val = app.config.brain.stored_key(p).to_string();
                    app.config.brain.cloud_provider = det;
                    *app.config.brain.stored_key_mut(det) = val;
                }
                if action_btn(ui, t, "Paste") {
                    app.paste_api_key_in_app();
                }
                if action_btn(ui, t, "Test Live") {
                    app.run_settings_live_test();
                }
            });
            let src = env_loader::resolve_api_key(app.config.brain.cloud_provider, &app.config)
                .map(|r| r.masked())
                .unwrap_or_else(|| "Not configured".into());
            f_ui.label(RichText::new(format!("Active source: {src}")).monospace().size(9.5).color(t.text_muted));
            f_ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Model:").size(10.8).color(t.text_secondary));
                ui.add(egui::TextEdit::singleline(app.config.brain.active_model_mut(app.config.brain.cloud_provider)).desired_width(205.0));
                match app.config.brain.cloud_provider {
                    CloudProvider::Gemini => {
                        for preset in ["gemini-3.5-flash-lite", "gemini-2.5-flash"] {
                            if pill_btn(ui, t, preset, app.config.brain.gemini_model == preset) {
                                app.config.brain.gemini_model = preset.into();
                            }
                        }
                    }
                    CloudProvider::Groq => {
                        for preset in ["llama-3.3-70b-versatile", "llama-3.1-8b-instant"] {
                            if pill_btn(ui, t, preset, app.config.brain.groq_model == preset) {
                                app.config.brain.groq_model = preset.into();
                            }
                        }
                    }
                    CloudProvider::OpenRouter => {
                        for (lbl, preset) in [
                            ("llama-3.3:free", "meta-llama/llama-3.3-70b-instruct:free"),
                            ("gemma-3:free", "google/gemma-3-27b-it:free"),
                            ("qwen3-coder:free", "qwen/qwen3-coder:free"),
                        ] {
                            if pill_btn(ui, t, lbl, app.config.brain.openrouter_model == preset) {
                                app.config.brain.openrouter_model = preset.into();
                            }
                        }
                    }
                    _ => {}
                }
            });
            if app.config.brain.cloud_provider == CloudProvider::Custom {
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Base URL:").size(10.8).color(t.text_secondary));
                    ui.add(egui::TextEdit::singleline(&mut app.config.brain.custom_base_url).desired_width(260.0));
                });
            }
            if let Some((ok, ref msg)) = app.settings_test_result {
                f_ui.label(
                    RichText::new(msg)
                        .monospace()
                        .size(9.5)
                        .color(if ok { t.green } else { t.red }),
                );
            }
            f_ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Local Ollama:").size(10.6).color(t.text_secondary));
                for (lbl, model) in [
                    ("qwen3:4b (2.5G)", "qwen3:4b"),
                    ("qwen3.5:9b", "qwen3.5:9b"),
                    ("gemma4:e4b (vision)", "gemma4:e4b"),
                ] {
                    if pill_btn(ui, t, lbl, app.config.brain.ollama_model == model) {
                        app.config.brain.ollama_model = model.into();
                    }
                }
                let btn_lbl = if app.ollama_pulling { "Pulling..." } else { "Download Best Local Model" };
                if action_btn(ui, t, btn_lbl) {
                    let m = if app.config.brain.ollama_model.trim().is_empty() {
                        "qwen3:4b".to_string()
                    } else {
                        app.config.brain.ollama_model.clone()
                    };
                    app.start_ollama_pull(&m);
                }
            });
            if let Some((ok, ref msg)) = app.ollama_pull_status {
                f_ui.label(
                    RichText::new(msg)
                        .monospace()
                        .size(9.4)
                        .color(if ok { t.accent } else { t.yellow }),
                );
            }
        }
        SettingsSection::Execution => {
            f_ui.label(RichText::new("Execution & Freefall Bypass").size(12.5).strong().color(t.text_primary));
            f_ui.horizontal(|ui| {
                ui.label(RichText::new("Mode:").size(11.2).color(t.text_secondary));
                if pill_btn(ui, t, "LIVE", app.config.automation.execution_mode == ExecutionMode::Live) {
                    app.config.automation.execution_mode = ExecutionMode::Live;
                }
                if pill_btn(ui, t, "DRY-RUN", app.config.automation.execution_mode == ExecutionMode::DryRun) {
                    app.config.automation.execution_mode = ExecutionMode::DryRun;
                }
            });
            f_ui.horizontal(|ui| {
                ui.label(RichText::new("Policy:").size(11.2).color(t.text_secondary));
                for cm in ConsentMode::ALL {
                    if pill_btn(ui, t, cm.label(), app.config.automation.consent_mode == cm) {
                        app.config.automation.consent_mode = cm;
                    }
                }
            });
            f_ui.label(RichText::new(app.config.automation.consent_mode.description()).size(10.2).color(t.text_muted));
            f_ui.checkbox(&mut app.config.automation.own_window_exclusion, "Exclude Urnav window from captures & AT-SPI / UIA");
            f_ui.checkbox(&mut app.config.automation.hide_password_managers, "Black out password manager windows");
            f_ui.horizontal(|ui| {
                ui.label(RichText::new("WS Port:").size(11.0).color(t.text_secondary));
                ui.add(egui::DragValue::new(&mut app.config.automation.ws_port).range(1024..=65530));
                ui.checkbox(&mut app.config.automation.auto_port_fallback, "Auto-fallback (up to +15)");
            });
        }
        SettingsSection::BarWindow => {
            f_ui.label(RichText::new("Bar Geometry, Position & Hover").size(12.5).strong().color(t.text_primary));
            f_ui.horizontal(|ui| {
                for pos in PillPosition::ALL {
                    if pill_btn(ui, t, pos.label(), app.config.appearance.pill_position == pos) {
                        app.config.appearance.pill_position = pos;
                    }
                }
            });
            f_ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut app.config.appearance.bar_width_pt, 580.0..=840.0).text("Width"));
                ui.add(egui::Slider::new(&mut app.config.appearance.bar_height_pt, 220.0..=390.0).text("Height"));
            });
            f_ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut app.config.appearance.offset_x_pt, -300.0..=300.0).text("Offset X"));
                ui.add(egui::Slider::new(&mut app.config.appearance.offset_y_pt, 0.0..=64.0).text("Offset Y"));
            });
            f_ui.horizontal(|ui| {
                ui.checkbox(&mut app.config.appearance.expand_on_hover, "Expand on Hover");
                ui.add(egui::Slider::new(&mut app.config.appearance.hover_delay_ms, 50..=900).text("Enter ms"));
                ui.add(egui::Slider::new(&mut app.config.appearance.hover_leave_delay_ms, 100..=1500).text("Leave ms"));
            });
            f_ui.horizontal(|ui| {
                ui.checkbox(&mut app.config.appearance.pinned_open, "Pin open");
                ui.checkbox(&mut app.config.appearance.auto_hide, "Auto-hide peek");
                ui.label(RichText::new("Monitor:").size(10.8).color(t.text_secondary));
                ui.add(egui::DragValue::new(&mut app.config.appearance.monitor_index).range(0..=5));
            });
            f_ui.horizontal(|ui| {
                ui.label(RichText::new("Weather City:").size(10.8).color(t.text_secondary));
                ui.add(
                    egui::TextEdit::singleline(&mut app.config.tools.weather_city)
                        .hint_text("Auto (IP) or e.g. Tokyo, London")
                        .desired_width(210.0),
                );
                if action_btn(ui, t, "Refresh Weather") {
                    app.fetch_weather_now();
                }
            });
        }
        SettingsSection::Appearance => {
            f_ui.label(RichText::new("Liquid Glass, Themes & Motion").size(12.5).strong().color(t.text_primary));
            f_ui.horizontal_wrapped(|ui| {
                for preset in ThemePreset::ALL {
                    if pill_btn(ui, t, preset.label(), app.config.appearance.theme == preset) {
                        app.config.appearance.theme = preset;
                    }
                }
            });
            f_ui.horizontal_wrapped(|ui| {
                for acc in AccentPreset::ALL {
                    if pill_btn(ui, t, acc.label(), app.config.appearance.accent == acc) {
                        app.config.appearance.accent = acc;
                    }
                }
                if pill_btn(ui, t, "Notch", app.config.appearance.island_style == IslandStyle::Notch) {
                    app.config.appearance.island_style = IslandStyle::Notch;
                }
                if pill_btn(ui, t, "Pill", app.config.appearance.island_style == IslandStyle::Pill) {
                    app.config.appearance.island_style = IslandStyle::Pill;
                }
            });
            f_ui.spacing_mut().slider_width = 96.0;
            f_ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut app.config.appearance.blur_intensity, 0.0..=1.0).text("Blur"));
                ui.add(egui::Slider::new(&mut app.config.appearance.glass_opacity, 0.42..=0.98).text("Opacity"));
            });
            f_ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut app.config.appearance.specular_rim, 0.0..=1.5).text("Rim"));
                ui.add(egui::Slider::new(&mut app.config.appearance.corner_radius_pt, 10.0..=32.0).text("Radius"));
            });
            f_ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut app.config.appearance.animation_speed, 0.5..=2.0).text("Speed"));
                ui.checkbox(&mut app.config.appearance.reduce_motion, "Reduce motion");
            });
            f_ui.horizontal(|ui| {
                ui.checkbox(&mut app.config.appearance.edge_lighting, "Edge Lighting");
                ui.add(egui::Slider::new(&mut app.config.appearance.edge_light_intensity, 0.0..=1.5).text("Intensity"));
            });
            // Live 2-color Dynamic Wallpaper swatch strip confirming extracted Main + Accent
            f_ui.horizontal(|ui| {
                let pal = &app.wallpaper_watcher.palette;
                let mc = Color32::from_rgb(pal.main_rgb[0], pal.main_rgb[1], pal.main_rgb[2]);
                let ac = Color32::from_rgb(pal.accent_rgb[0], pal.accent_rgb[1], pal.accent_rgb[2]);
                let (m_rect, _) = ui.allocate_exact_size(vec2(18.0, 14.0), Sense::hover());
                ui.painter().rect_filled(m_rect, 4.0, mc);
                ui.painter().rect_stroke(m_rect, 4.0, Stroke::new(0.8_f32, t.card_border_hover), egui::StrokeKind::Inside);
                ui.label(
                    RichText::new(format!("Main #{:02X}{:02X}{:02X}", pal.main_rgb[0], pal.main_rgb[1], pal.main_rgb[2]))
                        .monospace()
                        .size(9.4)
                        .color(t.text_secondary),
                );
                let (a_rect, _) = ui.allocate_exact_size(vec2(18.0, 14.0), Sense::hover());
                ui.painter().rect_filled(a_rect, 4.0, ac);
                ui.painter().rect_stroke(a_rect, 4.0, Stroke::new(0.8_f32, t.card_border_hover), egui::StrokeKind::Inside);
                ui.label(
                    RichText::new(format!("Accent #{:02X}{:02X}{:02X}", pal.accent_rgb[0], pal.accent_rgb[1], pal.accent_rgb[2]))
                        .monospace()
                        .size(9.4)
                        .color(t.text_secondary),
                );
                if action_btn(ui, t, "Refresh Palette") {
                    let p = app.wallpaper_watcher.force_refresh();
                    app.settings_status = format!(
                        "Wallpaper synced (#{:02X}{:02X}{:02X} / #{:02X}{:02X}{:02X})",
                        p.main_rgb[0], p.main_rgb[1], p.main_rgb[2],
                        p.accent_rgb[0], p.accent_rgb[1], p.accent_rgb[2],
                    );
                }
            });
            #[cfg(target_os = "linux")]
            f_ui.horizontal(|ui| {
                if action_btn(ui, t, "Apply Glass Blur Rules") {
                    let ran = [
                        std::path::PathBuf::from("scripts/setup-window-rules.sh"),
                        std::env::current_exe()
                            .ok()
                            .and_then(|p| p.parent()?.parent()?.parent().map(|r| r.join("scripts/setup-window-rules.sh")))
                            .unwrap_or_default(),
                    ]
                    .into_iter()
                    .find(|p| p.exists())
                    .and_then(|script| std::process::Command::new("bash").arg(script).status().ok())
                    .is_some_and(|s| s.success());
                    app.settings_status = if ran {
                        "Applied Liquid Glass blur rules (urnav-jarvis)".into()
                    } else {
                        "Enable ext_background_effect_v1 / ignore_alpha=0.25".into()
                    };
                }
                ui.label(RichText::new("Clipped blur on KWin / Hyprland").size(9.6).color(t.text_muted));
            });
        }
    }

    // Footer strip: Status + Open Standalone Config + Save & Reload
    let foot_y = inner.bottom() - 14.0;
    ui.painter().text(
        pos2(inner.left() + 4.0, foot_y),
        egui::Align2::LEFT_CENTER,
        &app.settings_status,
        egui::FontId::monospace(9.6),
        t.text_muted,
    );

    let ext_r = Rect::from_center_size(pos2(inner.right() - 208.0, foot_y), vec2(158.0, 26.0));
    let ext_resp = ui.interact(ext_r, ui.id().with("open_standalone_cfg"), Sense::click());
    ui.painter().rect_filled(ext_r, 8.0, if ext_resp.hovered() { t.card_bg_hover } else { t.control_bg });
    ui.painter().rect_stroke(ext_r, 8.0, Stroke::new(0.8_f32, t.card_border_hover), egui::StrokeKind::Inside);
    ui.painter().text(ext_r.center(), egui::Align2::CENTER_CENTER, "Open Standalone Config", egui::FontId::proportional(10.5), t.text_primary);
    if ext_resp.clicked() {
        app.request_open_config = true;
    }

    let save_r = Rect::from_center_size(pos2(inner.right() - 62.0, foot_y), vec2(118.0, 26.0));
    let save_resp = ui.interact(save_r, ui.id().with("inapp_save_reload"), Sense::click());
    ui.painter().rect_filled(save_r, 8.0, if save_resp.hovered() { t.accent_hover } else { t.accent });
    ui.painter().text(save_r.center(), egui::Align2::CENTER_CENTER, "Save & Reload", egui::FontId::proportional(11.0), t.on_accent);
    if save_resp.clicked() {
        app.save_settings_atomic();
    }
}

fn pill_btn(ui: &mut Ui, t: &ThemeTokens, label: &str, active: bool) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(10.2).color(if active { t.accent } else { t.text_secondary }))
            .fill(if active { t.accent_soft } else { Color32::TRANSPARENT })
            .stroke(Stroke::new(0.85_f32, if active { t.accent } else { t.card_border }))
            .corner_radius(8.0)
            .min_size(vec2(0.0, 22.0)),
    )
    .clicked()
}

fn action_btn(ui: &mut Ui, t: &ThemeTokens, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(10.4).color(t.text_primary))
            .fill(t.control_bg)
            .stroke(Stroke::new(0.85_f32, t.card_border_hover))
            .corner_radius(8.0)
            .min_size(vec2(0.0, 22.0)),
    )
    .clicked()
}
