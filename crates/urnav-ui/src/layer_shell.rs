//! Native Linux Wayland `zwlr_layer_shell_v1` overlay host (`Layer::Overlay`, namespace
//! `"urnav-jarvis"`).
//!
//! Why this fixes BOTH positioning and Liquid Glass distortion on KDE KWin / Hyprland / Sway:
//! - True top-edge anchoring (`Anchor::TOP`, `TOP | LEFT`, `TOP | RIGHT`) with exact
//!   `top_margin_pt` updated dynamically on `config.toml` hot-reload.
//! - Not a regular `xdg_toplevel` window: zero titlebar, zero taskbar/Alt-Tab entry, zero
//!   window decorations, and bypasses window-level KWin blur/glass rules.
//! - Dynamic `wl_surface::set_input_region` tracks the exact animated pill/notch silhouette
//!   so clicks outside the visible island pass straight through to apps underneath.
//! - Dynamic `KeyboardInteractivity`: `None` when collapsed/compact (zero focus steal),
//!   `OnDemand` when expanded so typing in the command bar, search, notes, and terminal works.

use std::ptr::NonNull;
use std::time::Instant;

use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, registry_handlers,
};
use urnav_core::config::{ConfigWatcher, IslandStyle, PillPosition};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};

use crate::fonts;
use crate::glass::GlassUniforms;
use crate::renderer::AtollRenderer;
use crate::state::{IslandApp, IslandShellState};
use crate::theme::ThemeTokens;
use crate::views;

const SIDE_MARGIN_PT: i32 = 10;
const SHADOW_PAD_X: f32 = 28.0;
const SHADOW_PAD_TOP_PILL: f32 = 8.0;
const SHADOW_PAD_BOT: f32 = 22.0;

