//! Shared Atoll Liquid Glass UI library powering both `urnav-ui` (Dynamic Island bar)
//! and `urnav-config` (standalone companion configuration app).

pub mod fonts;
pub mod glass;
pub mod icons;
#[cfg(target_os = "linux")]
pub mod layer_shell;
pub mod motion;
pub mod renderer;
pub mod shapes;
pub mod state;
pub mod theme;
pub mod views;
pub mod wallpaper;
pub mod weather_particles;
#[cfg(target_os = "windows")]
pub mod win32_overlay;

pub const UI_NAME: &str = "urnav-ui";
