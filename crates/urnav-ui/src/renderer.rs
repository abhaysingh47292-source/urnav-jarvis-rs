//! Unified `wgpu` + custom WGSL Liquid Glass + `egui-wgpu` renderer.
//! Renders identically to:
//! - Live transparent overlay surfaces (Linux Wayland/X11 & Windows 11)
//! - Offscreen RGBA textures saved as crisp PNGs for visual/design-token inspection

use std::path::Path;

use egui::{Context, FullOutput, Rect, ViewportId};
use egui_wgpu::{Renderer as EguiRenderer, ScreenDescriptor};

use crate::glass::{GlassPipeline, GlassUniforms};
use crate::theme::ThemeTokens;

pub struct AtollRenderer {
    pub glass: GlassPipeline,
    pub egui_renderer: EguiRenderer,
    pub format: wgpu::TextureFormat,
}

impl AtollRenderer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let glass = GlassPipeline::new(device, format);
        let egui_renderer = EguiRenderer::new(device, format, None, 1, false);
        Self {
            glass,
            egui_renderer,
            format,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        ctx: &Context,
        target_view: &wgpu::TextureView,
        width_px: u32,
        height_px: u32,
        ppp: f32,
        glass_uniforms: &GlassUniforms,
        full_output: FullOutput,
    ) {
        self.glass.update(queue, glass_uniforms);
        let paint_jobs = ctx.tessellate(full_output.shapes, ppp);
        let screen = ScreenDescriptor {
            size_in_pixels: [width_px.max(1), height_px.max(1)],
            pixels_per_point: ppp,
        };

        for (id, delta) in &full_output.textures_delta.set {
            self.egui_renderer.update_texture(device, queue, *id, delta);
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("urnav-frame-encoder"),
        });
        let user_cmds = self
            .egui_renderer
            .update_buffers(device, queue, &mut encoder, &paint_jobs, &screen);

        {
            let mut glass_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("urnav-glass-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            // Pass 1: Analytical SDF 6-layer Liquid Glass + ambient shadow
            self.glass.render(&mut glass_pass);
        }

        {
            let egui_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("urnav-egui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            let mut pass_static = egui_pass.forget_lifetime();
            // Pass 2: Crisp egui controls, vector icons, typography, charts
            self.egui_renderer
                .render(&mut pass_static, &paint_jobs, &screen);
        }

        queue.submit(user_cmds.into_iter().chain(std::iter::once(encoder.finish())));

        for id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(id);
        }
    }
}

