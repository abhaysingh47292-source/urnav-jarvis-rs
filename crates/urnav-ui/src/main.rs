#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Urnav Jarvis v2 — Dynamic Island Bar executable.
//! Launches:
//! - Embedded loopback Freefall v1 WebSocket brain (with automatic port fallback!)
//! - Live `config.toml` hot-reload watcher
//! - Transparent, borderless, top-center GPU Liquid Glass overlay (sleeps near 0% idle CPU)
//! - `--snapshot-dir <dir>` mode rendering crisp showcase PNGs of all views & both themes

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use egui::{Context, Rect, pos2, vec2};
use urnav_core::UrnavConfig;
use urnav_core::brain::server::EmbeddedBrainServer;
use urnav_core::config::{ConfigWatcher, IslandStyle, ThemePreset};
use urnav_ui::glass::GlassUniforms;
use urnav_ui::renderer::{AtollRenderer, render_snapshot_png};
use urnav_ui::state::{HubTab, IslandApp, IslandShellState};
use urnav_ui::theme::ThemeTokens;
use urnav_ui::{fonts, views};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cfg, cfg_path) = UrnavConfig::load_default_or_init();

    // Headless visual verification mode: render every view & both themes to crisp PNGs
    if let Some(pos) = args.iter().position(|a| a == "--snapshot-dir")
        && let Some(dir) = args.get(pos + 1)
    {
        if let Err(e) = generate_snapshots(&PathBuf::from(dir), &cfg) {
            eprintln!("snapshot error: {e}");
            std::process::exit(1);
        }
        println!("Rendered Urnav Jarvis v2 snapshots to {dir}");
        return;
    }

    // Single-instance guard so autostart + desktop shortcut clicks never spawn duplicate islands.
    let replace_existing = args.iter().any(|a| a == "--replace");
    let _instance_lock = match acquire_single_instance_lock(replace_existing) {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            eprintln!("urnav: already running (pass --replace to restart cleanly)");
            return;
        }
        Err(e) => {
            eprintln!("urnav: single-instance lock unavailable ({e}); continuing");
            None
        }
    };

    // Start embedded Freefall-compatible loopback WS brain with automatic port fallback
    #[cfg(target_os = "linux")]
    let display_kind = format!(
        "{:?}",
        urnav_platform_linux::display::detect(&|k| std::env::var(k).ok())
    );
    #[cfg(not(target_os = "linux"))]
    let display_kind = "Native".to_string();
    eprintln!("urnav: display session = {display_kind}");

    let mut brain_server = if cfg.automation.start_embedded_brain {
        match EmbeddedBrainServer::start(&cfg) {
            Ok(srv) => {
                if let Some(ref notice) = srv.endpoint.moved_notice {
                    eprintln!("urnav: {notice}");
                }
                eprintln!("urnav: embedded brain listening at {}", srv.endpoint.ws_url);
                Some(srv)
            }
            Err(e) => {
                eprintln!("urnav: embedded brain unavailable ({e}); continuing in local UI mode");
                None
            }
        }
    } else {
        None
    };

    // Register native Windows 11 SMTC media, Core Audio, GDI capture & EnumWindows hooks.
    #[cfg(target_os = "windows")]
    urnav_platform_windows::register_hooks();

    let fake_mode = args.iter().any(|a| a == "--fake");
    let mut app_state = IslandApp::new(cfg);
    if let Some(ref srv) = brain_server {
        app_state.brain_url_label = srv.endpoint.ws_url.clone();
        if let Some(ref notice) = srv.endpoint.moved_notice {
            app_state.port_notice = Some(notice.clone());
            app_state.show_toast(notice.clone(), false);
        }
    }
    if fake_mode {
        app_state.set_shell_state(IslandShellState::Expanded);
        app_state.trigger_consent_capsule(
            "Freefall Dry-Run",
            "Simulated --fake --mode dry-run session. No real screen pixels captured.",
            "FAKE",
            "capture fixture/frame.jpg · ax.elements (dry-run)",
        );
    }
    app_state.run_health_probe();

    let watcher = ConfigWatcher::new(cfg_path);

    // On Linux Wayland (KDE KWin / Hyprland / Sway), prefer native zwlr_layer_shell_v1
    // Overlay surface so positioning, click-through, zero-focus-steal, and Liquid Glass
    // exclusion work natively instead of opening as a regular xdg_toplevel window.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && !args.iter().any(|a| a == "--winit")
    {
        match urnav_ui::layer_shell::run(app_state, watcher) {
            Ok(()) => {
                if let Some(srv) = brain_server.as_mut() {
                    srv.shutdown();
                }
                return;
            }
            Err(e) => {
                eprintln!("urnav: layer-shell unavailable ({e}); restarting via winit fallback");
                let (cfg2, path2) = UrnavConfig::load_default_or_init();
                let mut fallback_state = IslandApp::new(cfg2);
                if let Some(ref srv) = brain_server {
                    fallback_state.brain_url_label = srv.endpoint.ws_url.clone();
                }
                run_winit_overlay(fallback_state, ConfigWatcher::new(path2));
                if let Some(srv) = brain_server.as_mut() {
                    srv.shutdown();
                }
                return;
            }
        }
    }

    run_winit_overlay(app_state, watcher);
    if let Some(srv) = brain_server.as_mut() {
        srv.shutdown();
    }
}

