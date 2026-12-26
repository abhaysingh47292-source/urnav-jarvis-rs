//! Windows 11 native SMTC (`GlobalSystemMediaTransportControls`), Core Audio
//! (`IAudioEndpointVolume`), silent GDI full-screen capture, and `EnumWindows` lister.
//!
//! Registered into `urnav-core::tools` by [`super::register_hooks`] on startup so the
//! spinning vinyl Music tab, media transport buttons, volume OSD, Vision Freefall agent,
//! and window context all work identically to Linux with zero console flashes.

use std::path::Path;
use std::sync::Mutex;

use base64::Engine as _;
use urnav_core::tool_schema::is_own_window_name;
use urnav_core::tools::{MediaBackend, MediaStatus, title_seed_accent};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
};

use super::probe;

/// Ensures the calling background thread has an initialized COM apartment (safe if already set).
fn ensure_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn with_endpoint_volume<T>(f: impl FnOnce(&IAudioEndpointVolume) -> Result<T, String>) -> Result<T, String> {
    ensure_com();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("CoreAudio enumerator failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("CoreAudio default endpoint failed: {e}"))?;
        let vol: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("CoreAudio volume activation failed: {e}"))?;
        f(&vol)
    }
}

fn current_system_volume() -> f32 {
    with_endpoint_volume(|v| unsafe {
        v.GetMasterVolumeLevelScalar().map_err(|e| e.to_string())
    })
    .unwrap_or(0.65)
    .clamp(0.0, 1.0)
}

fn pick_best_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    if let Ok(sessions) = mgr.GetSessions()
        && let Ok(count) = sessions.Size()
    {
        let mut first_valid: Option<GlobalSystemMediaTransportControlsSession> = None;
        for i in 0..count {
            let Ok(s) = sessions.GetAt(i) else { continue };
            if first_valid.is_none() {
                first_valid = Some(s.clone());
            }
            if let Ok(info) = s.GetPlaybackInfo()
                && info.PlaybackStatus().ok() == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            {
                return Some(s);
            }
        }
        if first_valid.is_some() {
            return first_valid;
        }
    }
    mgr.GetCurrentSession().ok()
}

fn pretty_smtc_player(app_id: &str) -> String {
    let low = app_id.to_ascii_lowercase();
    if low.contains("spotify") {
        "Spotify".into()
    } else if low.contains("chrome") {
        "Chrome".into()
    } else if low.contains("msedge") || low.contains("edge") {
        "Edge".into()
    } else if low.contains("firefox") {
        "Firefox".into()
    } else if low.contains("vlc") {
        "VLC".into()
    } else if low.contains("zune") || low.contains("mediaplayer") {
        "Media Player".into()
    } else {
        app_id
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(app_id)
            .split('.')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("SMTC")
            .to_string()
    }
}

fn sniff_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/png"
    }
}