/// Returns `Ok(true)` if the session ran on native Wayland `zwlr_layer_shell_v1` and exited
/// cleanly, or `Err(reason)` when the caller should fall back to `winit` (e.g. GNOME/X11).
pub fn run(state: IslandApp, watcher: ConfigWatcher) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("wayland connect failed: {e}"))?;
    let (globals, mut event_queue) = registry_queue_init::<LayerApp>(&conn)
        .map_err(|e| format!("wayland registry init failed: {e}"))?;
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor unavailable: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| format!("zwlr_layer_shell_v1 unavailable: {e}"))?;

    let wl_surface = compositor.create_surface(&qh);
    let output_state = OutputState::new(&globals, &qh);
    let target_output = output_state
        .outputs()
        .nth(state.config.appearance.monitor_index);
    let layer = layer_shell.create_layer_surface(
        &qh,
        wl_surface.clone(),
        Layer::Overlay,
        Some("urnav-jarvis"),
        target_output.as_ref(),
    );
    apply_anchor(
        &layer,
        state.config.appearance.pill_position,
        state.config.appearance.top_margin_pt,
        state.config.appearance.offset_x_pt,
        state.config.appearance.offset_y_pt,
    );
    let (init_w, init_h) = desired_surface_size(&state);
    layer.set_size(init_w, init_h);
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    wl_surface.set_opaque_region(None);
    // True compositor backdrop blur clipped strictly to the rounded pill/notch geometry
    let bg_effect_mgr: Option<ExtBackgroundEffectManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    let bg_effect_surface = bg_effect_mgr
        .as_ref()
        .map(|mgr| mgr.get_background_effect(&wl_surface, &qh, ()));
    if bg_effect_surface.is_some() {
        eprintln!("urnav: ext_background_effect_v1 bound — clipped Liquid Glass blur enabled");
    } else {
        eprintln!("urnav: ext_background_effect_v1 unavailable — using shader frosted glass fallback");
    }
    layer.commit();

    let mut app = LayerApp {
        registry_state: RegistryState::new(&globals),
        output_state,
        seat_state: SeatState::new(&globals, &qh),
        compositor,
        layer,
        _bg_effect_mgr: bg_effect_mgr,
        bg_effect_surface,
        last_blur_sig: None,
        state,
        watcher,
        pointer: None,
        keyboard: None,
        egui_ctx: Context::default(),
        pending_events: Vec::new(),
        modifiers: Modifiers::NONE,
        pointer_pos: Pos2::ZERO,
        configured: false,
        exit: false,
        scale_factor: 1,
        surf_w_pt: init_w,
        surf_h_pt: init_h,
        width_px: init_w,
        height_px: init_h,
        last_anchor: (
            PillPosition::TopCenter,
            -1,
            0,
            0,
        ),
        last_kb_interactive: false,
        last_input_rect: None,
        last_frame: Instant::now(),
        needs_redraw: true,
        frame_pending: false,
        surface: None,
        device: None,
        queue: None,
        surface_cfg: None,
        renderer: None,
    };
    app.last_anchor = (
        app.state.config.appearance.pill_position,
        app.state.config.appearance.top_margin_pt.round() as i32,
        app.state.config.appearance.offset_x_pt.round() as i32,
        app.state.config.appearance.offset_y_pt.round() as i32,
    );
    fonts::install_fonts(&app.egui_ctx);

    // Wait for initial layer-surface configure before creating the wgpu surface
    while !app.configured && !app.exit {
        event_queue
            .blocking_dispatch(&mut app)
            .map_err(|e| format!("wayland dispatch failed: {e}"))?;
    }
    if app.exit {
        return Ok(());
    }

    // Create wgpu surface directly from raw wl_display + wl_surface handles
    let display_ptr = NonNull::new(conn.backend().display_ptr().cast())
        .ok_or("null wl_display pointer")?;
    let surface_ptr = NonNull::new(app.layer.wl_surface().id().as_ptr().cast())
        .ok_or("null wl_surface pointer")?;
    let instance = wgpu::Instance::default();
    let surface = unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display_ptr)),
                raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface_ptr)),
            })
            .map_err(|e| format!("wgpu wayland surface creation failed: {e}"))?
    };

    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .ok_or("no compatible wgpu adapter")?;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
        .map_err(|e| format!("wgpu request_device failed: {e}"))?;

    let caps = surface.get_capabilities(&adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| !f.is_srgb())
        .unwrap_or(caps.formats[0]);
    let alpha_mode = if caps
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
    {
        wgpu::CompositeAlphaMode::PreMultiplied
    } else {
        caps.alpha_modes[0]
    };

    app.width_px = app.surf_w_pt * app.scale_factor.max(1) as u32;
    app.height_px = app.surf_h_pt * app.scale_factor.max(1) as u32;
    let sc = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: app.width_px.max(1),
        height: app.height_px.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &sc);
    app.renderer = Some(AtollRenderer::new(&device, format));
    app.surface = Some(surface);
    app.device = Some(device);
    app.queue = Some(queue);
    app.surface_cfg = Some(sc);

    app.state.run_health_probe();
    eprintln!(
        "urnav: native Wayland layer-shell overlay active (position={:?}, margin={}pt, alpha={alpha_mode:?})",
        app.state.config.appearance.pill_position,
        app.state.config.appearance.top_margin_pt.round() as i32
    );

    // Main event loop: 120Hz silky while animating, low-CPU sleep when settled
    let mut last_clock_key = chrono::Local::now().format("%H:%M:%S").to_string();
    while !app.exit {
        // Dispatch all pending Wayland events without blocking
        let _ = event_queue.dispatch_pending(&mut app);

        // Wake immediately on async brain replies, Live Test results, MPRIS art loads
        if app.state.drain_async_with_ctx(&app.egui_ctx) {
            app.needs_redraw = true;
        }

        // Hot-reload config.toml (theme, accent, style, anchor position, top margin, springs!)
        if let Some(new_cfg) = app.watcher.poll() {
            app.state.apply_config_reload(new_cfg);
            app.sync_layer_props();
            app.needs_redraw = true;
        }
        if app.state.request_open_config {
            app.state.request_open_config = false;
            spawn_standalone_config();
        }

        let fmt = if app.state.shell == IslandShellState::Expanded && app.state.tab == crate::state::HubTab::Clock {
            "%H:%M:%S"
        } else {
            "%H:%M"
        };
        let now_key = chrono::Local::now().format(fmt).to_string();
        if now_key != last_clock_key {
            last_clock_key = now_key;
            app.needs_redraw = true;
        }

        if app.needs_redraw && !app.frame_pending {
            let animating = app.render_frame(&qh);
            app.sync_layer_props();
            app.needs_redraw = animating;
        }

        let _ = conn.flush();
        if let Some(guard) = conn.prepare_read() {
            let fd = guard.connection_fd();
            let timeout_ms = if app.needs_redraw || !app.state.pending_actions.is_empty() { 10 } else { 200 };
            let ready = libc_pollfd(fd, timeout_ms);
            if ready > 0 {
                let _ = guard.read();
            } else {
                drop(guard);
            }
        }
    }
    Ok(())
}

