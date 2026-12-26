# Urnav Jarvis v2 — Atoll Design & Motion System Specification

Every visual, geometry, material, color, typography, spacing, and spring-physics token below is derived directly from `Atoll-dev/DynamicIsland/` (plus the **Warm Cloud-Cream** light glass counterpart and Urnav **Solar Orange** accent option). Zero generic boxes, zero linear snapping, zero emoji clutter.

---

## 1. Shell Geometry & Dimensions

### Core States (`sizing/matters.swift`, `models/Constants.swift`, `ContentView.swift`)
| State / Mode | Width (pt) | Height (pt) | Top Radius (pt) | Bottom Radius (pt) | Horizontal Pad (pt) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Collapsed Idle (Notch)** | `150` | `32` | `6` (concave ear) | `14` (convex quad) | `14` |
| **Collapsed Idle (Pill)** | `185` | `32` | `16` (squircle) | `16` (squircle) | `14` |
| **Compact Live Activity** | `330–460` (`closedW + 176..220`) | `32` (`+8` hover) | `6` (notch) / `16` (pill) | `14` (notch) / `16` (pill) | `14` |
| **Expanded Hub — Home** | `640` (`>=690` 5 tabs, `>=770` 6 tabs; max `screenW - 60`) | `200` (Urnav command hub: `272` to fit command bar + streaming response + quick tiles) | `19` (notch) / `24` (pill) | `24` | `14` (`19` unscaled) + `12` content |
| **Expanded Hub — Stats** | `640` | `200` (`+132` 2nd row = `332`) | `19` / `24` | `24` | `12` outer |
| **Expanded Hub — Timer** | `640` | `210–250` (computed via `TimerTabLayout`: `chromeHeight 36`, `presetRow 48`, `stackedComposer 142`) | `19` / `24` | `24` | `16` horiz / `6` vert |
| **Expanded Hub — Clipboard** | `640` | `240` (`NotesLayoutState.list`) | `19` / `24` | `24` | `20` horiz |
| **Expanded Hub — Tools / Shelf** | `640` | `260–320` (`split=260`, `editor=320`, `terminal<=40% screenH`) | `19` / `24` | `24` | `16` horiz |
| **Minimalistic Expanded** | `420` (notch) / `340` (pill) | `180` (notch) / `144` (pill) | `35` (notch) / `24` (pill) | `35` / `24` | `12` |
| **Consent Capsule (Overlay)** | `460` | `84–112` | `18` | `22` | `14` |

### Bleed, Margins & Shadow Allowances
- `notchShadowPaddingStandard`: `18 pt` (`12 pt` minimalistic)
- `dynamicIslandTopMargin`: `6 pt` (`0 pt` docked notch)
- `dynamicIslandShadowInset`: `14 pt`
- `closedHUDWindowAllowance`: `+36 pt` width, `+8 pt` height
- `notchTopScreenBleedAmount`: `4 pt` (notch) / `0 pt` (pill)
- `tabRailWidth`: `42 pt` (when tab bar is left-mounted)
- `global spacing`: `16 pt`

### Exact Analytical Shapes (`crates/urnav-ui/src/shapes.rs` + `glass.wgsl`)
1. **`NotchShape`**: Concave top ears via quadratic Bézier (`control = (minX + r_top, minY)` -> `(minX + r_top, minY + r_top)`, default `r_top = 6`); convex bottom corners via quadratic Bézier (`r_bot = 14`). Animatable `(r_top, r_bot)`.
2. **`DynamicIslandPillShape`**: Continuous squircle (`superellipse` / smooth rounded rect with `r = min(corner_radius, min(w, h) / 2)`), closed `16 pt`, expanded `24 pt`.
3. **`NotchDropShape`**: Single spring parameter `progress` morphs from narrow liquid neck to full `NotchShape`:
   - `fill = clamp(raw, 0, 1)`
   - `length = 1 - (1 - min(fill / 0.7, 1))^2`
   - `spread = smoothstep(0.25, 0.95, fill)`
   - `settle = smoothstep(0.55, 1.0, fill)`
   - `dropHalfWidth = min(height * 0.6, fullHalfWidth)`
   - `overshoot = max(0, raw - 1) * fullHalfWidth * 0.5`
   - `bodyHalfWidth = min(lerp(dropHalfWidth, fullHalfWidth, spread) + overshoot, fullHalfWidth + r_top * 0.6)`
   - `neckHalfWidth = min(lerp(bodyHalfWidth * 0.5, fullHalfWidth, settle), bodyHalfWidth)`
   - `earRadius = min(r_top, height * 0.3)`
   - `bottomRadiusX = lerp(bodyHalfWidth * 0.9, 10, settle)`, `bottomRadiusY = lerp((height - earRadius) * 0.7, 10, settle)`
   - Content reveal: `opacity = clamp((fill - 0.5) / 0.45, 0, 1)`, `offsetY = -(1 - fill) * 10`.
