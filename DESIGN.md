---
version: alpha
name: Urnav Atoll Liquid Glass
description: Dual-theme (Obsidian Liquid Glass & Warm Cloud-Cream) Dynamic Island design tokens ported from Atoll-dev with Urnav Solar Orange accent.
colors:
  obsidian-core: "#050608"
  obsidian-core-top: "#12151C"
  obsidian-control: "#141414"
  obsidian-text-primary: "#F5F7FA"
  obsidian-text-secondary: "#A7B0BE"
  obsidian-text-muted: "#7A8596"
  cream-core: "#F3ECE1"
  cream-core-top: "#FCF9F4"
  cream-control: "#EAE0D2"
  cream-text-primary: "#1E1A16"
  cream-text-secondary: "#574D43"
  cream-text-muted: "#73675B"
  primary: "#FF6B00"
  primary-hover: "#FFA040"
  primary-cream: "#D4550A"
  accent-blue: "#4794FF"
  status-green: "#33C759"
  status-start: "#24A144"
  status-yellow: "#EDBF33"
  status-orange: "#FA872E"
  status-red: "#F25C4C"
  status-purple: "#A87AE6"
  status-teal: "#5CB89E"
typography:
  timer-hero:
    fontFamily: JetBrains Mono
    fontSize: 36px
    fontWeight: 800
    lineHeight: 1.05
    letterSpacing: -0.02em
  timer-ring:
    fontFamily: JetBrains Mono
    fontSize: 28px
    fontWeight: 800
    lineHeight: 1.05
    letterSpacing: -0.02em
  panel-title:
    fontFamily: Google Sans Flex
    fontSize: 16px
    fontWeight: 600
    lineHeight: 1.25
    letterSpacing: -0.01em
  body-md:
    fontFamily: Google Sans Flex
    fontSize: 13px
    fontWeight: 400
    lineHeight: 1.45
    letterSpacing: 0em
  body-sm:
    fontFamily: Google Sans Flex
    fontSize: 12px
    fontWeight: 500
    lineHeight: 1.35
    letterSpacing: 0em
  label-md:
    fontFamily: Google Sans Flex
    fontSize: 11px
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: 0.01em
  label-sm:
    fontFamily: JetBrains Mono
    fontSize: 10px
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: 0.02em
rounded:
  ear-closed: 6px
  bot-closed: 14px
  pill-closed: 16px
  ear-open: 19px
  bot-open: 24px
  card: 12px
  control: 9px
  badge: 6px
  full: 999px
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 16px
  xl: 20px
  gutter: 24px
components:
  island-shell-dark:
    backgroundColor: "{colors.obsidian-core}"
    textColor: "{colors.obsidian-text-primary}"
    rounded: "{rounded.bot-open}"
    padding: 12px
  island-shell-cream:
    backgroundColor: "{colors.cream-core}"
    textColor: "{colors.cream-text-primary}"
    rounded: "{rounded.bot-open}"
    padding: 12px
  action-pill-primary:
    backgroundColor: "{colors.primary}"
    rounded: "{rounded.card}"
    padding: 10px
---

# Urnav Atoll Liquid Glass

## Overview
Urnav Jarvis v2 adopts Atoll's optical notch silhouette, concave top ears, continuous squircle curves, and spring-physics choreography, paired with two adaptive materials: **Obsidian Liquid Glass** (default dark command HUD) and **Warm Cloud-Cream** (daylight frosted parchment HUD).

## Colors
See `DESIGN_SYSTEM.md` §2 for alpha-layered surface tokens, specular rim weights, and semantic status mappings. All body and secondary text maintains ≥4.5:1 contrast in both themes.

## Typography
System sans (`Google Sans Flex` / `Segoe UI Variable Display` / `Fira Sans` / `Adwaita Sans`) paired with tabular `JetBrains Mono` for telemetry, timers, terminal output, and shortcut badges.

## Layout
Collapsed idle pill anchors top-center (`150×32` notch / `185×32` pill) without stealing focus. Expanded hub opens smoothly to `640px+` wide (`200–332px` tall per active tab) with a `32px` header band and `12–20px` outer padding.

## Elevation & Depth
Single coherent optical elevation system rendered in WGSL: soft offset ambient drop shadow + subtle inner Fresnel glow + 1 px top-biased specular hairline rim. Never stack heavy drop shadows inside nested cards.

## Shapes
Exact analytical SDFs for `NotchShape` (concave quadratic top ears), `DynamicIslandPillShape` (continuous squircle), `NotchDropShape` (liquid drop neck-to-body morph), and `BottomRoundedRectangle`.

## Components
See `DESIGN_SYSTEM.md` §5 for Home/Assistant, Stats, Timer, Clipboard, Tools/Shelf, Consent Capsule, Live Activities, and OSD HUDs.

## Do's and Don'ts
- Do drive every morph, tab slide, hover bounce, and card reveal with interruptible damped springs.
- Do sleep the render loop at 0% idle redraw when settled.
- Do keep copy concise, crisp, and emoji-free in system chrome.
- Don't use flat opaque gray boxes, linear snaps, or nested bordered card soup.
- Don't fall back to unstyled default widget chrome.
