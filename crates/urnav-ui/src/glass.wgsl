// Urnav Jarvis v2 — Atoll Liquid Glass & Analytical SDF Notch/Pill Shader (WGSL)
// Zero jagged edges at any DPI: uses fwidth-antialiased analytical SDFs for:
//   mode 0 = NotchShape (concave quadratic top ears fused to top edge + convex bottom)
//   mode 1 = DynamicIslandPillShape (continuous squircle floating capsule)
//   mode 2 = BottomRoundedRectangle / Liquid Glass Card (for urnav-config & panels)

struct GlassUniforms {
    resolution: vec2<f32>,
    panel_center: vec2<f32>,
    panel_size: vec2<f32>,
    radii: vec2<f32>,          // x = top_ear / top_r, y = bottom_r
    shell_core: vec4<f32>,
    shell_top: vec4<f32>,
    rim_top: vec4<f32>,
    rim_bottom: vec4<f32>,
    fresnel_color: vec4<f32>,
    shadow_color: vec4<f32>,
    accent_caustic: vec4<f32>, // rgb = accent, a = energy pulse intensity (0..1)
    params: vec4<f32>,         // x = mode (0 notch, 1 pill, 2 card), y = time, z = blur_grain, w = drop_progress
    extra: vec4<f32>,          // x = specular_rim (0..1.5), y/z/w reserved
};

@group(0) @binding(0)
var<uniform> u: GlassUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: VsOut;
    let p = positions[vid];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Continuous superellipse-like smooth rounded rect (approximates SwiftUI .continuous squircle)
fn sd_squircle_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let rr = min(r, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(rr);
    if (q.x > 0.0 && q.y > 0.0) {
        // Lp norm p=2.6 softens the tangent transition like Apple's continuous corner
        let n = 2.6;
        return pow(pow(q.x, n) + pow(q.y, n), 1.0 / n) - rr;
    }
    return max(q.x, q.y) - rr;
}

// Exact analytical SDF for Atoll's NotchShape:
// Flat fused top edge with smooth concave quadratic/circular ears curving outward at y=0,
// straight vertical sides, and rounded bottom corners.
fn sd_notch(px: vec2<f32>, center_x: f32, top_y: f32, size: vec2<f32>, ear_r: f32, bot_r: f32) -> f32 {
    let local_x = abs(px.x - center_x);
    let local_y = px.y - top_y;
    let half_w = size.x * 0.5;
    let h = size.y;
    let body_hw = max(half_w - ear_r, 4.0);
    let br = min(bot_r, min(body_hw, h * 0.92));

    // Main body box extended upward above y=0 so its top is seamlessly flush with the screen edge
    let box_center_y = h * 0.5 - br;
    let box_half = vec2<f32>(body_hw, h * 0.5 + br);
    let d_body = sd_squircle_box(vec2<f32>(local_x, local_y - box_center_y), box_half, br);

    // Concave top ear cutout: union a square [body_hw..body_hw+ear_r, 0..ear_r] minus circle centered at (body_hw+ear_r, ear_r)
    let ear_corner = vec2<f32>(body_hw + ear_r, ear_r);
    let in_ear_band = local_y >= -2.0 && local_y <= ear_r && local_x >= body_hw - 1.0 && local_x <= body_hw + ear_r + 2.0;
    var d = d_body;
    if (in_ear_band) {
        let d_ear_box = max(local_x - (body_hw + ear_r), max(local_y - ear_r, -(local_y + 2.0)));
        let d_ear_cut = length(vec2<f32>(local_x, local_y) - ear_corner) - ear_r;
        let d_ear = max(d_ear_box, -d_ear_cut);
        d = min(d, d_ear);
    }
    // Keep strictly clipped at screen top y = top_y
    return max(d, -local_y);
}

fn hash21(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    let p3b = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3b.x + p3b.y) * p3b.z);
}