4. **`BottomRoundedRectangle`**: Flat top edge, circular bottom arcs of radius `r` (used for inner terminal clip `innerBottom = max(0, outerBottom - 8)`).
5. **`HelloShape`**: Exact 21 cubic Bézier control points from `HelloAnimation.swift` rendered with `GlowingSnake` trim + triple-pass glow (core `w/2`, blur `r`, blur `r/2`, round caps, rainbow gradient `.blue -> .purple -> .red -> .mint -> .indigo -> .pink -> .blue`).

---

## 2. Materials & Dual Themes (`crates/urnav-ui/src/glass.rs` + `glass.wgsl`)

Since Wayland/X11/Windows compositors expose varying backdrop blur APIs, Urnav renders a **6-layer GPU Liquid Glass stack** in `glass.wgsl`:
1. **Ambient Offset Shadow**: soft Gaussian falloff (`radius: 10..26 pt`, slight `+Y` offset `4..12 pt`, alpha `0.60` dark / `0.18` cream).
2. **Translucent Frosted Core**: adaptive backdrop tint with subtle vertical luminance gradient (simulating overhead specular scatter across curved glass).
3. **Subtle Noise Grain**: high-frequency blue-noise-like hash (`±0.018` luminance) preventing 8-bit gradient banding.
4. **Fresnel Inner Glow**: soft bright band decaying inward over `2.5–12 pt` from the SDF edge (`pow(1 - clamp(-d / thickness), 3.0)`).
5. **Directional Specular Rim Light**: razor-sharp `1 px` anti-aliased inner hairline weighted by top-left light vector `(-0.45, -0.89)` so the upper curve glints like milled optical glass (`white 0.14–0.32` Obsidian; `white 0.75` + hairline `black 0.08` Cream).
6. **Optional Accent Caustic Pulse**: subtle reactive breathing / AI-thinking / audio-energy rim tint clamped by Rec.709 `ensureMinimumBrightness(factor)`.

### Theme 1: Atoll Obsidian Liquid Glass (Default)
| Token | Value | Notes |
| :--- | :--- | :--- |
| `shell.core` | `#050608` @ `0.88–0.94` alpha | Pure obsidian optical base (`#000000` solid fallback) |
| `shell.core_top` | `#12151C` @ `0.84` alpha | Subtle overhead frost lift |
| `surface.card` | `#FFFFFF` @ `0.07` alpha (`0.12` hover) | `UnifiedStatsCard`, `NoteRow`, `ClipboardGridCard` |
| `surface.control` | `#141414` | `BouncingButtonStyle` fill |
| `surface.input` | `#FFFFFF` @ `0.08` alpha (`0.12` focus) | Command bar & search fields |
| `border.rim` | `#FFFFFF` @ `0.16` alpha (top-biased specular) | Crisp `1 px` inner hairline |
| `border.card` | `#FFFFFF` @ `0.18` (`0.45` hover) | Card stroke |
| `text.primary` | `#F5F7FA` | Contrast > 14:1 on obsidian |
| `text.secondary` | `#A7B0BE` | Contrast > 7.5:1 on obsidian |
| `text.muted` | `#7A8596` | Contrast > 4.6:1 on obsidian |
| `accent.primary` | `#FF6B00` (Urnav Solar Orange) or `#4794FF` (Atoll Blue) | User selectable in `urnav-config` |
| `accent.hover` | `#FFA040` / `#6BA9FF` | |
| `accent.tint` | `accent` @ `0.22–0.25` alpha | Active tab pill, slider track |

### Theme 2: Warm Cloud-Cream
| Token | Value | Notes |
| :--- | :--- | :--- |
| `shell.core` | `#F3ECE1` @ `0.90–0.95` alpha | Warm frosted parchment glass |
| `shell.core_top` | `#FCF9F4` @ `0.92` alpha | Bright overhead alabaster frost |
| `surface.card` | `#FFFFFF` @ `0.62` alpha (`0.84` hover) | Crisp layered cream card |
| `surface.control` | `#EAE0D2` | Subtle pressed tone |
| `surface.input` | `#FFFFFF` @ `0.78` alpha (`0.94` focus) | Clear editable field |
| `border.rim` | `#FFFFFF` @ `0.85` top / `#3D3228` @ `0.12` bottom | Dual light/dark milled edge |
| `border.card` | `#3D3228` @ `0.11` (`0.26` hover) | |
| `text.primary` | `#1E1A16` | Espresso ink, contrast > 14:1 |
| `text.secondary` | `#574D43` | Warm umber, contrast > 7.1:1 |
| `text.muted` | `#73675B` | Contrast > 4.8:1 (strict >=4.5:1 floor) |
| `accent.primary` | `#D4550A` (Deep Solar Terracotta) | Contrast >= 4.5:1 on cream |
| `accent.hover` | `#B84706` | |
| `accent.tint` | `#D4550A` @ `0.14–0.18` alpha | Active tab pill, focus ring |
| `shadow.ambient` | `#2E2218` @ `0.18` alpha | Soft warm ambient drop |

