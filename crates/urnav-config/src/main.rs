//! Urnav Jarvis v2.2 — Standalone Liquid Glass companion Settings app (`urnav-config`).
//! Persists atomically to `~/.config/urnav-jarvis/config.toml` (Linux) or
//! `%APPDATA%\urnav-jarvis\config.toml` (Windows) and hot-reloads the running island bar.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use egui::{Align, Color32, Context, Layout, Rect, RichText, Sense, Stroke, pos2, vec2};
use urnav_core::UrnavConfig;
use urnav_core::brain::router::test_provider_live;
use urnav_core::config::{
    AccentPreset, BrainStrategy, CloudProvider, ConsentMode, ExecutionMode, IslandStyle,
    PillPosition, ThemePreset,
};
use urnav_core::env_loader;
use urnav_ui::fonts;
use urnav_ui::glass::GlassUniforms;
use urnav_ui::icons::{self, Icon};
use urnav_ui::motion::{Spring, SpringParams};
use urnav_ui::renderer::{AtollRenderer, render_snapshot_png};
use urnav_ui::theme::ThemeTokens;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Brain,
    Execution,
    BarWindow,
    Appearance,
}

impl Section {
    const ALL: [Section; 4] = [
        Self::Brain,
        Self::Execution,
        Self::BarWindow,
        Self::Appearance,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Brain => "API & Brain",
            Self::Execution => "Execution",
            Self::BarWindow => "Bar & Window",
            Self::Appearance => "Appearance",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Self::Brain => Icon::Spark,
            Self::Execution => Icon::Shield,
            Self::BarWindow => Icon::Settings,
            Self::Appearance => Icon::Palette,
        }
    }
}

struct ConfigApp {
    cfg: UrnavConfig,
    path: PathBuf,
    section: Section,
    nav_y: Spring,
    save_pulse: f32,
    status_line: String,
    test_result: Option<(bool, String)>,
    runtime: tokio::runtime::Runtime,
}

impl ConfigApp {
    fn new(cfg: UrnavConfig, path: PathBuf) -> Self {
        Self {
            cfg,
            path,
            section: Section::Brain,
            nav_y: Spring::new(0.0, SpringParams::TAB_INDICATOR),
            save_pulse: 0.0,
            status_line: "Synced with config.toml".into(),
            test_result: None,
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime"),
        }
    }

    fn save(&mut self) {
        match self.cfg.save_atomic(&self.path) {
            Ok(()) => {
                self.save_pulse = 1.0;
                self.status_line = format!("Saved & hot-reloaded: {}", self.path.display());
            }
            Err(e) => self.status_line = format!("Save failed: {e}"),
        }
    }