fn scene_sdf(px: vec2<f32>) -> f32 {
    let mode = i32(u.params.x + 0.5);
    let drop_t = clamp(u.params.w, 0.05, 1.15);
    let eff_w = u.panel_size.x * mix(0.62, 1.0, min(drop_t, 1.0));
    let eff_h = u.panel_size.y * mix(0.45, 1.0, drop_t);

    if (mode == 0) {
        let top_y = u.panel_center.y - u.panel_size.y * 0.5;
        return sd_notch(px, u.panel_center.x, top_y, vec2<f32>(eff_w, eff_h), u.radii.x, u.radii.y);
    } else if (mode == 1) {
        return sd_squircle_box(px - u.panel_center, vec2<f32>(eff_w, eff_h) * 0.5, u.radii.y);
    } else {
        return sd_rounded_box(px - u.panel_center, u.panel_size * 0.5, u.radii.y);
    }
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.uv * u.resolution;
    let d = scene_sdf(px);
    let aa = max(fwidth(d), 0.75);

    // Layer 1: Soft ambient offset drop shadow
    let shadow_px = px - vec2<f32>(0.0, 5.0);
    let d_shadow = scene_sdf(shadow_px);
    let shadow_alpha = (1.0 - smoothstep(-1.0, 18.0, d_shadow)) * u.shadow_color.a;
    let out_shadow = vec4<f32>(u.shadow_color.rgb * shadow_alpha, shadow_alpha);

    // Coverage mask for the optical glass body
    let mask = 1.0 - smoothstep(-aa, aa, d);
    if (mask <= 0.001) {
        return out_shadow;
    }

    // Normalized vertical coordinate inside panel (0 top -> 1 bottom)
    let top_y = u.panel_center.y - u.panel_size.y * 0.5;
    let vy = clamp((px.y - top_y) / max(u.panel_size.y, 1.0), 0.0, 1.0);

    // Layer 2: Multi-stop frosted Liquid Glass core (deep obsidian / true warm parchment)
    var glass = mix(u.shell_top.rgb, u.shell_core.rgb, smoothstep(0.0, 0.78, vy));
    let alpha = mix(u.shell_top.a, u.shell_core.a, vy);

    // Layer 3: Subtle optical micro-noise grain preventing 8-bit banding
    let noise = (hash21(floor(px) + vec2<f32>(u.params.y * 0.05, 1.7)) - 0.5) * 0.016 * max(u.params.z, 0.25);
    glass = clamp(glass + vec3<f32>(noise), vec3<f32>(0.0), vec3<f32>(1.0));

    // Layer 3b: Subtle top liquid-glass sheen band (brighter upper edge fading cleanly downward)
    let sheen = pow(1.0 - vy, 3.2) * 0.08 * clamp(u.extra.x, 0.0, 1.5);
    glass = clamp(glass + u.fresnel_color.rgb * sheen, vec3<f32>(0.0), vec3<f32>(1.0));

    // Layer 4: Inner Fresnel glow near edge
    let rim_gain = clamp(u.extra.x, 0.0, 1.5);
    let fresnel = pow(1.0 - clamp(-d / 11.0, 0.0, 1.0), 3.4);
    glass = clamp(glass + u.fresnel_color.rgb * u.fresnel_color.a * fresnel * rim_gain, vec3<f32>(0.0), vec3<f32>(1.0));

    // Layer 5: Crisp directional 1px specular rim hairline (top-left light vector)
    let eps = 1.25;
    let grad = vec2<f32>(
        scene_sdf(px + vec2<f32>(eps, 0.0)) - scene_sdf(px - vec2<f32>(eps, 0.0)),
        scene_sdf(px + vec2<f32>(0.0, eps)) - scene_sdf(px - vec2<f32>(0.0, eps))
    );
    let nrm = normalize(grad + vec2<f32>(0.0001));
    let light_dir = normalize(vec2<f32>(-0.32, -0.95));
    let spec_weight = clamp(dot(nrm, light_dir) * 0.5 + 0.5, 0.0, 1.0);
    let rim_band = 1.0 - smoothstep(0.0, 1.35, abs(d + 0.65));
    let rim_rgb = mix(u.rim_bottom.rgb, u.rim_top.rgb, spec_weight);
    let rim_a = clamp(mix(u.rim_bottom.a, u.rim_top.a, spec_weight) * rim_gain, 0.0, 0.95);
    let top_suppress = select(1.0, smoothstep(2.0, 9.0, px.y - top_y), i32(u.params.x + 0.5) == 0);
    glass = mix(glass, rim_rgb, rim_band * rim_a * top_suppress);

    // Layer 6: Smooth Animated 2-Color Edge Lighting (Main + Accent / AI Traveling Pulse / Music Beat)
    let edge_gain = clamp(u.extra.y, 0.0, 1.5);
    let edge_mode = i32(u.extra.z + 0.5);
    let rel = px - u.panel_center;
    let ang = atan2(rel.y, rel.x); // -pi..pi around perimeter
    let rim_fine = 1.0 - smoothstep(0.0, 1.9, abs(d + 0.85));
    let rim_glow = pow(1.0 - clamp(-d / 16.0, 0.0, 1.0), 3.2);
    let sec_col = mix(u.fresnel_color.rgb, u.rim_top.rgb, 0.45);
    var edge_wave = 0.0;
    var edge_col = u.accent_caustic.rgb;

    if (edge_mode == 1) {
        // AI Thinking / Executing: crisp traveling dual-comet light pulse around notch perimeter
        let sweep = 0.5 + 0.5 * cos(ang - u.params.y * 3.8);
        let trail = pow(sweep, 3.0);
        edge_col = mix(sec_col, u.accent_caustic.rgb, sweep);
        edge_wave = (0.35 + 0.65 * trail) * edge_gain;
    } else if (edge_mode == 2) {
        // Music Playing: soft rhythmic pulse synced to album-art accent color
        let beat = 0.55 + 0.45 * sin(u.params.y * 2.6 + cos(ang * 2.0));
        let grad_t = 0.5 + 0.5 * sin(ang + u.params.y * 0.9);
        edge_col = mix(sec_col, u.accent_caustic.rgb, grad_t);
        edge_wave = beat * 0.68 * edge_gain;
    } else {
        // Idle / Expanded: calm slow-breathing gradient rim
        let breath = 0.52 + 0.48 * sin(u.params.y * 1.15);
        let grad_t = 0.5 + 0.5 * cos(ang - 1.1 + u.params.y * 0.32);
        edge_col = mix(sec_col, u.accent_caustic.rgb, grad_t);
        edge_wave = breath * 0.34 * edge_gain;
    }

    let total_edge = clamp((rim_fine * edge_wave + rim_glow * edge_wave * 0.24) * top_suppress, 0.0, 0.85);
    glass = mix(glass, edge_col, total_edge);

    // Premultiplied alpha composite of glass over ambient shadow
    let premul_glass = vec4<f32>(glass * alpha, alpha);
    let inv = 1.0 - mask;
    return premul_glass * mask + out_shadow * inv;
}