/// Renders a single headless PNG frame of `draw_ui` over a subtle backdrop so we can
/// visually inspect every view, theme, shadow, ear curve, and alignment directly.
#[allow(clippy::too_many_arguments)]
pub fn render_snapshot_png(
    out_path: &Path,
    width_pt: u32,
    height_pt: u32,
    ppp: f32,
    theme: &ThemeTokens,
    panel_rect_pt: Rect,
    top_r_pt: f32,
    bot_r_pt: f32,
    glass_mode: f32,
    blur_intensity: f32,
    caustic: f32,
    mut draw_ui: impl FnMut(&mut egui::Ui, Rect),
) -> Result<(), String> {
    let instance = wgpu::Instance::default();
    let adapter = pollster_block(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok_or("no wgpu adapter available for offscreen snapshot")?;
    let (device, queue) = pollster_block(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("urnav-snapshot-device"),
            ..Default::default()
        },
        None,
    ))
    .map_err(|e| format!("failed to request device: {e}"))?;

    let w_px = ((width_pt as f32 * ppp).round() as u32).max(1);
    let h_px = ((height_pt as f32 * ppp).round() as u32).max(1);
    // Use non-sRGB Rgba8Unorm as egui-wgpu prefers — zero double-gamma, crisp exact hex tones
    let format = wgpu::TextureFormat::Rgba8Unorm;

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snapshot-target"),
        size: wgpu::Extent3d {
            width: w_px,
            height: h_px,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

    let mut renderer = AtollRenderer::new(&device, format);
    let ctx = Context::default();
    crate::fonts::install_fonts(&ctx);
    ctx.set_pixels_per_point(ppp);

    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width_pt as f32, height_pt as f32),
        )),
        viewport_id: ViewportId::ROOT,
        ..Default::default()
    };

    // Pass 1 allocates the full font atlas and settles layout; apply its texture delta cleanly
    let mut output1 = ctx.run(raw.clone(), |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                draw_ui(ui, panel_rect_pt);
            });
    });
    for (id, delta) in &output1.textures_delta.set {
        renderer.egui_renderer.update_texture(&device, &queue, *id, delta);
    }
    output1.textures_delta.set.clear();

    // Pass 2 renders final settled typography/layout at 100% opacity (zero Area fade-in)
    let output = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                draw_ui(ui, panel_rect_pt);
            });
    });

    let uniforms = GlassUniforms::from_theme(
        theme,
        [w_px as f32, h_px as f32],
        [
            panel_rect_pt.center().x * ppp,
            panel_rect_pt.center().y * ppp,
        ],
        [panel_rect_pt.width() * ppp, panel_rect_pt.height() * ppp],
        top_r_pt * ppp,
        bot_r_pt * ppp,
        glass_mode,
        1.2,
        blur_intensity,
        1.0,
        caustic,
    );

    renderer.render_frame(
        &device,
        &queue,
        &ctx,
        &view,
        w_px,
        h_px,
        ppp,
        &uniforms,
        output,
    );

    // Readback texture to CPU PNG over a clean showcase wallpaper backdrop
    let bytes_per_row = align_up(w_px * 4, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("snapshot-readback"),
        size: (bytes_per_row * h_px) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &read_buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(h_px),
            },
        },
        wgpu::Extent3d {
            width: w_px,
            height: h_px,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(enc.finish()));

    let slice = read_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv()
        .map_err(|e| format!("map recv failed: {e}"))?
        .map_err(|e| format!("map failed: {e}"))?;

    let mapped = slice.get_mapped_range();
    let mut img = image::RgbaImage::new(w_px, h_px);
    for y in 0..h_px {
        let row_start = (y * bytes_per_row) as usize;
        let fy = y as f32 / h_px as f32;
        for x in 0..w_px {
            let fx = x as f32 / w_px as f32;
            let i = row_start + (x * 4) as usize;
            let sr = mapped[i] as f32 / 255.0;
            let sg = mapped[i + 1] as f32 / 255.0;
            let sb = mapped[i + 2] as f32 / 255.0;
            let sa = mapped[i + 3] as f32 / 255.0;
            // Subtle desktop backdrop so glass translucency, ear curves & shadows are clearly visible
            let (br, bg, bb) = if theme.is_light {
                (0.84 - fy * 0.10 + fx * 0.04, 0.80 - fy * 0.08, 0.74 - fy * 0.06)
            } else {
                (0.11 + fx * 0.07 - fy * 0.04, 0.14 + fy * 0.05, 0.21 + (1.0 - fx) * 0.08)
            };
            let inv = 1.0 - sa;
            let or = (sr + br * inv).clamp(0.0, 1.0);
            let og = (sg + bg * inv).clamp(0.0, 1.0);
            let ob = (sb + bb * inv).clamp(0.0, 1.0);
            img.put_pixel(
                x,
                y,
                image::Rgba([(or * 255.0) as u8, (og * 255.0) as u8, (ob * 255.0) as u8, 255]),
            );
        }
    }
    drop(mapped);
    read_buf.unmap();
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    img.save(out_path).map_err(|e| format!("failed to save PNG: {e}"))?;
    Ok(())
}

fn align_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align) * align
}

/// Minimal dependency-free single-future executor for synchronous `wgpu` init.
fn pollster_block<F: std::future::Future>(fut: F) -> F::Output {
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