fn run_winit_overlay(state: IslandApp, watcher: ConfigWatcher) {
    let event_loop = EventLoop::new().expect("create event loop");
    let mut shell = LiveWindowApp {
        state,
        watcher,
        window: None,
        surface: None,
        device: None,
        queue: None,
        surface_cfg: None,
        renderer: None,
        egui_ctx: Context::default(),
        egui_state: None,
        last_frame: Instant::now(),
        #[cfg(target_os = "windows")]
        win32_overlay: None,
    };
    let _ = event_loop.run_app(&mut shell);
}

fn generate_snapshots(dir: &std::path::Path, base_cfg: &UrnavConfig) -> Result<(), String> {
    let mut app = IslandApp::new(base_cfg.clone());
    app.config.automation.execution_mode = urnav_core::config::ExecutionMode::Live;
    app.brain_url_label = "ws://127.0.0.1:8766/v1/session".into();
    app.port_notice = Some("Port 8765 occupied — switched to 8766".into());
    app.response_provider = "openrouter · gemini-2.5-flash (184ms)".into();
    app.response_text = "LIVE mode active. Tier-0 bypass handles 'open chrome', 'volume 40', 'music', and 'clock' in 0ms; AutoSafe runs non-destructive tools immediately.".into();
    app.assistant_status = "Ready · LIVE".into();
    app.live_activity_title = "Urnav LIVE · Tier-0 Bypass Active".into();
    app.telemetry.snapshot.cpu_percent = 34.0;
    app.telemetry.snapshot.ram_percent = 56.0;
    app.telemetry.snapshot.ram_used_gb = 8.9;
    app.telemetry.snapshot.ram_total_gb = 16.0;
    app.telemetry.snapshot.gpu_percent = 22.0;
    app.telemetry.snapshot.disk_read_kbs = 12_400.0;
    app.telemetry.snapshot.disk_write_kbs = 4_200.0;
    app.telemetry.snapshot.net_down_kbs = 2_840.0;
    app.telemetry.snapshot.net_up_kbs = 610.0;
    app.telemetry.snapshot.cpu_temp_c = Some(51.0);
    for i in 0..48 {
        let f = i as f32 / 47.0;
        app.telemetry.snapshot.disk_read_history[i] = (f * 9.0).sin() * 0.18 + 0.38;
        app.telemetry.snapshot.disk_write_history[i] = (f * 6.5).cos() * 0.15 + 0.28;
        app.telemetry.snapshot.net_down_history[i] = (f * 11.0).sin() * 0.22 + 0.45;
        app.telemetry.snapshot.net_up_history[i] = (f * 8.0).cos() * 0.14 + 0.24;
    }
    app.media.title = "Midnight Glass".into();
    app.media.artist = "Caelestia Radio".into();
    app.media.album = "Lossless FLAC".into();
    app.media.player_name = "YouTube Music".into();
    app.media.playing = true;
    app.media.progress = 0.42;
    app.media.position_secs = 92.0;
    app.media.length_secs = 218.0;
    app.media.volume = 0.72;
    app.vinyl_angle = 0.65;
    app.artwork_rgb = [88, 166, 255];
    // Load real active MPRIS album artwork into the Music disc snapshot when available
    let live_media = urnav_core::tools::query_media_status();
    if let Some(ref art_path) = live_media.art_path
        && let Ok(bytes) = std::fs::read(art_path)
        && let Ok(img) = image::load_from_memory(&bytes)
    {
        let side = img.width().min(img.height());
        let cropped = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
        let thumb = cropped.thumbnail_exact(192, 192).to_rgba8();
        let (mut rs, mut gs, mut bs, mut c) = (0u64, 0u64, 0u64, 0u64);
        for p in thumb.pixels().step_by(4) {
            let luma = (p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32) / 10;
            if luma > 28 && luma < 232 {
                rs += p[0] as u64; gs += p[1] as u64; bs += p[2] as u64; c += 1;
            }
        }
        let rgb = match (rs.checked_div(c), gs.checked_div(c), bs.checked_div(c)) {
            (Some(r), Some(g), Some(b)) => [r as u8, g as u8, b as u8],
            _ => [88, 166, 255],
        };
        app.media.title = live_media.title;
        app.media.artist = live_media.artist;
        app.media.player_name = live_media.player_name;
        app.artwork_pending_ci = Some((
            egui::ColorImage::from_rgba_unmultiplied([thumb.width() as usize, thumb.height() as usize], thumb.as_raw()),
            rgb,
        ));
    }
    app.spectrum.tick_reactive(0.25, 0.85);
    app.telemetry.snapshot.cpu_freq_ghz = Some(3.8);
    app.telemetry.snapshot.gpu_temp_c = Some(48.0);
    app.telemetry.snapshot.top_procs = vec![
        urnav_core::tools::telemetry::ProcEntry { name: "chromium".into(), cpu_pct: 14.2, ram_mb: 1420.0 },
        urnav_core::tools::telemetry::ProcEntry { name: "urnav-ui".into(), cpu_pct: 1.8, ram_mb: 68.0 },
        urnav_core::tools::telemetry::ProcEntry { name: "kwin_wayland".into(), cpu_pct: 4.1, ram_mb: 310.0 },
    ];
    for i in 0..urnav_core::tools::telemetry::HISTORY_LEN {
        let f = i as f32 / (urnav_core::tools::telemetry::HISTORY_LEN - 1) as f32;
        app.telemetry.snapshot.cpu_history[i] = ((f * 8.0).sin() * 0.22 + 0.42).clamp(0.05, 1.0);
        app.telemetry.snapshot.disk_read_history[i] = ((f * 9.0).sin() * 0.18 + 0.38).clamp(0.05, 1.0);
        app.telemetry.snapshot.disk_write_history[i] = ((f * 6.5).cos() * 0.15 + 0.28).clamp(0.05, 1.0);
        app.telemetry.snapshot.net_down_history[i] = ((f * 11.0).sin() * 0.22 + 0.45).clamp(0.05, 1.0);
        app.telemetry.snapshot.net_up_history[i] = ((f * 8.0).cos() * 0.14 + 0.24).clamp(0.05, 1.0);
    }
    app.push_action("Tier-0", "Launched kitty (3ms)", true);
    app.push_action("Cloud", "Smart Agent -> search_files('wallpaper')", true);
    app.weather = urnav_core::tools::weather::WeatherSnapshot {
        city: "San Francisco".into(),
        temp_c: 16.0,
        feels_like_c: 14.0,
        humidity_pct: 82,
        wind_kmh: 19.0,
        condition: urnav_core::tools::weather::WeatherCondition::Rain,
        hourly: vec![
            urnav_core::tools::weather::HourlyForecast { hour_label: "00:00".into(), temp_c: 13.0, condition: urnav_core::tools::weather::WeatherCondition::Rain },
            urnav_core::tools::weather::HourlyForecast { hour_label: "01:00".into(), temp_c: 12.0, condition: urnav_core::tools::weather::WeatherCondition::Drizzle },
            urnav_core::tools::weather::HourlyForecast { hour_label: "02:00".into(), temp_c: 11.0, condition: urnav_core::tools::weather::WeatherCondition::Cloudy },
            urnav_core::tools::weather::HourlyForecast { hour_label: "03:00".into(), temp_c: 10.0, condition: urnav_core::tools::weather::WeatherCondition::Clear },
        ],
    };
    for _ in 0..30 {
        app.weather_particles.step(0.033, urnav_core::tools::weather::WeatherCondition::Rain);
    }

    struct SnapshotCase {
        name: &'static str,
        theme: ThemePreset,
        style: IslandStyle,
        shell: IslandShellState,
        tab: HubTab,
        settings_sec: urnav_ui::state::SettingsSection,
        width_override: Option<f32>,
        w: u32,
        h: u32,
    }
    let cases = [
        SnapshotCase { name: "01_home_610_no_overlap.png", theme: ThemePreset::DynamicWallpaper, style: IslandStyle::Notch, shell: IslandShellState::Expanded, tab: HubTab::Home, settings_sec: urnav_ui::state::SettingsSection::Brain, width_override: Some(610.0), w: 720, h: 350 },
        SnapshotCase { name: "02_home_emerald_glass.png", theme: ThemePreset::LiquidGlass, style: IslandStyle::Notch, shell: IslandShellState::Expanded, tab: HubTab::Home, settings_sec: urnav_ui::state::SettingsSection::Brain, width_override: Some(724.0), w: 800, h: 350 },
        SnapshotCase { name: "03_clock_obsidian_violet.png", theme: ThemePreset::ObsidianDark, style: IslandStyle::Notch, shell: IslandShellState::Expanded, tab: HubTab::Clock, settings_sec: urnav_ui::state::SettingsSection::Brain, width_override: Some(724.0), w: 800, h: 350 },
        SnapshotCase { name: "04_weather_distinct_hours.png", theme: ThemePreset::DynamicWallpaper, style: IslandStyle::Notch, shell: IslandShellState::Expanded, tab: HubTab::Weather, settings_sec: urnav_ui::state::SettingsSection::Brain, width_override: Some(724.0), w: 800, h: 350 },
        SnapshotCase { name: "05_settings_appearance_swatches.png", theme: ThemePreset::DynamicWallpaper, style: IslandStyle::Notch, shell: IslandShellState::Expanded, tab: HubTab::Settings, settings_sec: urnav_ui::state::SettingsSection::Appearance, width_override: Some(724.0), w: 820, h: 460 },
        SnapshotCase { name: "06_stats_midnight_cyan.png", theme: ThemePreset::SolidMinimal, style: IslandStyle::Notch, shell: IslandShellState::Expanded, tab: HubTab::Stats, settings_sec: urnav_ui::state::SettingsSection::Brain, width_override: Some(724.0), w: 800, h: 390 },
    ];

    for case in cases {
        let SnapshotCase { name, theme: theme_preset, style, shell: shell_state, tab, settings_sec, width_override, w: cw, h: ch } = case;
        app.config.appearance.theme = theme_preset;
        app.config.appearance.island_style = style;
        app.config.appearance.bar_width_pt = width_override.unwrap_or(724.0);
        app.tab = tab;
        app.settings_section = settings_sec;
        app.consent = None;
        app.osd = None;
        app.set_shell_state(shell_state);
        app.snap_all_springs();

        let theme = ThemeTokens::resolve_with_palette(
            theme_preset,
            app.config.appearance.accent,
            app.config.appearance.glass_opacity,
            Some(&app.wallpaper_watcher.palette),
        );
        let pw = app.motion.width.value;
        let ph = app.motion.height.value;
        let top_y = match style {
            IslandStyle::Notch => 0.0,
            IslandStyle::Pill => 14.0,
        };
        let panel_rect = Rect::from_min_size(pos2((cw as f32 - pw) * 0.5, top_y), vec2(pw, ph));
        let mode = match style {
            IslandStyle::Notch => 0.0,
            IslandStyle::Pill => 1.0,
        };
        let out_file = dir.join(name);
        render_snapshot_png(
            &out_file,
            cw,
            ch,
            2.0,
            &theme,
            panel_rect,
            app.motion.top_radius.value,
            app.motion.bottom_radius.value,
            mode,
            app.config.appearance.blur_intensity,
            app.caustic_energy(),
            |ui, rect| views::render_island(ui, &mut app, &theme, rect),
        )?;
    }
    Ok(())
}