/// Fixed max expanded bounding box — NEVER resized during expand/collapse animations!
/// Eliminates synthetic Wayland PointerLeave/PointerEnter thrashing completely.
fn desired_surface_size(state: &IslandApp) -> (u32, u32) {
    let max_w = state.config.appearance.bar_width_pt.max(724.0) + SHADOW_PAD_X * 2.0 + 112.0;
    let top_pad = match state.config.appearance.island_style {
        IslandStyle::Notch => 0.0,
        IslandStyle::Pill => SHADOW_PAD_TOP_PILL,
    };
    let max_h = state.config.appearance.bar_height_pt.max(388.0) + 64.0 + top_pad + SHADOW_PAD_BOT;
    ((max_w.ceil() as u32).clamp(820, 1080), (max_h.ceil() as u32).clamp(440, 560))
}

fn spawn_standalone_config() {
    let bin_name = if cfg!(target_os = "windows") { "urnav-config.exe" } else { "urnav-config" };
    if let Ok(exe) = std::env::current_exe() {
        let sibling = exe.with_file_name(bin_name);
        if sibling.exists() && std::process::Command::new(&sibling).spawn().is_ok() {
            return;
        }
    }
    let _ = std::process::Command::new(bin_name).spawn();
}

fn apply_anchor(layer: &LayerSurface, pos: PillPosition, top_margin_pt: f32, offset_x_pt: f32, offset_y_pt: f32) {
    let top = (top_margin_pt + offset_y_pt).round().clamp(0.0, 144.0) as i32;
    let ox = offset_x_pt.round().clamp(-400.0, 400.0) as i32;
    let (anchor, left, right) = match pos {
        PillPosition::TopCenter => {
            if ox >= 0 {
                (Anchor::TOP, ox, 0)
            } else {
                (Anchor::TOP, 0, -ox)
            }
        }
        PillPosition::TopLeft => (Anchor::TOP | Anchor::LEFT, (SIDE_MARGIN_PT + ox).max(0), 0),
        PillPosition::TopRight => (Anchor::TOP | Anchor::RIGHT, 0, (SIDE_MARGIN_PT - ox).max(0)),
    };
    layer.set_anchor(anchor);
    layer.set_margin(top, right, 0, left);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BlurRegionSig {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    top_r: i32,
    bot_r: i32,
    is_pill: bool,
    enable_blur: bool,
}

struct LayerApp {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    layer: LayerSurface,
    _bg_effect_mgr: Option<ExtBackgroundEffectManagerV1>,
    bg_effect_surface: Option<ExtBackgroundEffectSurfaceV1>,
    last_blur_sig: Option<BlurRegionSig>,
    state: IslandApp,
    watcher: ConfigWatcher,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    egui_ctx: Context,
    pending_events: Vec<Event>,
    modifiers: Modifiers,
    pointer_pos: Pos2,
    configured: bool,
    exit: bool,
    scale_factor: i32,
    surf_w_pt: u32,
    surf_h_pt: u32,
    width_px: u32,
    height_px: u32,
    last_anchor: (PillPosition, i32, i32, i32),
    last_kb_interactive: bool,
    last_input_rect: Option<(i32, i32, i32, i32)>,
    last_frame: Instant,
    needs_redraw: bool,
    frame_pending: bool,
    surface: Option<wgpu::Surface<'static>>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<AtollRenderer>,
}

impl LayerApp {
    fn panel_rect(&self) -> Rect {
        let win_w = self.surf_w_pt as f32;
        let pw = self.state.motion.width.value;
        let ph = self.state.motion.height.value;
        let top_y = match self.state.config.appearance.island_style {
            IslandStyle::Notch => 0.0,
            IslandStyle::Pill => SHADOW_PAD_TOP_PILL,
        };
        let x = match self.state.config.appearance.pill_position {
            PillPosition::TopCenter => (win_w - pw) * 0.5,
            PillPosition::TopLeft => 12.0,
            PillPosition::TopRight => (win_w - pw - 12.0).max(0.0),
        };
        Rect::from_min_size(pos2(x, top_y), vec2(pw, ph))
    }

    fn sync_layer_props(&mut self) {
        let pos = self.state.config.appearance.pill_position;
        let margin = self.state.config.appearance.top_margin_pt.round() as i32;
        let ox = self.state.config.appearance.offset_x_pt.round() as i32;
        let oy = self.state.config.appearance.offset_y_pt.round() as i32;
        if (pos, margin, ox, oy) != self.last_anchor {
            apply_anchor(
                &self.layer,
                pos,
                self.state.config.appearance.top_margin_pt,
                self.state.config.appearance.offset_x_pt,
                self.state.config.appearance.offset_y_pt,
            );
            self.last_anchor = (pos, margin, ox, oy);
        }

        // Fixed surface bounding box: ONLY resize when the user changes geometry settings in config.toml.
        // Never resize during expand/collapse transitions (kills Wayland hover bounce completely).
        let (want_w, want_h) = desired_surface_size(&self.state);
        if want_w != self.surf_w_pt || want_h != self.surf_h_pt {
            self.surf_w_pt = want_w;
            self.surf_h_pt = want_h;
            self.layer.set_size(want_w, want_h);
            let ppp = self.scale_factor.max(1) as u32;
            self.width_px = want_w * ppp;
            self.height_px = want_h * ppp;
            if let (Some(s), Some(d), Some(cfg)) = (self.surface.as_ref(), self.device.as_ref(), self.surface_cfg.as_mut()) {
                cfg.width = self.width_px.max(1);
                cfg.height = self.height_px.max(1);
                s.configure(d, cfg);
            }
            self.layer.wl_surface().set_opaque_region(None);
        }

        let want_kb = self.state.shell == IslandShellState::Expanded;
        if want_kb != self.last_kb_interactive {
            self.layer.set_keyboard_interactivity(if want_kb {
                KeyboardInteractivity::OnDemand
            } else {
                KeyboardInteractivity::None
            });
            self.last_kb_interactive = want_kb;
        }

        self.layer.commit();
    }

    /// Updates `wl_surface::set_input_region` ONLY when the shell state settles (or toast/OSD toggles),
    /// using the exact settled target rect so clicks pass through outer transparent pixels with zero thrashing.
    fn update_input_region(&mut self, qh: &QueueHandle<Self>) {
        let settled = self.state.motion.width.is_settled(2.5) && self.state.motion.height.is_settled(2.5);
        if self.last_input_rect.is_some() && !settled {
            return;
        }
        let win_w = self.surf_w_pt as f32;
        let pw = self.state.motion.width.target;
        let ph = self.state.motion.height.target;
        let top_y = match self.state.config.appearance.island_style {
            IslandStyle::Notch => 0.0,
            IslandStyle::Pill => SHADOW_PAD_TOP_PILL,
        };
        let px = match self.state.config.appearance.pill_position {
            PillPosition::TopCenter => (win_w - pw) * 0.5,
            PillPosition::TopLeft => 12.0,
            PillPosition::TopRight => (win_w - pw - 12.0).max(0.0),
        };
        let sw = self.surf_w_pt as i32;
        let sh = self.surf_h_pt as i32;
        let mut rx = (px - 6.0).max(0.0).floor() as i32;
        let ry = top_y.max(0.0).floor() as i32;
        let mut rw = (pw + 12.0).ceil() as i32;
        let mut rh = (ph + 8.0).ceil() as i32;
        if self.state.osd.is_some() {
            rw = (rw + 104).min((sw - rx).max(1));
            rh = (rh + 28).min((sh - ry).max(1));
        }
        if self.state.toast.is_some() {
            let toast_l = ((win_w - 540.0) * 0.5).floor() as i32;
            let right_edge = (rx + rw).max(toast_l + 540).min(sw);
            rx = rx.min(toast_l.max(0));
            rw = (right_edge - rx).max(1);
            rh = (rh + 44).min((sh - ry).max(1));
        }
        rx = rx.clamp(0, sw.max(1));
        rw = rw.clamp(1, (sw - rx).max(1));
        rh = rh.clamp(1, (sh - ry).max(1));
        let next_rect = (rx, ry, rw, rh);
        if self.last_input_rect == Some(next_rect) {
            return;
        }
        let region = self.compositor.wl_compositor().create_region(qh, ());
        region.add(rx, ry, rw, rh);
        self.layer.wl_surface().set_input_region(Some(&region));
        region.destroy();
        self.last_input_rect = Some(next_rect);
    }

    /// Updates `ext_background_effect_surface_v1::set_blur_region` with scanline strips matching
    /// the exact rounded Pill/Notch silhouette (inset by 1pt so zero halo leaks outside glass).
    fn update_blur_region(&mut self, qh: &QueueHandle<Self>) {
        let Some(ref effect) = self.bg_effect_surface else {
            return;
        };
        let pr = self.panel_rect();
        let is_pill = matches!(self.state.config.appearance.island_style, IslandStyle::Pill);
        let enable_blur = self.state.config.appearance.blur_intensity > 0.04
            && self.state.config.appearance.theme != urnav_core::config::ThemePreset::SolidMinimal;
        let top_r = self.state.motion.top_radius.value;
        let bot_r = self.state.motion.bottom_radius.value;
        let sig = BlurRegionSig {
            x: pr.left().round() as i32,
            y: pr.top().round() as i32,
            w: pr.width().round() as i32,
            h: pr.height().round() as i32,
            top_r: top_r.round() as i32,
            bot_r: bot_r.round() as i32,
            is_pill,
            enable_blur,
        };
        if self.last_blur_sig == Some(sig) {
            return;
        }
        self.last_blur_sig = Some(sig);

        if !enable_blur {
            effect.set_blur_region(None);
            return;
        }

        let region = self.compositor.wl_compositor().create_region(qh, ());
        let x0 = pr.left().round() as i32;
        let y0 = pr.top().round() as i32;
        let w = pr.width().round() as i32;
        let h = pr.height().round() as i32;
        let ear_r = if is_pill { 0.0 } else { top_r.clamp(0.0, 26.0) };
        let body_x0 = x0 + ear_r.round() as i32 + 1;
        let body_w = (w - (ear_r.round() as i32 * 2) - 2).max(1);
        let br = bot_r.clamp(0.0, (body_w as f32 * 0.48).min(h as f32 * 0.48));
        let band = 2i32;

        let mut dy = 0i32;
        while dy < h {
            let bh = band.min(h - dy);
            let yc = dy as f32 + bh as f32 * 0.5;
            let mut inset_l = 0.0f32;
            let mut inset_r = 0.0f32;

            if is_pill && yc < br {
                let d = br - yc;
                let span = (br * br - d * d).max(0.0).sqrt();
                inset_l = (br - span).max(0.0);
                inset_r = inset_l;
            }
            if yc > h as f32 - br {
                let d = yc - (h as f32 - br);
                let span = (br * br - d * d).max(0.0).sqrt();
                let bot_in = (br - span).max(0.0);
                inset_l = inset_l.max(bot_in);
                inset_r = inset_r.max(bot_in);
            }

            let sx = body_x0 + inset_l.ceil() as i32;
            let sw = (body_w - inset_l.ceil() as i32 - inset_r.ceil() as i32).max(0);
            if sw > 0 {
                region.add(sx, y0 + dy, sw, bh);
            }
            dy += band;
        }
        effect.set_blur_region(Some(&region));
        region.destroy();
    }

    fn render_frame(&mut self, qh: &QueueHandle<Self>) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;
        let _ = self.state.drain_async_with_ctx(&self.egui_ctx);
        let animating = self.state.tick(dt);
        self.state.sync_artwork_texture(&self.egui_ctx);
        let panel_rect = self.panel_rect();

        self.update_input_region(qh);
        self.update_blur_region(qh);

        let (Some(surface), Some(device), Some(queue), Some(cfg), Some(renderer)) = (
            self.surface.as_ref(),
            self.device.as_ref(),
            self.queue.as_ref(),
            self.surface_cfg.as_ref(),
            self.renderer.as_mut(),
        ) else {
            return animating;
        };

        let ppp = self.scale_factor.max(1) as f32;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.surf_w_pt as f32, self.surf_h_pt as f32))),
            events: std::mem::take(&mut self.pending_events),
            modifiers: self.modifiers,
            time: Some(self.state.start_time.elapsed().as_secs_f64()),
            ..Default::default()
        };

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
        let music_rgb = if self.state.media.playing {
            Some([
                self.state.artwork_rgb[0] as f32 / 255.0,
                self.state.artwork_rgb[1] as f32 / 255.0,
                self.state.artwork_rgb[2] as f32 / 255.0,
            ])
        } else {
            None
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
            music_rgb,
        );

        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => {
                surface.configure(device, cfg);
                return true;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        renderer.render_frame(device, queue, &self.egui_ctx, &view, cfg.width, cfg.height, ppp, &uniforms, out);

        // Request next compositor frame callback only when actively animating
        if animating {
            let wl = self.layer.wl_surface();
            wl.frame(qh, wl.clone());
            self.frame_pending = true;
        }
        frame.present();
        animating
    }
}

