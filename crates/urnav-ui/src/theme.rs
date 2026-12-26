//! Urnav Jarvis v2.2 multi-theme palette & contrast helpers (`LiquidGlass`, `ObsidianDark`,
//! `WarmCloudCream`, `SolidMinimal`).

use egui::Color32;
use urnav_core::config::{AccentPreset, ThemePreset};

use crate::wallpaper::WallpaperPalette;

#[derive(Debug, Clone, Copy)]
pub struct ThemeTokens {
    pub is_light: bool,
    pub preset: ThemePreset,
    pub shell_core: [f32; 4],
    pub shell_top: [f32; 4],
    pub rim_top: [f32; 4],
    pub rim_bottom: [f32; 4],
    pub fresnel: [f32; 4],
    pub shadow: [f32; 4],
    pub card_bg: Color32,
    pub card_bg_hover: Color32,
    pub card_border: Color32,
    pub card_border_hover: Color32,
    pub control_bg: Color32,
    pub input_bg: Color32,
    pub input_bg_focus: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_f32: [f32; 3],
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub green: Color32,
    pub start_green: Color32,
    pub yellow: Color32,
    pub orange: Color32,
    pub red: Color32,
    pub blue: Color32,
    pub purple: Color32,
    pub teal: Color32,
}

impl ThemeTokens {
    pub fn resolve(preset: ThemePreset, accent_preset: AccentPreset, glass_opacity: f32) -> Self {
        Self::resolve_with_palette(preset, accent_preset, glass_opacity, None)
    }