    fn paste_key_for_selected(&mut self) {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(text) = cb.get_text()
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                if let Some(det) = env_loader::detect_provider_from_key(trimmed) {
                    self.cfg.brain.cloud_provider = det;
                }
                let p = self.cfg.brain.cloud_provider;
                *self.cfg.brain.stored_key_mut(p) = trimmed.to_string();
                self.status_line = format!("Auto-detected & pasted {} key (masked)", p.label());
            }
        } else {
            self.status_line = "Clipboard read unavailable".into();
        }
    }

    fn run_live_test(&mut self) {
        let p = self.cfg.brain.cloud_provider;
        let res = self.runtime.block_on(test_provider_live(p, &self.cfg));
        if res.ok {
            let ms = res.latency_ms.unwrap_or(0);
            self.test_result = Some((true, format!("OK · {} ({ms}ms)", res.detail)));
        } else {
            self.test_result = Some((false, format!("Error · {}", res.detail)));
        }
    }

    fn render(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let t = ThemeTokens::resolve(
            self.cfg.appearance.theme,
            self.cfg.appearance.accent,
            self.cfg.appearance.glass_opacity,
        );

        let inner = rect.shrink2(vec2(18.0, 16.0));
        ui.painter().text(
            pos2(inner.left() + 6.0, inner.top() + 14.0),
            egui::Align2::LEFT_CENTER,
            "Urnav Settings",
            egui::FontId::proportional(18.0),
            t.text_primary,
        );
        let exec_badge = self.cfg.effective_execution_mode().label();
        let exec_col = if self.cfg.effective_execution_mode() == ExecutionMode::Live {
            t.green
        } else {
            t.yellow
        };
        ui.painter().circle_filled(pos2(inner.right() - 108.0, inner.top() + 14.0), 3.5, exec_col);
        ui.painter().text(
            pos2(inner.right() - 6.0, inner.top() + 14.0),
            egui::Align2::RIGHT_CENTER,
            format!("{exec_badge} · v2.2 Rust"),
            egui::FontId::monospace(10.0),
            exec_col,
        );

        // Left sidebar
        let body_top = inner.top() + 42.0;
        let nav_w = 166.0;
        let nav_r = Rect::from_min_max(
            pos2(inner.left(), body_top),
            pos2(inner.left() + nav_w, inner.bottom() - 44.0),
        );
        ui.painter().rect_filled(nav_r, 14.0, t.card_bg);
        ui.painter().rect_stroke(nav_r, 14.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

        let active_idx = Section::ALL.iter().position(|s| *s == self.section).unwrap_or(0);
        let target_y = nav_r.top() + 10.0 + active_idx as f32 * 40.0;
        if (self.nav_y.target - target_y).abs() > 0.5 {
            self.nav_y.to(target_y);
        }
        if self.nav_y.value < nav_r.top() {
            self.nav_y.snap(target_y);
        }
        let pill_r = Rect::from_min_size(pos2(nav_r.left() + 8.0, self.nav_y.value), vec2(nav_r.width() - 16.0, 34.0));
        ui.painter().rect_filled(pill_r, 10.0, t.accent_soft);

        for (i, sec) in Section::ALL.iter().enumerate() {
            let sr = Rect::from_min_size(pos2(nav_r.left() + 8.0, nav_r.top() + 10.0 + i as f32 * 40.0), vec2(nav_r.width() - 16.0, 34.0));
            let resp = ui.interact(sr, ui.id().with(("cfg_nav", i)), Sense::click());
            let active = self.section == *sec;
            let col = if active { t.accent } else if resp.hovered() { t.text_primary } else { t.text_secondary };
            icons::draw(ui.painter(), Rect::from_min_size(pos2(sr.left() + 10.0, sr.center().y - 8.0), vec2(16.0, 16.0)), sec.icon(), col);
            ui.painter().text(pos2(sr.left() + 34.0, sr.center().y), egui::Align2::LEFT_CENTER, sec.label(), egui::FontId::proportional(12.0), col);
            if resp.clicked() {
                self.section = *sec;
            }
        }

        // Right content panel
        let content_r = Rect::from_min_max(pos2(nav_r.right() + 16.0, body_top), pos2(inner.right(), inner.bottom() - 44.0));
        ui.painter().rect_filled(content_r, 14.0, t.card_bg);
        ui.painter().rect_stroke(content_r, 14.0, Stroke::new(0.75_f32, t.card_border), egui::StrokeKind::Inside);

        let form_r = content_r.shrink2(vec2(18.0, 14.0));
        let mut f_ui = ui.new_child(egui::UiBuilder::new().max_rect(form_r).layout(Layout::top_down(Align::Min)));
        f_ui.spacing_mut().item_spacing = vec2(7.0, 8.0);

        match self.section {
            Section::Brain => {
                f_ui.label(RichText::new("Cloud-First Brain & API Keys").size(14.0).strong().color(t.text_primary));
                f_ui.horizontal_wrapped(|ui| {
                    for s in BrainStrategy::ALL {
                        if selectable_pill(ui, &t, s.label(), self.cfg.brain.strategy == s) {
                            self.cfg.brain.strategy = s;
                        }
                    }
                });
                f_ui.horizontal_wrapped(|ui| {
                    for p in CloudProvider::ALL {
                        if selectable_pill(ui, &t, p.label(), self.cfg.brain.cloud_provider == p) {
                            self.cfg.brain.cloud_provider = p;
                        }
                    }
                });
                let active_p = self.cfg.brain.cloud_provider;
                let detected_src = env_loader::resolve_api_key(active_p, &self.cfg)
                    .map(|r| r.masked())
                    .unwrap_or_else(|| "Not configured".into());
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("API Key:").size(11.5).color(t.text_secondary));
                    ui.add(
                        egui::TextEdit::singleline(self.cfg.brain.stored_key_mut(active_p))
                            .password(true)
                            .hint_text("Paste key or use .env / OS env")
                            .desired_width(240.0),
                    );
                    if ui_action_pill(ui, &t, "Paste") {
                        self.paste_key_for_selected();
                    }
                });
                f_ui.label(
                    RichText::new(format!("Detected source: {detected_src}"))
                        .monospace()
                        .size(10.0)
                        .color(t.text_muted),
                );
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Model:").size(11.5).color(t.text_secondary));
                    ui.add(egui::TextEdit::singleline(self.cfg.brain.active_model_mut(active_p)).desired_width(270.0));
                });
                if active_p == CloudProvider::Custom {
                    f_ui.horizontal(|ui| {
                        ui.label(RichText::new("Base URL:").size(11.5).color(t.text_secondary));
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.brain.custom_base_url).desired_width(260.0));
                    });
                }
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Ollama URL:").size(11.5).color(t.text_secondary));
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.brain.ollama_url).desired_width(185.0));
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.brain.ollama_model).desired_width(110.0));
                });
                f_ui.horizontal(|ui| {
                    if ui_action_pill(ui, &t, "Paste & Live Test") {
                        if self.cfg.brain.stored_key(active_p).is_empty()
                            && env_loader::resolve_api_key(active_p, &self.cfg).is_none()
                        {
                            self.paste_key_for_selected();
                        }
                        self.run_live_test();
                    }
                    if let Some((ok, ref msg)) = self.test_result {
                        ui.label(
                            RichText::new(msg)
                                .monospace()
                                .size(10.2)
                                .color(if ok { t.green } else { t.red }),
                        );
                    }
                });
            }
            Section::Execution => {
                f_ui.label(RichText::new("Execution Mode & Freefall Bypass").size(14.0).strong().color(t.text_primary));
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Mode:").size(12.0).color(t.text_secondary));
                    if selectable_pill(ui, &t, "LIVE", self.cfg.automation.execution_mode == ExecutionMode::Live) {
                        self.cfg.automation.execution_mode = ExecutionMode::Live;
                    }
                    if selectable_pill(ui, &t, "DRY-RUN", self.cfg.automation.execution_mode == ExecutionMode::DryRun) {
                        self.cfg.automation.execution_mode = ExecutionMode::DryRun;
                    }
                });
                f_ui.label(RichText::new("Consent Bypass Policy:").size(12.0).color(t.text_secondary));
                f_ui.horizontal(|ui| {
                    for cm in ConsentMode::ALL {
                        if selectable_pill(ui, &t, cm.label(), self.cfg.automation.consent_mode == cm) {
                            self.cfg.automation.consent_mode = cm;
                        }
                    }
                });
                f_ui.label(
                    RichText::new(self.cfg.automation.consent_mode.description())
                        .size(10.8)
                        .color(t.text_muted),
                );
                f_ui.checkbox(&mut self.cfg.automation.own_window_exclusion, "Exclude Urnav window from captures & AT-SPI / UIA");
                f_ui.checkbox(&mut self.cfg.automation.hide_password_managers, "Black out password manager windows");
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("WS Port:").size(11.5).color(t.text_secondary));
                    ui.add(egui::DragValue::new(&mut self.cfg.automation.ws_port).range(1024..=65530));
                    ui.label(
                        RichText::new(format!("(auto-fallback up to {})", self.cfg.automation.ws_port + self.cfg.automation.port_fallback_range))
                            .monospace()
                            .size(10.0)
                            .color(t.text_muted),
                    );
                });
                f_ui.checkbox(&mut self.cfg.automation.auto_port_fallback, "Auto-fallback if port 8765 is occupied");
                f_ui.checkbox(&mut self.cfg.automation.start_embedded_brain, "Launch embedded loopback Freefall brain");
            }
            Section::BarWindow => {
                f_ui.label(RichText::new("Bar Geometry, Position & Hover").size(14.0).strong().color(t.text_primary));
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Position:").size(11.5).color(t.text_secondary));
                    for pos in PillPosition::ALL {
                        if selectable_pill(ui, &t, pos.label(), self.cfg.appearance.pill_position == pos) {
                            self.cfg.appearance.pill_position = pos;
                        }
                    }
                });
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.bar_width_pt, 580.0..=840.0).text("Width (pt)"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.bar_height_pt, 220.0..=390.0).text("Height (pt)"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.offset_x_pt, -300.0..=300.0).text("Offset X (pt)"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.offset_y_pt, 0.0..=64.0).text("Offset Y (pt)"));
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Monitor Index:").size(11.5).color(t.text_secondary));
                    ui.add(egui::DragValue::new(&mut self.cfg.appearance.monitor_index).range(0..=5));
                });
                f_ui.checkbox(&mut self.cfg.appearance.expand_on_hover, "Expand on Hover");
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.hover_delay_ms, 50..=900).text("Hover enter (ms)"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.hover_leave_delay_ms, 100..=1500).text("Hover leave (ms)"));
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Weather City:").size(11.5).color(t.text_secondary));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.tools.weather_city)
                            .hint_text("Auto (IP) or city name")
                            .desired_width(210.0),
                    );
                });
                f_ui.horizontal(|ui| {
                    ui.checkbox(&mut self.cfg.appearance.pinned_open, "Pin open");
                    ui.checkbox(&mut self.cfg.appearance.auto_hide, "Auto-hide peek");
                });
            }
            Section::Appearance => {
                f_ui.label(RichText::new("Liquid Glass, Themes & Motion").size(14.0).strong().color(t.text_primary));
                f_ui.horizontal_wrapped(|ui| {
                    for preset in ThemePreset::ALL {
                        if selectable_pill(ui, &t, preset.label(), self.cfg.appearance.theme == preset) {
                            self.cfg.appearance.theme = preset;
                        }
                    }
                });
                f_ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Accent:").size(11.5).color(t.text_secondary));
                    for acc in AccentPreset::ALL {
                        if selectable_pill(ui, &t, acc.label(), self.cfg.appearance.accent == acc) {
                            self.cfg.appearance.accent = acc;
                        }
                    }
                });
                f_ui.horizontal(|ui| {
                    ui.label(RichText::new("Style:").size(11.5).color(t.text_secondary));
                    if selectable_pill(ui, &t, "Notch Ears", self.cfg.appearance.island_style == IslandStyle::Notch) {
                        self.cfg.appearance.island_style = IslandStyle::Notch;
                    }
                    if selectable_pill(ui, &t, "Floating Pill", self.cfg.appearance.island_style == IslandStyle::Pill) {
                        self.cfg.appearance.island_style = IslandStyle::Pill;
                    }
                });
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.blur_intensity, 0.0..=1.0).text("Blur / frost"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.glass_opacity, 0.42..=0.98).text("Opacity"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.specular_rim, 0.0..=1.5).text("Specular rim"));
                f_ui.horizontal(|ui| {
                    ui.checkbox(&mut self.cfg.appearance.edge_lighting, "Edge lighting");
                    ui.add(egui::Slider::new(&mut self.cfg.appearance.edge_light_intensity, 0.0..=1.5).text("Intensity"));
                });
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.corner_radius_pt, 10.0..=32.0).text("Corner radius (pt)"));
                f_ui.add(egui::Slider::new(&mut self.cfg.appearance.animation_speed, 0.5..=2.0).text("Spring speed"));
                f_ui.checkbox(&mut self.cfg.appearance.reduce_motion, "Reduce motion (snap instantly)");
            }
        }

        // Footer bar
        let foot_y = inner.bottom() - 18.0;
        ui.painter().text(pos2(inner.left() + 6.0, foot_y), egui::Align2::LEFT_CENTER, &self.status_line, egui::FontId::monospace(10.0), t.text_secondary);
        let save_r = Rect::from_center_size(pos2(inner.right() - 78.0, foot_y), vec2(148.0, 32.0));
        let sr = ui.interact(save_r, ui.id().with("save_reload"), Sense::click());
        ui.painter().rect_filled(save_r, 10.0, if sr.hovered() { t.accent_hover } else { t.accent });
        ui.painter().text(save_r.center(), egui::Align2::CENTER_CENTER, "Save & Reload", egui::FontId::proportional(12.0), t.on_accent);
        if sr.clicked() {
            self.save();
        }
    }
}