/// Tiny poll wrapper on the Wayland socket fd without pulling an extra polling crate.
fn libc_pollfd(fd: std::os::fd::BorrowedFd<'_>, timeout_ms: i32) -> i32 {
    use std::os::fd::AsRawFd;
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    const POLLIN: i16 = 0x0001;
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    }
    let mut pfd = PollFd {
        fd: fd.as_raw_fd(),
        events: POLLIN,
        revents: 0,
    };
    unsafe { poll(&mut pfd, 1, timeout_ms) }
}

impl CompositorHandler for LayerApp {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, new_factor: i32) {
        self.scale_factor = new_factor.max(1);
        surface.set_buffer_scale(self.scale_factor);
        self.width_px = self.surf_w_pt * self.scale_factor as u32;
        self.height_px = self.surf_h_pt * self.scale_factor as u32;
        if let (Some(s), Some(d), Some(cfg)) = (self.surface.as_ref(), self.device.as_ref(), self.surface_cfg.as_mut()) {
            cfg.width = self.width_px;
            cfg.height = self.height_px;
            s.configure(d, cfg);
        }
        self.needs_redraw = true;
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.frame_pending = false;
        self.needs_redraw = true;
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for LayerApp {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for LayerApp {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &LayerSurface, _configure: LayerSurfaceConfigure, _: u32) {
        self.configured = true;
        self.update_input_region(qh);
        self.update_blur_region(qh);
        self.needs_redraw = true;
    }
}

impl SeatHandler for LayerApp {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(p) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(p);
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let kb = seat.get_keyboard(qh, ());
            self.keyboard = Some(kb);
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer
            && let Some(p) = self.pointer.take()
        {
            p.release();
        }
        if capability == Capability::Keyboard
            && let Some(k) = self.keyboard.take()
        {
            k.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for LayerApp {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let pos = pos2(ev.position.0 as f32, ev.position.1 as f32);
            self.pointer_pos = pos;
            match ev.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    self.pending_events.push(Event::PointerMoved(pos));
                }
                PointerEventKind::Leave { .. } => {
                    self.pending_events.push(Event::PointerGone);
                }
                PointerEventKind::Press { button, .. } => {
                    if let Some(btn) = linux_button(button) {
                        self.pending_events.push(Event::PointerButton {
                            pos,
                            button: btn,
                            pressed: true,
                            modifiers: self.modifiers,
                        });
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if let Some(btn) = linux_button(button) {
                        self.pending_events.push(Event::PointerButton {
                            pos,
                            button: btn,
                            pressed: false,
                            modifiers: self.modifiers,
                        });
                    }
                }
                PointerEventKind::Axis { horizontal, vertical, .. } => {
                    self.pending_events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(-horizontal.absolute as f32, -vertical.absolute as f32),
                        modifiers: self.modifiers,
                    });
                }
            }
        }
        self.needs_redraw = true;
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for LayerApp {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                state.modifiers.shift = (mods_depressed & 1) != 0;
                state.modifiers.ctrl = (mods_depressed & 4) != 0;
                state.modifiers.alt = (mods_depressed & 8) != 0;
                state.modifiers.command = state.modifiers.ctrl;
            }
            wl_keyboard::Event::Key { key, state: kstate, .. } => {
                let pressed = matches!(kstate, WEnum::Value(wl_keyboard::KeyState::Pressed));
                if let Some((ek, ch)) = evdev_to_egui(key, state.modifiers.shift) {
                    state.pending_events.push(Event::Key {
                        key: ek,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: state.modifiers,
                    });
                    if pressed && let Some(text) = ch && !state.modifiers.ctrl && !state.modifiers.alt {
                        state.pending_events.push(Event::Text(text.to_string()));
                    }
                }
                if pressed && key == 1 && state.state.shell == IslandShellState::Expanded {
                    state.state.set_shell_state(IslandShellState::Collapsed);
                }
                state.needs_redraw = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wayland_client::protocol::wl_region::WlRegion, ()> for LayerApp {
    fn event(_: &mut Self, _: &wayland_client::protocol::wl_region::WlRegion, _: wayland_client::protocol::wl_region::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for LayerApp {
    fn event(
        _: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        _: wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {}
}

impl Dispatch<ExtBackgroundEffectSurfaceV1, ()> for LayerApp {
    fn event(
        _: &mut Self,
        _: &ExtBackgroundEffectSurfaceV1,
        _: wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {}
}

impl ProvidesRegistryState for LayerApp {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(LayerApp);
delegate_output!(LayerApp);
delegate_layer!(LayerApp);
delegate_seat!(LayerApp);
delegate_pointer!(LayerApp);
delegate_registry!(LayerApp);

fn linux_button(code: u32) -> Option<PointerButton> {
    match code {
        272 => Some(PointerButton::Primary),
        273 => Some(PointerButton::Secondary),
        274 => Some(PointerButton::Middle),
        _ => None,
    }
}

fn evdev_to_egui(code: u32, shift: bool) -> Option<(Key, Option<&'static str>)> {
    let pair = match code {
        1 => (Key::Escape, None),
        14 => (Key::Backspace, None),
        15 => (Key::Tab, None),
        28 => (Key::Enter, None),
        57 => (Key::Space, Some(" ")),
        103 => (Key::ArrowUp, None),
        105 => (Key::ArrowLeft, None),
        106 => (Key::ArrowRight, None),
        108 => (Key::ArrowDown, None),
        111 => (Key::Delete, None),
        16 => (Key::Q, Some(if shift { "Q" } else { "q" })),
        17 => (Key::W, Some(if shift { "W" } else { "w" })),
        18 => (Key::E, Some(if shift { "E" } else { "e" })),
        19 => (Key::R, Some(if shift { "R" } else { "r" })),
        20 => (Key::T, Some(if shift { "T" } else { "t" })),
        21 => (Key::Y, Some(if shift { "Y" } else { "y" })),
        22 => (Key::U, Some(if shift { "U" } else { "u" })),
        23 => (Key::I, Some(if shift { "I" } else { "i" })),
        24 => (Key::O, Some(if shift { "O" } else { "o" })),
        25 => (Key::P, Some(if shift { "P" } else { "p" })),
        30 => (Key::A, Some(if shift { "A" } else { "a" })),
        31 => (Key::S, Some(if shift { "S" } else { "s" })),
        32 => (Key::D, Some(if shift { "D" } else { "d" })),
        33 => (Key::F, Some(if shift { "F" } else { "f" })),
        34 => (Key::G, Some(if shift { "G" } else { "g" })),
        35 => (Key::H, Some(if shift { "H" } else { "h" })),
        36 => (Key::J, Some(if shift { "J" } else { "j" })),
        37 => (Key::K, Some(if shift { "K" } else { "k" })),
        38 => (Key::L, Some(if shift { "L" } else { "l" })),
        44 => (Key::Z, Some(if shift { "Z" } else { "z" })),
        45 => (Key::X, Some(if shift { "X" } else { "x" })),
        46 => (Key::C, Some(if shift { "C" } else { "c" })),
        47 => (Key::V, Some(if shift { "V" } else { "v" })),
        48 => (Key::B, Some(if shift { "B" } else { "b" })),
        49 => (Key::N, Some(if shift { "N" } else { "n" })),
        50 => (Key::M, Some(if shift { "M" } else { "m" })),
        2 => (Key::Num1, Some(if shift { "!" } else { "1" })),
        3 => (Key::Num2, Some(if shift { "@" } else { "2" })),
        4 => (Key::Num3, Some(if shift { "#" } else { "3" })),
        5 => (Key::Num4, Some(if shift { "$" } else { "4" })),
        6 => (Key::Num5, Some(if shift { "%" } else { "5" })),
        7 => (Key::Num6, Some(if shift { "^" } else { "6" })),
        8 => (Key::Num7, Some(if shift { "&" } else { "7" })),
        9 => (Key::Num8, Some(if shift { "*" } else { "8" })),
        10 => (Key::Num9, Some(if shift { "(" } else { "9" })),
        11 => (Key::Num0, Some(if shift { ")" } else { "0" })),
        12 => (Key::Minus, Some(if shift { "_" } else { "-" })),
        13 => (Key::Equals, Some(if shift { "+" } else { "=" })),
        39 => (Key::Semicolon, Some(if shift { ":" } else { ";" })),
        40 => (Key::Quote, Some(if shift { "\"" } else { "'" })),
        51 => (Key::Comma, Some(if shift { "<" } else { "," })),
        52 => (Key::Period, Some(if shift { ">" } else { "." })),
        53 => (Key::Slash, Some(if shift { "?" } else { "/" })),
        _ => return None,
    };
    Some(pair)
}

fn block_on<F: std::future::Future>(fut: F) -> F::Output {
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