    pub fn resolve_with_palette(
        preset: ThemePreset,
        accent_preset: AccentPreset,
        glass_opacity: f32,
        wallpaper: Option<&WallpaperPalette>,
    ) -> Self {
        let opacity = glass_opacity.clamp(0.42, 0.98);
        let is_light = matches!(preset, ThemePreset::WarmCloudCream);
        let (accent, accent_hover) = accent_rgb(accent_preset, is_light);
        let accent_f32 = [
            accent.r() as f32 / 255.0,
            accent.g() as f32 / 255.0,
            accent.b() as f32 / 255.0,
        ];

        match preset {
            ThemePreset::DynamicWallpaper => {
                let pal = wallpaper.cloned().unwrap_or_default();
                let main = Color32::from_rgb(pal.main_rgb[0], pal.main_rgb[1], pal.main_rgb[2]);
                let acc = Color32::from_rgb(pal.accent_rgb[0], pal.accent_rgb[1], pal.accent_rgb[2]);
                let acc_hover = blend_rgb(acc, Color32::WHITE, 0.22);
                let acc_f32 = [acc.r() as f32 / 255.0, acc.g() as f32 / 255.0, acc.b() as f32 / 255.0];
                let top = blend_rgb(main, acc, 0.16);
                let glass_a = opacity.clamp(0.45, 0.92);
                let card = blend_rgb(main, Color32::WHITE, 0.055);
                let card_hov = blend_rgb(main, Color32::WHITE, 0.11);
                let border = blend_rgb(main, acc, 0.22);
                let border_hov = blend_rgb(main, acc, 0.42);
                let on_acc = if relative_luminance(acc) > 0.36 {
                    Color32::from_rgb(12, 14, 18)
                } else {
                    Color32::WHITE
                };
                Self {
                    is_light: false,
                    preset,
                    shell_core: [main.r() as f32 / 255.0, main.g() as f32 / 255.0, main.b() as f32 / 255.0, glass_a],
                    shell_top: [top.r() as f32 / 255.0, top.g() as f32 / 255.0, top.b() as f32 / 255.0, (glass_a * 0.88).clamp(0.40, 0.88)],
                    rim_top: [acc_f32[0] * 0.45 + 0.55, acc_f32[1] * 0.45 + 0.55, acc_f32[2] * 0.45 + 0.55, 0.58],
                    rim_bottom: [acc_f32[0], acc_f32[1], acc_f32[2], 0.16],
                    fresnel: [acc_f32[0] * 0.6 + 0.4, acc_f32[1] * 0.6 + 0.4, acc_f32[2] * 0.6 + 0.4, 0.20],
                    shadow: [main.r() as f32 / 510.0, main.g() as f32 / 510.0, main.b() as f32 / 510.0, 0.60],
                    card_bg: card,
                    card_bg_hover: card_hov,
                    card_border: border,
                    card_border_hover: border_hov,
                    control_bg: blend_rgb(main, Color32::WHITE, 0.08),
                    input_bg: blend_rgb(main, Color32::BLACK, 0.12),
                    input_bg_focus: blend_rgb(main, acc, 0.14),
                    text_primary: Color32::from_rgb(246, 248, 252),
                    text_secondary: blend_rgb(Color32::from_rgb(184, 194, 206), acc, 0.10),
                    text_muted: blend_rgb(Color32::from_rgb(138, 150, 166), acc, 0.10),
                    accent: acc,
                    accent_f32: acc_f32,
                    accent_hover: acc_hover,
                    accent_soft: blend_rgb(card, acc, 0.24),
                    on_accent: on_acc,
                    green: Color32::from_rgb(56, 204, 98),
                    start_green: Color32::from_rgb(38, 168, 72),
                    yellow: Color32::from_rgb(240, 194, 56),
                    orange: Color32::from_rgb(250, 138, 52),
                    red: Color32::from_rgb(248, 108, 96),
                    blue: Color32::from_rgb(84, 164, 255),
                    purple: Color32::from_rgb(178, 136, 244),
                    teal: Color32::from_rgb(92, 198, 174),
                }
            }
            ThemePreset::WarmCloudCream => Self {
                is_light: true,
                preset,
                shell_core: [0.953, 0.925, 0.882, opacity],
                shell_top: [0.988, 0.976, 0.957, (opacity + 0.03).min(0.98)],
                rim_top: [1.0, 1.0, 1.0, 0.85],
                rim_bottom: [0.239, 0.196, 0.157, 0.16],
                fresnel: [1.0, 0.98, 0.95, 0.22],
                shadow: [0.18, 0.133, 0.094, 0.20],
                card_bg: Color32::from_rgb(252, 249, 244),
                card_bg_hover: Color32::from_rgb(255, 255, 255),
                card_border: Color32::from_rgb(225, 217, 206),
                card_border_hover: Color32::from_rgb(198, 186, 170),
                control_bg: Color32::from_rgb(234, 224, 210),
                input_bg: Color32::from_rgb(255, 255, 255),
                input_bg_focus: Color32::from_rgb(255, 255, 255),
                text_primary: Color32::from_rgb(30, 26, 22),
                text_secondary: Color32::from_rgb(82, 72, 62),
                text_muted: Color32::from_rgb(107, 95, 83),
                accent,
                accent_f32,
                accent_hover,
                accent_soft: blend_rgb(Color32::from_rgb(252, 249, 244), accent, 0.14),
                on_accent: Color32::WHITE,
                green: Color32::from_rgb(30, 145, 62),
                start_green: Color32::from_rgb(30, 138, 56),
                yellow: Color32::from_rgb(191, 132, 12),
                orange: Color32::from_rgb(212, 92, 18),
                red: Color32::from_rgb(214, 62, 48),
                blue: Color32::from_rgb(34, 108, 218),
                purple: Color32::from_rgb(122, 72, 198),
                teal: Color32::from_rgb(28, 138, 122),
            },
            ThemePreset::LiquidGlass => {
                // Emerald Glass: deep translucent forest-teal base + bright mint-emerald highlight
                let glass_a = opacity.clamp(0.42, 0.88);
                let main = Color32::from_rgb(8, 22, 18);
                let acc = Color32::from_rgb(56, 224, 152);
                let acc_f32 = [acc.r() as f32 / 255.0, acc.g() as f32 / 255.0, acc.b() as f32 / 255.0];
                Self {
                    is_light: false,
                    preset,
                    shell_core: [main.r() as f32 / 255.0, main.g() as f32 / 255.0, main.b() as f32 / 255.0, glass_a],
                    shell_top: [0.055, 0.145, 0.118, (glass_a * 0.86).clamp(0.38, 0.84)],
                    rim_top: [0.72, 1.0, 0.88, 0.62],
                    rim_bottom: [0.22, 0.88, 0.60, 0.18],
                    fresnel: [0.38, 0.92, 0.72, 0.22],
                    shadow: [0.0, 0.04, 0.03, 0.56],
                    card_bg: Color32::from_rgb(13, 30, 26),
                    card_bg_hover: Color32::from_rgb(20, 44, 38),
                    card_border: Color32::from_rgb(36, 78, 66),
                    card_border_hover: Color32::from_rgb(66, 136, 114),
                    control_bg: Color32::from_rgb(17, 36, 31),
                    input_bg: Color32::from_rgb(10, 24, 20),
                    input_bg_focus: Color32::from_rgb(16, 40, 34),
                    text_primary: Color32::from_rgb(242, 252, 248),
                    text_secondary: Color32::from_rgb(174, 206, 194),
                    text_muted: Color32::from_rgb(126, 162, 148),
                    accent: acc,
                    accent_f32: acc_f32,
                    accent_hover: Color32::from_rgb(106, 240, 182),
                    accent_soft: blend_rgb(Color32::from_rgb(13, 30, 26), acc, 0.24),
                    on_accent: Color32::from_rgb(6, 20, 15),
                    green: Color32::from_rgb(56, 224, 152),
                    start_green: Color32::from_rgb(36, 180, 108),
                    yellow: Color32::from_rgb(242, 198, 66),
                    orange: Color32::from_rgb(252, 146, 56),
                    red: Color32::from_rgb(248, 106, 94),
                    blue: Color32::from_rgb(88, 186, 255),
                    purple: Color32::from_rgb(184, 142, 248),
                    teal: Color32::from_rgb(76, 218, 188),
                }
            }
            ThemePreset::SolidMinimal => {
                // Midnight Cyan: deep abyssal slate-navy base + luminous electric cyan accent
                let glass_a = opacity.clamp(0.45, 0.94);
                let acc = Color32::from_rgb(66, 212, 248);
                let acc_f32 = [acc.r() as f32 / 255.0, acc.g() as f32 / 255.0, acc.b() as f32 / 255.0];
                Self {
                    is_light: false,
                    preset,
                    shell_core: [0.028, 0.056, 0.090, glass_a],
                    shell_top: [0.052, 0.112, 0.168, (glass_a * 0.90).clamp(0.42, 0.90)],
                    rim_top: [0.76, 0.96, 1.0, 0.56],
                    rim_bottom: [0.24, 0.80, 0.96, 0.18],
                    fresnel: [0.36, 0.86, 1.0, 0.20],
                    shadow: [0.0, 0.02, 0.06, 0.58],
                    card_bg: Color32::from_rgb(12, 24, 38),
                    card_bg_hover: Color32::from_rgb(18, 36, 56),
                    card_border: Color32::from_rgb(36, 70, 98),
                    card_border_hover: Color32::from_rgb(64, 126, 168),
                    control_bg: Color32::from_rgb(16, 30, 46),
                    input_bg: Color32::from_rgb(9, 19, 30),
                    input_bg_focus: Color32::from_rgb(16, 34, 54),
                    text_primary: Color32::from_rgb(242, 250, 255),
                    text_secondary: Color32::from_rgb(172, 200, 222),
                    text_muted: Color32::from_rgb(126, 158, 182),
                    accent: acc,
                    accent_f32: acc_f32,
                    accent_hover: Color32::from_rgb(118, 228, 255),
                    accent_soft: blend_rgb(Color32::from_rgb(12, 24, 38), acc, 0.24),
                    on_accent: Color32::from_rgb(6, 18, 28),
                    green: Color32::from_rgb(56, 208, 118),
                    start_green: Color32::from_rgb(36, 168, 92),
                    yellow: Color32::from_rgb(244, 198, 62),
                    orange: Color32::from_rgb(252, 142, 54),
                    red: Color32::from_rgb(248, 108, 96),
                    blue: Color32::from_rgb(76, 168, 255),
                    purple: Color32::from_rgb(172, 134, 248),
                    teal: Color32::from_rgb(66, 212, 248),
                }
            }
            ThemePreset::ObsidianDark => {
                // Obsidian Violet: rich velvety plum-black base + luminous orchid-violet accent
                let glass_a = opacity.clamp(0.46, 0.94);
                let acc = Color32::from_rgb(186, 128, 255);
                let acc_f32 = [acc.r() as f32 / 255.0, acc.g() as f32 / 255.0, acc.b() as f32 / 255.0];
                Self {
                    is_light: false,
                    preset,
                    shell_core: [0.055, 0.032, 0.088, glass_a],
                    shell_top: [0.118, 0.072, 0.175, (glass_a * 0.90).clamp(0.42, 0.90)],
                    rim_top: [0.92, 0.84, 1.0, 0.56],
                    rim_bottom: [0.72, 0.48, 1.0, 0.18],
                    fresnel: [0.80, 0.62, 1.0, 0.20],
                    shadow: [0.03, 0.0, 0.06, 0.60],
                    card_bg: Color32::from_rgb(22, 16, 34),
                    card_bg_hover: Color32::from_rgb(34, 24, 52),
                    card_border: Color32::from_rgb(64, 46, 94),
                    card_border_hover: Color32::from_rgb(112, 82, 160),
                    control_bg: Color32::from_rgb(28, 20, 42),
                    input_bg: Color32::from_rgb(16, 12, 26),
                    input_bg_focus: Color32::from_rgb(32, 22, 50),
                    text_primary: Color32::from_rgb(248, 244, 255),
                    text_secondary: Color32::from_rgb(190, 178, 212),
                    text_muted: Color32::from_rgb(144, 132, 168),
                    accent: acc,
                    accent_f32: acc_f32,
                    accent_hover: Color32::from_rgb(212, 168, 255),
                    accent_soft: blend_rgb(Color32::from_rgb(22, 16, 34), acc, 0.26),
                    on_accent: Color32::from_rgb(16, 10, 26),
                    green: Color32::from_rgb(62, 208, 118),
                    start_green: Color32::from_rgb(42, 168, 92),
                    yellow: Color32::from_rgb(244, 198, 62),
                    orange: Color32::from_rgb(252, 142, 54),
                    red: Color32::from_rgb(248, 108, 112),
                    blue: Color32::from_rgb(108, 162, 255),
                    purple: Color32::from_rgb(186, 128, 255),
                    teal: Color32::from_rgb(92, 204, 184),
                }
            }
        }
    }

