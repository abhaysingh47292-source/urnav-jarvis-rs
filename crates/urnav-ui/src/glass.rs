//! GPU Liquid Glass renderer (`wgpu` + `glass.wgsl`) used by both the Dynamic Island
//! shell (`urnav-ui`) and the standalone companion app (`urnav-config`).
//! Supports live window surfaces AND headless offscreen PNG snapshot rendering.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::theme::ThemeTokens;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GlassUniforms {
    pub resolution: [f32; 2],
    pub panel_center: [f32; 2],
    pub panel_size: [f32; 2],
    pub radii: [f32; 2],
    pub shell_core: [f32; 4],
    pub shell_top: [f32; 4],
    pub rim_top: [f32; 4],
    pub rim_bottom: [f32; 4],
    pub fresnel_color: [f32; 4],
    pub shadow_color: [f32; 4],
    pub accent_caustic: [f32; 4],
    pub params: [f32; 4], // x = mode (0 notch, 1 pill, 2 card), y = time, z = grain/blur, w = drop_progress
    pub extra: [f32; 4],  // x = specular_rim (0..1.5), y = edge_intensity (0..1.5), z = edge_mode (0 idle, 1 ai, 2 music), w = music_phase
}

impl GlassUniforms {
    #[allow(clippy::too_many_arguments)]
    pub fn from_theme(
        theme: &ThemeTokens,
        res_px: [f32; 2],
        panel_center_px: [f32; 2],
        panel_size_px: [f32; 2],
        top_r_px: f32,
        bot_r_px: f32,
        mode: f32,
        time: f32,
        blur_intensity: f32,
        drop_progress: f32,
        caustic_energy: f32,
    ) -> Self {
        Self {
            resolution: res_px,
            panel_center: panel_center_px,
            panel_size: panel_size_px,
            radii: [top_r_px, bot_r_px],
            shell_core: theme.shell_core,
            shell_top: theme.shell_top,
            rim_top: theme.rim_top,
            rim_bottom: theme.rim_bottom,
            fresnel_color: theme.fresnel,
            shadow_color: theme.shadow,
            accent_caustic: [
                theme.accent_f32[0],
                theme.accent_f32[1],
                theme.accent_f32[2],
                caustic_energy.clamp(0.0, 1.0),
            ],
            params: [mode, time, blur_intensity.clamp(0.0, 1.0), drop_progress],
            extra: [0.90, 0.78, 0.0, 0.0],
        }
    }

    pub fn with_specular_rim(mut self, rim: f32) -> Self {
        self.extra[0] = rim.clamp(0.0, 1.5);
        self
    }

    pub fn with_edge_lighting(mut self, enabled: bool, intensity: f32, mode: f32, accent_override: Option<[f32; 3]>) -> Self {
        self.extra[1] = if enabled { intensity.clamp(0.0, 1.5) } else { 0.0 };
        self.extra[2] = mode;
        if let Some(rgb) = accent_override {
            self.accent_caustic[0] = rgb[0];
            self.accent_caustic[1] = rgb[1];
            self.accent_caustic[2] = rgb[2];
        }
        self
    }
}

pub struct GlassPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl GlassPipeline {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("urnav-liquid-glass-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });

        let initial = GlassUniforms {
            resolution: [800.0, 400.0],
            panel_center: [400.0, 100.0],
            panel_size: [640.0, 200.0],
            radii: [19.0, 24.0],
            shell_core: [0.02, 0.024, 0.031, 0.92],
            shell_top: [0.078, 0.09, 0.118, 0.90],
            rim_top: [1.0, 1.0, 1.0, 0.24],
            rim_bottom: [1.0, 1.0, 1.0, 0.06],
            fresnel_color: [0.85, 0.92, 1.0, 0.075],
            shadow_color: [0.0, 0.0, 0.0, 0.62],
            accent_caustic: [1.0, 0.42, 0.0, 0.0],
            params: [0.0, 0.0, 0.8, 1.0],
            extra: [0.85, 0.0, 0.0, 0.0],
        };

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("glass-uniforms"),
            contents: bytemuck::bytes_of(&initial),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass-bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass-pipeline-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass-render-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            pipeline,
            uniform_buf,
            bind_group,
        }
    }

    pub fn update(&self, queue: &wgpu::Queue, uniforms: &GlassUniforms) {
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(uniforms));
    }

    pub fn render<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