fn selectable_pill(ui: &mut egui::Ui, t: &ThemeTokens, label: &str, active: bool) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(10.8).color(if active { t.accent } else { t.text_secondary }))
            .fill(if active { t.accent_soft } else { Color32::TRANSPARENT })
            .stroke(Stroke::new(0.9_f32, if active { t.accent } else { t.card_border }))
            .corner_radius(9.0)
            .min_size(vec2(0.0, 25.0)),
    )
    .clicked()
}

fn ui_action_pill(ui: &mut egui::Ui, t: &ThemeTokens, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(format!("  {label}  ")).size(11.0).color(t.text_primary))
            .fill(t.control_bg)
            .stroke(Stroke::new(0.9_f32, t.card_border_hover))
            .corner_radius(9.0),
    )
    .clicked()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cfg, path) = UrnavConfig::load_default_or_init();

    if let Some(pos) = args.iter().position(|a| a == "--snapshot")
        && let Some(out) = args.get(pos + 1)
    {
        let mut app = ConfigApp::new(cfg.clone(), path);
        if let Some(sp) = args.iter().position(|a| a == "--section")
            && let Some(sec) = args.get(sp + 1)
        {
            app.section = match sec.as_str() {
                "execution" => Section::Execution,
                "bar" | "window" => Section::BarWindow,
                "appearance" => Section::Appearance,
                _ => Section::Brain,
            };
        }
        let theme = ThemeTokens::resolve(cfg.appearance.theme, cfg.appearance.accent, cfg.appearance.glass_opacity);
        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(740.0, 460.0));
        if let Err(e) = render_snapshot_png(
            std::path::Path::new(out),
            780,
            500,
            2.0,
            &theme,
            rect,
            18.0,
            20.0,
            2.0,
            cfg.appearance.blur_intensity,
            0.0,
            |ui, r| app.render(ui, r),
        ) {
            eprintln!("config snapshot failed: {e}");
            std::process::exit(1);
        }
        println!("Rendered urnav-config snapshot to {out}");
        return;
    }

    let event_loop = EventLoop::new().expect("create config event loop");
    let mut host = Host {
        app: ConfigApp::new(cfg, path),
        window: None,
        surface: None,
        device: None,
        queue: None,
        cfg: None,
        renderer: None,
        ctx: Context::default(),
        egui_state: None,
        last_frame: Instant::now(),
    };
    let _ = event_loop.run_app(&mut host);
}