fn read_thumbnail_data_url(
    session_props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<String> {
    let thumb_ref = session_props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    let loaded = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    if loaded == 0 {
        return None;
    }
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = sniff_image_mime(&bytes);
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

pub struct SmtcMediaBackend {
    thumb_cache: Mutex<Option<(String, Option<String>)>>,
}

impl Default for SmtcMediaBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SmtcMediaBackend {
    pub fn new() -> Self {
        Self {
            thumb_cache: Mutex::new(None),
        }
    }

    fn with_session<T>(
        &self,
        f: impl FnOnce(&GlobalSystemMediaTransportControlsSession) -> Result<T, String>,
    ) -> Result<T, String> {
        ensure_com();
        let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| format!("SMTC unavailable: {e}"))?
            .join()
            .map_err(|e| format!("SMTC request failed: {e}"))?;
        let session = pick_best_session(&mgr).ok_or_else(|| "No active SMTC media session".to_string())?;
        f(&session)
    }
}

impl MediaBackend for SmtcMediaBackend {
    fn query_status(&self) -> MediaStatus {
        ensure_com();
        let volume = current_system_volume();
        let Ok(mgr_op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
            return MediaStatus { volume, ..MediaStatus::default() };
        };
        let Ok(mgr) = mgr_op.join() else {
            return MediaStatus { volume, ..MediaStatus::default() };
        };
        let Some(session) = pick_best_session(&mgr) else {
            return MediaStatus {
                volume,
                artist: "SMTC idle".into(),
                ..MediaStatus::default()
            };
        };

        let playing = session
            .GetPlaybackInfo()
            .and_then(|i| i.PlaybackStatus())
            .ok()
            == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);

        let app_id = session
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let player_name = pretty_smtc_player(&app_id);

        let (position_secs, length_secs, progress) = session
            .GetTimelineProperties()
            .map(|tl| {
                let start = tl.StartTime().map(|d| d.Duration).unwrap_or(0);
                let end = tl.EndTime().map(|d| d.Duration).unwrap_or(0);
                let pos = tl.Position().map(|d| d.Duration).unwrap_or(0);
                let len_s = ((end - start).max(0) as f64 / 10_000_000.0) as f32;
                let pos_s = ((pos - start).max(0) as f64 / 10_000_000.0) as f32;
                let prog = if len_s > 0.5 { (pos_s / len_s).clamp(0.0, 1.0) } else { 0.0 };
                (pos_s, len_s, prog)
            })
            .unwrap_or((0.0, 0.0, 0.0));

        let props = session.TryGetMediaPropertiesAsync().ok().and_then(|op| op.join().ok());
        let (title, artist, album, art_url) = match props {
            Some(p) => {
                let title = p.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
                let artist = p.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
                let album = p.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default();
                let cache_key = format!("{title}\0{artist}\0{album}");
                let cached = self
                    .thumb_cache
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().filter(|(k, _)| k == &cache_key).map(|(_, v)| v.clone()));
                let art_url = match cached {
                    Some(hit) => hit,
                    None => {
                        let loaded = read_thumbnail_data_url(&p);
                        if let Ok(mut g) = self.thumb_cache.lock() {
                            *g = Some((cache_key, loaded.clone()));
                        }
                        loaded
                    }
                };
                (
                    if title.is_empty() { "No active media".into() } else { title },
                    if artist.is_empty() { "Unknown artist".into() } else { artist },
                    album,
                    art_url,
                )
            }
            None => ("No active media".into(), "SMTC idle".into(), String::new(), None),
        };

        let accent_rgb = title_seed_accent(&title);
        MediaStatus {
            title,
            artist,
            album,
            player_name,
            playing,
            progress,
            position_secs,
            length_secs,
            volume,
            accent_rgb,
            art_path: None,
            art_url,
        }
    }

    fn play_pause(&self) -> Result<String, String> {
        self.with_session(|s| {
            let _ = s.TryTogglePlayPauseAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
            Ok("Toggled playback".into())
        })
    }

    fn play(&self) -> Result<String, String> {
        self.with_session(|s| {
            let _ = s.TryPlayAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
            Ok("Playback resumed".into())
        })
    }

    fn pause(&self) -> Result<String, String> {
        self.with_session(|s| {
            let _ = s.TryPauseAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
            Ok("Playback paused".into())
        })
    }

    fn next(&self) -> Result<String, String> {
        self.with_session(|s| {
            let _ = s.TrySkipNextAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
            Ok("Skipped to next track".into())
        })
    }

    fn prev(&self) -> Result<String, String> {
        self.with_session(|s| {
            let _ = s.TrySkipPreviousAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
            Ok("Returned to previous track".into())
        })
    }

    fn seek(&self, seconds: f32) -> Result<String, String> {
        self.with_session(|s| {
            let ticks = (seconds.max(0.0) as f64 * 10_000_000.0).round() as i64;
            let _ = s
                .TryChangePlaybackPositionAsync(ticks)
                .map_err(|e| e.to_string())?
                .join()
                .map_err(|e| e.to_string())?;
            Ok("Seeked track".into())
        })
    }

    fn set_media_volume(&self, vol: f32) -> Result<String, String> {
        self.set_system_volume_pct((vol.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    fn set_system_volume_pct(&self, pct: u8) -> Result<String, String> {
        let clamped = pct.min(100);
        with_endpoint_volume(|v| unsafe {
            v.SetMasterVolumeLevelScalar(clamped as f32 / 100.0, std::ptr::null())
                .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
            Ok(format!("Volume set to {clamped}%"))
        })
    }

    fn adjust_system_volume(&self, delta_pct: i32) -> Result<String, String> {
        with_endpoint_volume(|v| unsafe {
            let cur = v.GetMasterVolumeLevelScalar().map_err(|e| e.to_string())?;
            let next = ((cur * 100.0).round() as i32 + delta_pct).clamp(0, 100) as u8;
            v.SetMasterVolumeLevelScalar(next as f32 / 100.0, std::ptr::null())
                .map_err(|e| e.to_string())?;
            Ok(format!("Volume set to {next}%"))
        })
    }

    fn toggle_system_mute(&self) -> Result<String, String> {
        with_endpoint_volume(|v| unsafe {
            let muted = v.GetMute().map_err(|e| e.to_string())?.as_bool();
            v.SetMute(!muted, std::ptr::null()).map_err(|e| e.to_string())?;
            Ok(if !muted { "Audio muted".into() } else { "Audio unmuted".into() })
        })
    }
}

/// Silent primary-monitor screenshot capture via GDI `BitBlt` (zero yellow capture border flash;
/// Urnav's own overlay is automatically hidden via `WDA_EXCLUDEFROMCAPTURE`).
pub fn capture_screen_to_png(path: &Path) -> Result<(), String> {
    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        if w <= 0 || h <= 0 {
            return Err("invalid Windows screen dimensions".into());
        }
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return Err("GetDC(screen) failed".into());
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbm.into());
        let ok = BitBlt(hdc_mem, 0, 0, w, h, Some(hdc_screen), 0, 0, SRCCOPY);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        let rows = if ok.is_ok() {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h as u32,
                Some(bgra.as_mut_ptr().cast()),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm.into());
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if rows <= 0 {
            return Err("BitBlt/GetDIBits capture failed".into());
        }
        let mut rgba = Vec::with_capacity(bgra.len());
        for px in bgra.chunks_exact(4) {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
        let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
            .ok_or_else(|| "failed to assemble screenshot image".to_string())?;
        img.save(path).map_err(|e| format!("failed to save PNG {}: {e}", path.display()))
    }
}

/// Lists visible desktop windows on Windows while excluding Urnav's own overlay window.
pub fn summarize_windows(exclude_own: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (hwnd_raw, _info) in probe::windows() {
        let title = probe::title(hwnd_raw);
        let trimmed = title.trim();
        if trimmed.is_empty() {
            continue;
        }
        if exclude_own && is_own_window_name(trimmed) {
            continue;
        }
        lines.push(trimmed.to_string());
    }
    if lines.is_empty() {
        format!("UI tree queried cleanly (own_window_excluded={exclude_own})")
    } else {
        lines.truncate(24);
        format!("Active desktop windows (Urnav excluded={exclude_own}):\n{}", lines.join("\n"))
    }
}
