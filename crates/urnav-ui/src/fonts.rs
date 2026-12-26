//! System font discovery loading crisp UI sans (`Google Sans Flex`, `Segoe UI Variable`,
//! `Fira Sans`, `Adwaita Sans`), tabular monospace (`JetBrains Mono`, `Cascadia Code NF`),
//! and an exclusive editorial serif/display font (`Noto Serif`, `Caladea`, `C059`, `Georgia`)
//! bound solely to `FontFamily::Name("nirvara_display")` for the Nirvara Clock page.

use std::path::PathBuf;

use egui::{Context, FontData, FontDefinitions, FontFamily};

pub const NIRVARA_FONT_FAMILY: &str = "nirvara_display";

pub fn install_fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();

    let sans_candidates = find_fonts(&[
        "Google Sans Flex",
        "Segoe UI Variable Display",
        "Fira Sans",
        "Adwaita Sans",
        "Inter",
        "Cantarell",
    ]);
    for (idx, path) in sans_candidates.into_iter().take(1).enumerate() {
        if let Ok(bytes) = std::fs::read(&path) {
            let name = format!("urnav_sans_{idx}");
            defs.font_data
                .insert(name.clone(), FontData::from_owned(bytes).into());
            defs.families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, name);
        }
    }

    let mono_candidates = find_fonts(&[
        "JetBrains Mono",
        "Cascadia Code NF",
        "Fira Code",
        "Adwaita Mono",
    ]);
    for (idx, path) in mono_candidates.into_iter().take(1).enumerate() {
        if let Ok(bytes) = std::fs::read(&path) {
            let name = format!("urnav_mono_{idx}");
            defs.font_data
                .insert(name.clone(), FontData::from_owned(bytes).into());
            defs.families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, name);
        }
    }

    // Exclusive editorial/display font used ONLY by `views::clock` (Nirvara Clock page).
    let display_candidates = find_fonts(&[
        "Noto Serif",
        "Caladea",
        "C059",
        "Liberation Serif",
        "Georgia",
    ]);
    let mut display_chain = Vec::new();
    if let Some(path) = display_candidates.into_iter().next()
        && let Ok(bytes) = std::fs::read(&path)
    {
        let name = "nirvara_serif_0".to_string();
        defs.font_data
            .insert(name.clone(), FontData::from_owned(bytes).into());
        display_chain.push(name);
    }
    if let Some(prop) = defs.families.get(&FontFamily::Proportional) {
        display_chain.extend(prop.iter().cloned());
    }
    defs.families
        .insert(FontFamily::Name(NIRVARA_FONT_FAMILY.into()), display_chain);

    ctx.set_fonts(defs);
}

fn find_fonts(families: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    #[cfg(target_os = "linux")]
    {
        for fam in families {
            if let Ok(out) = std::process::Command::new("fc-match")
                .args(["-f", "%{file}", &format!("{fam}:style=Regular")])
                .output()
                && out.status.success()
            {
                let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
                if p.exists()
                    && matches!(p.extension().and_then(|e| e.to_str()), Some("ttf" | "otf"))
                    && p.to_string_lossy()
                        .to_ascii_lowercase()
                        .contains(&fam.split_whitespace().next().unwrap_or("").to_ascii_lowercase())
                {
                    found.push(p);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for fam in families {
            let candidates: &[&str] = match *fam {
                "Noto Serif" | "Georgia" | "Liberation Serif" => {
                    &[r"C:\Windows\Fonts\georgia.ttf", r"C:\Windows\Fonts\times.ttf"]
                }
                "JetBrains Mono" | "Cascadia Code NF" => &[r"C:\Windows\Fonts\CascadiaMono.ttf"],
                _ => &[r"C:\Windows\Fonts\SegUIVar.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
            };
            for rel in candidates {
                let p = PathBuf::from(rel);
                if p.exists() && !found.contains(&p) {
                    found.push(p);
                    break;
                }
            }
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = families;
    }
    found
}