struct Host {
    app: ConfigApp,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    cfg: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<AtollRenderer>,
    ctx: Context,
    egui_state: Option<egui_winit::State>,
    last_frame: Instant,
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title("Urnav Jarvis v2.2 — Settings")
            .with_inner_size(LogicalSize::new(780.0, 500.0))
            .with_transparent(true);
        let window = Arc::new(event_loop.create_window(attrs).expect("create config window"));
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("adapter");
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).expect("device");
        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
        let size = window.inner_size();
        let sc = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &sc);
        fonts::install_fonts(&self.ctx);
        self.egui_state = Some(egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, None));
        self.renderer = Some(AtollRenderer::new(&device, format));
        self.surface = Some(surface);
        self.device = Some(device);
        self.queue = Some(queue);
        self.cfg = Some(sc);
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(es), Some(w)) = (self.egui_state.as_mut(), self.window.as_ref()) {
            let _ = es.on_window_event(w, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let (Some(s), Some(d), Some(c)) = (self.surface.as_ref(), self.device.as_ref(), self.cfg.as_mut()) {
                    c.width = sz.width.max(1);
                    c.height = sz.height.max(1);
                    s.configure(d, c);
                }
            }
            WindowEvent::RedrawRequested => {
                let dt = self.last_frame.elapsed().as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = Instant::now();
                let animating = self.app.nav_y.step(dt, self.app.cfg.appearance.animation_speed, self.app.cfg.appearance.reduce_motion)
                    || self.app.save_pulse > 0.01;
                self.app.save_pulse = (self.app.save_pulse - dt * 2.4).max(0.0);

                let (Some(w), Some(s), Some(d), Some(q), Some(c), Some(r), Some(es)) = (
                    self.window.as_ref(), self.surface.as_ref(), self.device.as_ref(),
                    self.queue.as_ref(), self.cfg.as_ref(), self.renderer.as_mut(), self.egui_state.as_mut(),
                ) else { return; };
                let ppp = w.scale_factor() as f32;
                let rect = Rect::from_min_size(pos2(12.0, 12.0), vec2(c.width as f32 / ppp - 24.0, c.height as f32 / ppp - 24.0));
                let theme = ThemeTokens::resolve(self.app.cfg.appearance.theme, self.app.cfg.appearance.accent, self.app.cfg.appearance.glass_opacity);
                let out = self.ctx.run(es.take_egui_input(w), |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| self.app.render(ui, rect));
                });
                let u = GlassUniforms::from_theme(
                    &theme,
                    [c.width as f32, c.height as f32],
                    [rect.center().x * ppp, rect.center().y * ppp],
                    [rect.width() * ppp, rect.height() * ppp],
                    18.0 * ppp,
                    20.0 * ppp,
                    2.0,
                    0.0,
                    self.app.cfg.appearance.blur_intensity,
                    1.0,
                    self.app.save_pulse * 0.45,
                )
                .with_specular_rim(self.app.cfg.appearance.specular_rim)
                .with_edge_lighting(
                    self.app.cfg.appearance.edge_lighting,
                    self.app.cfg.appearance.edge_light_intensity,
                    0.0,
                    None,
                );
                let Ok(frame) = s.get_current_texture() else { return; };
                let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
                r.render_frame(d, q, &self.ctx, &view, c.width, c.height, ppp, &u, out);
                frame.present();
                if animating {
                    event_loop.set_control_flow(ControlFlow::Poll);
                    w.request_redraw();
                } else {
                    event_loop.set_control_flow(ControlFlow::Wait);
                }
            }
            _ => {}
        }
    }
}

fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context as TaskCtx, Poll, RawWaker, RawWakerVTable, Waker};
    fn noop(_: *const ()) {}
    fn clone_w(p: *const ()) -> RawWaker { RawWaker::new(p, &VTABLE) }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_w, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = TaskCtx::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        if let Poll::Ready(val) = fut.as_mut().poll(&mut cx) {
            return val;
        }
        std::thread::yield_now();
    }
}