    pub fn load_color(&self, fraction: f32) -> Color32 {
        if fraction < 0.6 {
            self.green
        } else if fraction < 0.85 {
            self.yellow
        } else {
            self.red
        }
    }

    pub fn ensure_min_brightness(color: Color32, factor: f32) -> Color32 {
        let r = color.r() as f32 / 255.0;
        let g = color.g() as f32 / 255.0;
        let b = color.b() as f32 / 255.0;
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if luma >= factor || luma <= 0.001 {
            return color;
        }
        let scale = (factor / luma).min(4.0);
        Color32::from_rgba_unmultiplied(
            ((r * scale).min(1.0) * 255.0) as u8,
            ((g * scale).min(1.0) * 255.0) as u8,
            ((b * scale).min(1.0) * 255.0) as u8,
            color.a(),
        )
    }

    pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
        let l1 = relative_luminance(a);
        let l2 = relative_luminance(b);
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

fn accent_rgb(preset: AccentPreset, is_light: bool) -> (Color32, Color32) {
    match (preset, is_light) {
        (AccentPreset::SolarOrange, false) => (Color32::from_rgb(255, 107, 0), Color32::from_rgb(255, 160, 64)),
        (AccentPreset::SolarOrange, true) => (Color32::from_rgb(212, 85, 10), Color32::from_rgb(184, 71, 6)),
        (AccentPreset::AtollBlue, false) => (Color32::from_rgb(71, 148, 255), Color32::from_rgb(112, 174, 255)),
        (AccentPreset::AtollBlue, true) => (Color32::from_rgb(29, 104, 216), Color32::from_rgb(20, 84, 180)),
        (AccentPreset::Emerald, false) => (Color32::from_rgb(51, 199, 89), Color32::from_rgb(92, 224, 107)),
        (AccentPreset::Emerald, true) => (Color32::from_rgb(30, 135, 59), Color32::from_rgb(20, 110, 46)),
        (AccentPreset::Iris, false) => (Color32::from_rgb(168, 122, 230), Color32::from_rgb(192, 154, 245)),
        (AccentPreset::Iris, true) => (Color32::from_rgb(114, 67, 184), Color32::from_rgb(92, 50, 156)),
    }
}

pub fn blend_rgb(base: Color32, tint: Color32, t: f32) -> Color32 {
    let inv = 1.0 - t;
    Color32::from_rgb(
        (base.r() as f32 * inv + tint.r() as f32 * t).round() as u8,
        (base.g() as f32 * inv + tint.g() as f32 * t).round() as u8,
        (base.b() as f32 * inv + tint.b() as f32 * t).round() as u8,
    )
}

fn channel_to_linear(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(c: Color32) -> f32 {
    0.2126 * channel_to_linear(c.r())
        + 0.7152 * channel_to_linear(c.g())
        + 0.0722 * channel_to_linear(c.b())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_meet_wcag_aa_body_contrast() {
        for (preset, bg) in [
            (ThemePreset::DynamicWallpaper, Color32::from_rgb(15, 22, 34)),
            (ThemePreset::LiquidGlass, Color32::from_rgb(11, 14, 21)),
            (ThemePreset::ObsidianDark, Color32::from_rgb(5, 6, 8)),
            (ThemePreset::SolidMinimal, Color32::from_rgb(14, 16, 20)),
            (ThemePreset::WarmCloudCream, Color32::from_rgb(243, 236, 225)),
        ] {
            let t = ThemeTokens::resolve(preset, AccentPreset::SolarOrange, 0.90);
            assert!(ThemeTokens::contrast_ratio(t.text_primary, bg) >= 12.0, "{preset:?}");
            assert!(ThemeTokens::contrast_ratio(t.text_secondary, bg) >= 6.5, "{preset:?}");
            assert!(ThemeTokens::contrast_ratio(t.text_muted, bg) >= 4.5, "{preset:?}");
        }
    }
}