### Semantic Status & Domain Colors
- Success / Memory / Start: `#24A144` (Start button), `#33C759` (`<0.6` load), `#5CE06B` (connectivity active)
- Warning / CPU Temp / Network Down: `#EDBF33` (`0.6..0.85`), `#FA872E` (CPU temp), `#EBA84C` (file card)
- Danger / Overtime / Redline: `#F25C4C` (`>=0.85`)
- Info / URL / CPU: `#4794FF` / `#598FEB`
- Media / GPU / Image card: `#A87AE6`
- RTF / Disk Read: `#5CB89E` / `#4AC6E8`

---

## 3. Spring Physics & Motion Curve Catalog (`crates/urnav-ui/src/motion.rs`)

Closed-form semi-implicit / analytical damped harmonic oscillator solver parametrized by `(response, damping_fraction)` matching SwiftUI:
- Natural frequency: $\omega_0 = \frac{2\pi}{\text{response}}$
- Stiffness: $k = \omega_0^2$
- Damping: $c = 2 \zeta \omega_0$
- Scaled globally by `animation_speed` (`0.5..=2.0`, default `1.0`) and instantly snaps when `reduce_motion = true` (or uses short `0.15s` ease-out).
- Every spring is **interruptible**: retargeting preserves instantaneous `velocity`, eliminating snapping or jarring restarts.

| Preset Name | Solver | Parameters | Used For |
| :--- | :--- | :--- | :--- |
| `notch_hover` | Spring | `bouncy` (`response: 0.34, zeta: 0.68`) * `1.2` | Pill/notch hover expand & lift |
| `notch_open` | Spring | `response: 0.42, zeta: 1.00` | Expanding Dynamic Island shell |
| `notch_close` | Spring | `response: 0.45, zeta: 1.00` | Collapsing Dynamic Island shell |
| `drop_reveal` | Spring | `response: 0.52, zeta: 0.80` | `NotchDropShape` liquid drop unfold |
| `drop_dismiss` | Spring | `response: 0.40, zeta: 0.95` | `NotchDropShape` retract |
| `pill_morph` | CubicBezier | `(0.16, 1.0, 0.3, 1.0)`, `0.70s` | Floating Dynamic Island morph fallback |
| `live_activity_in` | Spring | `response: 0.34, zeta: 0.88` + scale `0.965->1` | Compact live activity entrance |
| `tab_indicator` | Spring | `response: 0.32, zeta: 0.82` | Active tab pill & segmented control slide |
| `button_bounce` | Spring | `response: 0.30, zeta: 0.30`, scale `0.90` | Tactile bouncing button press |
| `parallax_in` | Spring | `response: 0.10, zeta: 0.50`, max `6.0 deg`, scale `1.02` | 3D tilt hover response |
| `parallax_out` | Spring | `response: 0.35, zeta: 0.60` | 3D tilt return to rest |
| `nudge` | Spring | out `(0.20, 0.55)` -> `160ms` -> back `(0.28, 0.72)` | Directional micro-nudge |
| `wiggle` | Spring | `±10 deg`, out `(0.18, 0.50)` -> back `(0.32, 0.72)` | Icon wiggle micro-feedback |
| `hud_circular` | Spring | `response: 0.35, zeta: 0.85` (icon `0.30, 0.60`) | Circular OSD arc & thumb |
| `hud_vertical` | Spring | `response: 0.55, zeta: 0.85`, bump `15pt`, rubberband `min(sqrt(excess)*1.5, 30)` | Vertical OSD capsule |
| `hud_numeric` | Spring | `response: 0.35, zeta: 0.75` | Morphing tabular numeric labels |
| `volume_capsule` | Spring | drag `(0.28, 0.80)`, release `(0.32, 0.80)`, swell `y: 1.14` `(0.30, 0.75)` | Volume slider |
| `notes_panel` | Spring | `response: 0.35, zeta: 0.80` | Editor / search panel reveal |
| `consent_pop` | Spring | `response: 0.38, zeta: 0.78` | Freefall consent capsule entrance |
| `marquee` | Linear | `30 pt/s`, loop spacing `20 pt`, initial pause `3.0 s` | Media / status title marquee |
| `pulse_idle` | Sine | `0.8 s` half-period, scale `1.0..1.2`, alpha `0.7..1.0` | Privacy mic/cam dot & idle breath |
| `waveform_smooth` | EMA | `0.85 * prev + 0.15 * next` at 60 Hz | Audio spectrum & waveform bars |
| `spinner` | Linear | `1.0 s` rotation, trim `0.25` | Active task / sync ring |
| `hello_snake` | EaseInOut | `4.0 s` sweep, `lineWidth: 8`, `blurRadius: 8` | Launch greeting stroke |