struct LiveWindowApp {
    state: IslandApp,
    watcher: ConfigWatcher,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<AtollRenderer>,
    egui_ctx: Context,
    egui_state: Option<egui_winit::State>,
    last_frame: Instant,
    #[cfg(target_os = "windows")]
    win32_overlay: Option<urnav_ui::win32_overlay::Win32OverlayController>,
}

impl ApplicationHandler for LiveWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut attrs = WindowAttributes::default()
            .with_title("Urnav Jarvis v2")
            .with_inner_size(LogicalSize::new(920.0, 490.0))
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            use winit::platform::x11::WindowAttributesExtX11;
            attrs = WindowAttributesExtWayland::with_name(attrs, "urnav-jarvis", "urnav-jarvis");
            attrs = WindowAttributesExtX11::with_name(attrs, "urnav-jarvis", "urnav-jarvis");
        }
        #[cfg(target_os = "windows")]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs = WindowAttributesExtWindows::with_drag_and_drop(attrs, false);
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("create overlay window"));
        let monitor = window
            .available_monitors()
            .nth(self.state.config.appearance.monitor_index)
            .or_else(|| window.current_monitor());
        if let Some(monitor) = monitor {
            let mpos = monitor.position();
            let msize = monitor.size();
            let scale = monitor.scale_factor();
            let win_w = (920.0 * scale) as i32;
            let ox = (self.state.config.appearance.offset_x_pt as f64 * scale).round() as i32;
            let oy = ((self.state.config.appearance.top_margin_pt + self.state.config.appearance.offset_y_pt) as f64 * scale).round() as i32;
            let x = match self.state.config.appearance.pill_position {
                urnav_core::config::PillPosition::TopCenter => mpos.x + ((msize.width as i32) - win_w) / 2 + ox,
                urnav_core::config::PillPosition::TopLeft => mpos.x + (10.0 * scale) as i32 + ox,
                urnav_core::config::PillPosition::TopRight => mpos.x + (msize.width as i32) - win_w - (10.0 * scale) as i32 + ox,
            };
            window.set_outer_position(PhysicalPosition::new(x, mpos.y + oy));
        } else {
            window.set_outer_position(LogicalPosition::new(220.0, 0.0));
        }

        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window.clone()).expect("create wgpu surface");
        let adapter = pollster_init(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("no compatible GPU adapter");
        let (device, queue) = pollster_init(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
            .expect("request device");
        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PostMultiplied) {
            wgpu::CompositeAlphaMode::PostMultiplied
        } else {
            caps.alpha_modes[0]
        };
        let size = window.inner_size();
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &cfg);

        fonts::install_fonts(&self.egui_ctx);
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        self.renderer = Some(AtollRenderer::new(&device, format));
        self.egui_state = Some(egui_state);
        self.surface = Some(surface);
        self.device = Some(device);
        self.queue = Some(queue);
        self.surface_cfg = Some(cfg);
        #[cfg(target_os = "windows")]
        {
            self.win32_overlay = urnav_ui::win32_overlay::Win32OverlayController::attach(&window);
        }
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let Some(es) = self.egui_state.as_mut()
            && let Some(win) = self.window.as_ref()
        {
            let _ = es.on_window_event(win, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(surface), Some(device), Some(cfg)) =
                    (self.surface.as_ref(), self.device.as_ref(), self.surface_cfg.as_mut())
                {
                    cfg.width = size.width.max(1);
                    cfg.height = size.height.max(1);
                    surface.configure(device, cfg);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(new_cfg) = self.watcher.poll() {
                    self.state.apply_config_reload(new_cfg);
                }
                if self.state.request_open_config {
                    self.state.request_open_config = false;
                    let bin_name = if cfg!(target_os = "windows") { "urnav-config.exe" } else { "urnav-config" };
                    let spawned = std::env::current_exe()
                        .ok()
                        .map(|p| p.with_file_name(bin_name))
                        .filter(|p| p.exists())
                        .and_then(|p| std::process::Command::new(p).spawn().ok())
                        .is_some();
                    if !spawned {
                        let _ = std::process::Command::new(bin_name).spawn();
                    }
                }

                let now = Instant::now();
                let dt = now.duration_since(self.last_frame).as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = now;
                let _ = self.state.drain_async_with_ctx(&self.egui_ctx);
                #[cfg(target_os = "windows")]
                if let (Some(win), Some(ov)) = (self.window.as_ref(), self.win32_overlay.as_mut())
                    && let Some(cfg_now) = self.surface_cfg.as_ref()
                {
                    let mut focus_after_sync = false;
                    if ov.take_hotkey_fired() {
                        if self.state.shell == IslandShellState::Expanded {
                            self.state.set_shell_state(IslandShellState::Collapsed);
                        } else {
                            self.state.select_tab(HubTab::Home);
                            self.state.set_shell_state(IslandShellState::Expanded);
                            self.state.request_focus_input = true;
                            focus_after_sync = true;
                        }
                    }
                    let ppp = win.scale_factor() as f32;
                    let win_w_pt = cfg_now.width as f32 / ppp;
                    let pw = self.state.motion.width.value;
                    let ph = self.state.motion.height.value;
                    let top_y = match self.state.config.appearance.island_style {
                        IslandStyle::Notch => self.state.config.appearance.top_margin_pt,
                        IslandStyle::Pill => self.state.config.appearance.top_margin_pt + 10.0,
                    };
                    let pad = 6.0;
                    let extra_h = if self.state.toast.is_some() { 42.0 } else { 0.0 };
                    let extra_w = if self.state.osd.is_some() { 96.0 } else { 0.0 };
                    let left = (((win_w_pt - pw) * 0.5 - pad - extra_w * 0.5) * ppp).round() as i32;
                    let right = (((win_w_pt + pw) * 0.5 + pad + extra_w * 0.5) * ppp).round() as i32;
                    let top = ((top_y - pad).max(0.0) * ppp).round() as i32;
                    let bottom = ((top_y + ph + pad + extra_h) * ppp).round() as i32;
                    let want_focusable = self.state.shell == IslandShellState::Expanded;
                    let cursor_in = ov.sync_frame([left, top, right, bottom], want_focusable);
                    self.state.is_hovered = cursor_in;
                    if focus_after_sync {
                        win.focus_window();
                    }
                }
                let animating = self.state.tick(dt);
                self.state.sync_artwork_texture(&self.egui_ctx);

                let (Some(win), Some(surface), Some(device), Some(queue), Some(cfg), Some(renderer), Some(es)) = (
                    self.window.as_ref(),
                    self.surface.as_ref(),
                    self.device.as_ref(),
                    self.queue.as_ref(),
                    self.surface_cfg.as_ref(),
                    self.renderer.as_mut(),
                    self.egui_state.as_mut(),
                ) else {
                    return;
                };

                let ppp = win.scale_factor() as f32;
                let raw = es.take_egui_input(win);
                let win_w_pt = cfg.width as f32 / ppp;
                let pw = self.state.motion.width.value;
                let ph = self.state.motion.height.value;
                let top_y = match self.state.config.appearance.island_style {
                    IslandStyle::Notch => self.state.config.appearance.top_margin_pt,
                    IslandStyle::Pill => self.state.config.appearance.top_margin_pt + 10.0,
                };
                let panel_rect = Rect::from_min_size(pos2((win_w_pt - pw) * 0.5, top_y), vec2(pw, ph));
                let theme = ThemeTokens::resolve_with_palette(
                    self.state.config.appearance.theme,
                    self.state.config.appearance.accent,
                    self.state.config.appearance.glass_opacity,
                    Some(&self.state.wallpaper_watcher.palette),
                );
                let out = self.egui_ctx.run(raw, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            views::render_island(ui, &mut self.state, &theme, panel_rect);
                        });
                });

                let mode = match self.state.config.appearance.island_style {
                    IslandStyle::Notch => 0.0,
                    IslandStyle::Pill => 1.0,
                };
                let edge_mode = if self.state.brain_busy || self.state.consent.is_some() || self.state.privacy_mic {
                    1.0
                } else if self.state.media.playing {
                    2.0
                } else {
                    0.0
                };
                let uniforms = GlassUniforms::from_theme(
                    &theme,
                    [cfg.width as f32, cfg.height as f32],
                    [panel_rect.center().x * ppp, panel_rect.center().y * ppp],
                    [panel_rect.width() * ppp, panel_rect.height() * ppp],
                    self.state.motion.top_radius.value * ppp,
                    self.state.motion.bottom_radius.value * ppp,
                    mode,
                    self.state.elapsed,
                    self.state.config.appearance.blur_intensity,
                    self.state.motion.drop_progress.value,
                    self.state.caustic_energy(),
                )
                .with_specular_rim(self.state.config.appearance.specular_rim)
                .with_edge_lighting(
                    self.state.config.appearance.edge_lighting,
                    self.state.config.appearance.edge_light_intensity,
                    edge_mode,
                    None,
                );

                let frame = match surface.get_current_texture() {
                    Ok(f) => f,
                    Err(_) => {
                        surface.configure(device, cfg);
                        return;
                    }
                };
                let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
                renderer.render_frame(device, queue, &self.egui_ctx, &view, cfg.width, cfg.height, ppp, &uniforms, out);
                frame.present();

                if animating {
                    event_loop.set_control_flow(ControlFlow::Poll);
                    win.request_redraw();
                } else if cfg!(target_os = "windows") {
                    // Low-overhead cursor hit polling for smooth 80ms hover expand across all apps
                    event_loop.set_control_flow(ControlFlow::wait_duration(std::time::Duration::from_millis(28)));
                } else {
                    // Near-0% idle CPU: sleep until next input or 250ms config/clock poll
                    event_loop.set_control_flow(ControlFlow::wait_duration(std::time::Duration::from_millis(250)));
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(win) = self.window.as_ref() {
            win.request_redraw();
        }
    }
}

