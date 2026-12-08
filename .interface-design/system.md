# AURA-APEX — Interface Design System

**Brand Anchor:** Canonical Aura Circle orbital medallion (`/mnt/agentmem/brand/aura-circle/`) + companion Aura Brass Peak mark (`assets/mark.png`) + 4 fixed slanted Aura spectrum stripes (`#E4312B`, `#F8B91E`, `#2FAE4E`, `#1AA6E0`).

## Direction & Craft
- **Feel:** Precision local-first hardware studio — calm obsidian or porcelain canvas, crisp hairline boundaries, tactile 3D mechanical keycaps, smooth 60fps interpolated telemetry, zero UI-thread stalls.
- **Layout Architecture:**
  - Fixed `236px` left navigation rail (`p.rail`) with brand lockup, System Health radial ring, gliding luminous active-nav indicator (`animate_value_with_time`), and pinned bottom footer (`TopBottomPanel::bottom` allocated before nav items) containing API status, 4-dot Theme Studio pill, and live compact telemetry strip.
  - Top page header (`p.rail` at 86% alpha) with title, subtitle, and right-aligned primary/secondary action keycaps.
  - Centered reading measure (`max_measure = 1360px`) with subtle `170ms` cubic ease-out page settle (`9px` slide).
  - Living studio backdrop (`draw_studio_backdrop`): subtle architectural dot grid + drifting 4-stop Aura Circle halftone ribbon.

## Tokens & Color Rules
- **10 Studio Themes (`src/theme.rs` & `/mnt/agentmem/brand/aura-circle/tokens.json`):**
  - 3 Aura Classics: `Aura Circle` (default dark), `Aura Nature`, `Atelier Paper` (light)
  - 7 Original Material Worlds: `Copper Basalt`, `Kyoto Vermilion`, `Saffron Indigo`, `Porcelain Cobalt` (light), `Espresso Rose`, `Arctic Lime`, `Plum Amber`
- **egui Alpha Rule:** Never pass unmultiplied RGB (`r/g/b > a`) to `Color32::from_rgba_premultiplied` (produces additive glow). Use `theme::rgba(r, g, b, a)` for `const` palettes and `Color32::from_rgba_unmultiplied` at runtime.
- **Input Placeholders:** Keep `Visuals::override_text_color = None` and style hints explicitly via `theme::hint(...)` (low-opacity muted ink so typing never collides with hints).

## Component Patterns
- **`TactileButton` (`btn_primary`, `btn_secondary`, `btn_teal`, `btn_chip`, `btn_small`)**: Grounded drop shadow, `2.2–3.4px` bevel plinth, top specular catchlight, smooth hover lift, and guaranteed `280ms` press-in + spring-back + expanding confirmation pulse ring. Compute `txt_col` *before* `layout_no_wrap` so disabled light-mode buttons render crisply with `p.dim` on `p.field`.
- **Smooth Telemetry:** Always collect OS/process/disk telemetry on a background thread (`TelemetryCollector::spawn_background_sampler`) and exponentially ease display numbers at 60fps (`tick_smooth_values`).
- **Clipboard & Text Selection:** Use `clipboard_ui.rs` (`Ctrl+A/C/X/V`, right-click menu, non-blocking `wl-copy`/`wl-paste` on Wayland, cached persistent `arboard` on Windows, `drag_select_autoscroll` on all scrollable text views).
- **Theme Persistence:** Stored as `theme_id` in `~/.aura/aura-cleaner-config.json` (`0600`) and switched live via the floating **Theme Studio · 10 Worlds** 2-column swatch modal (`Esc` or `×` to close).