---

## 4. Typography Scale & Font Pairing
- **UI Sans**: System discovery prioritizing `Google Sans Flex` -> `Segoe UI Variable Display` -> `Fira Sans` -> `Adwaita Sans` -> `Inter` -> built-in fallback.
- **Monospace (tabular numerals, terminal, telemetry, timings)**: `JetBrains Mono` -> `Cascadia Code NF` -> `Fira Code` -> built-in mono.

| Role | Size (pt) | Weight | Tracking | Notes |
| :--- | :--- | :--- | :--- | :--- |
| `timer.hero` | `36` (`56` minimalistic) | Black / Bold | `-0.02em` | Monospace tabular digits |
| `timer.ring` | `28` | Black | `-0.02em` | Centered inside `110x110` ring |
| `timer.ruler_readout` | `34` | Semibold | `-0.02em` | Tabular digits above ruler |
| `gauge.center` | `16` (`30` donut) | Semibold / Bold | `-0.01em` | Rounded numeric readout |
| `panel.title` | `16–20` | Semibold | `-0.01em` | View headers |
| `body.primary` | `13–14` | Regular / Medium | `0` | Command responses, notes, chat |
| `body.compact` | `12–12.5` | Medium | `0` | Clipboard rows, live activity titles |
| `label.control` | `11–12` | Semibold | `0.01em` | Pills, tabs, buttons |
| `label.micro` | `9.5–10.5` | Medium / Semibold | `0.02em` | Badges, counters, telemetry units |

---

## 5. Component Specifications Checklist
- **Collapsed Idle Pill**: Privacy mic/cam dot (`6px`, pulsing when active), subtle breathing Urnav arc mark, compact clock/status, hover expansion.
- **Compact Live Activity**: Left icon/waveform (`AudioSpectrum`: 4 bars, `2px` wide, `2px` gap, `14px` tall, pill caps, reactive FFT) or `TimerLiveActivity` ring (`16px`, stroke `3px`) + scrolling `MarqueeText` title + right status/percentage.
- **Header & Tab Switcher**: Centered notch cutout spacer, leading glass capsule tab switcher (`Home`, `Stats`, `Timer`, `Clipboard`, `Tools`) with spring-sliding active pill (`accent @ 0.25` + subtle glow), trailing quick icons (`20x20` optical box: capture, mic, pin, settings).
- **Home / Assistant Tab**: Hero command input (auto-focus on hotkey), dual-brain model selector pill (`Local Ollama` / `Gemini` / `OpenRouter`), streaming executive response area, compact media pill (art `50x50` r=`12`, play/pause/skip + `VolumeCapsuleSlider`), quick system tile row, and **Freefall Consent Capsule** (`Allow once` / `Always` / `Deny` + countdown bar).
- **Stats Tab**: `UnifiedStatsCard` grid (CPU, GPU, Memory, Disk, Network) with `CircularGaugeView` (`72px`, stroke `8px`) + smooth dual timeline area graphs (`height: 36px`, stroke `2px`, gradient fill `0.30->0.10`), live real readings from `/proc` on Linux & Windows PDH/GlobalMemoryStatusEx fallback.
- **Timer Tab**: Interactive `RulerTimerPicker` (`0..90 min`, `10pt/min`, major `2x20`, minor `1.5x12`, edge fade `48pt`), preset cards (`Focus 25m`, `Break 5m`, `Deep Work 45m`), active animated ring (`110x110`, stroke `8px`) + play/pause/reset `46x46` circle buttons.
- **Clipboard Tab**: Search bar (`28px`, r=`9`), segmented filter pills (`All`, `Text`, `URL`, `Code`, `Pinned`), frosted item cards (`r=12`, colored type badge `34x34` r=`9`), copy/pin/delete hover actions, draggable-card visual polish.
- **Tools / Shelf Tab**: Sub-pills for **Notes** (colored indicator bar, list/editor split, auto-save), **Mini Terminal** (`JetBrains Mono 12pt`, `innerBottom` clip, gated command execution through Freefall safety rules!), **Color Picker** (swatch grid `32x32` circles + HEX/RGB/HSL inspector), and **Shelf** (dashed `r=16` drop zone + `105px` item tiles + File Intelligence 5-section summary trigger).
- **OSD HUD Overlays**: `CircularHUDView` (`65px`, `252°` arc, glowing thumb ball), `VerticalHUDView` (`36x160` capsule with rubberband stretch), and `CustomOSDView` (`200x200` r=`18`, 16-segment progress bar + morphing numeric label).
- **Screen Assistant**: Snip trigger + floating preview badge with OCR/vision context attached to command bar.