fn pollster_init<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context as TaskCtx, Poll, RawWaker, RawWakerVTable, Waker};
    fn noop(_: *const ()) {}
    fn clone_w(p: *const ()) -> RawWaker {
        RawWaker::new(p, &VTABLE)
    }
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

fn instance_lock_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
            return PathBuf::from(rt).join("urnav-jarvis.lock");
        }
        std::env::temp_dir().join("urnav-jarvis.lock")
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("urnav-jarvis").join("urnav-jarvis.lock");
        }
        std::env::temp_dir().join("urnav-jarvis.lock")
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        std::env::temp_dir().join("urnav-jarvis.lock")
    }
}

fn stop_existing_pid(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/PID", &pid.to_string(), "/F"])
            .status();
    }
}

struct InstanceLock {
    path: PathBuf,
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        PathBuf::from(format!("/proc/{pid}")).exists()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("tasklist")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
    }
}

/// Acquires an exclusive atomic lock file for `urnav-ui` (MSRV 1.85+ safe, zero extra deps).
/// Returns `Ok(None)` when another healthy instance already holds the lock.
/// When `replace` is true, politely stops the existing instance and waits briefly for exit.
fn acquire_single_instance_lock(replace: bool) -> Result<Option<InstanceLock>, String> {
    use std::io::Write;

    let path = instance_lock_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    for _attempt in 0..2 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                let _ = file.flush();
                return Ok(Some(InstanceLock { path }));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing_pid = std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok());
                let alive = existing_pid.is_some_and(pid_is_alive);
                if alive && !replace {
                    return Ok(None);
                }
                if alive {
                    if let Some(pid) = existing_pid {
                        stop_existing_pid(pid);
                    }
                    let deadline = Instant::now() + std::time::Duration::from_secs(3);
                    while Instant::now() < deadline && existing_pid.is_some_and(pid_is_alive) {
                        std::thread::sleep(std::time::Duration::from_millis(80));
                    }
                    if existing_pid.is_some_and(pid_is_alive) {
                        return Err("timed out waiting for previous instance to exit".into());
                    }
                }
                let _ = std::fs::remove_file(&path);
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err("could not acquire single-instance lock".into())
}
