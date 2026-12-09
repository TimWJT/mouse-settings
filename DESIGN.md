# Mouse Settings design

**Character:** clean, fixed-size, self-explanatory, dark-first. Software mode (the app controls the mouse while it runs, like G Hub) by default on Windows; onboard-memory editing when it's off. No per-game background watcher, no Actions.

## Tokens (see `src/app.css`)
- **Soft dark tonal layers (no harsh borders):** `#17181d` sidebar, `#131417` canvas, `#1e2025` cards, `#272a31` / `#323640` active controls, with a subtle top-edge light catch (`inset 0 1px 0 rgba(255, 255, 255, 0.045)`).
- **High-legibility text:** `#f0f1f5` primary, `#c8cbd6` secondary, `#9ea3b2` labels.
- **Configurable accent:** 6 dark-mode swatches (Blue, Orange, Amber, Green, Purple, Pink) in the sidebar footer, saved in `localStorage`.

## Layout (Locked `100vh`, zero resizing/jumping between tabs)
- **Single left sidebar (`238px`):** device card + profile switcher (`P1 / P2 / F1` + `Set active`), primary nav (`Sensitivity`, `Buttons`, `Lighting`, `Raw bytes`), Accent swatches, `Backups` & `Refresh`, and the `Save to mouse` / `Discard` dock.
- **Sensitivity (DPI):**
  - Top full-width **DPI Speeds** card: logarithmic slider (drag pins or click empty track to add up to 5 stages, automatic label stagger) + inline bottom bar `[ −50 | DPI | +50 ]`, `Default`, `DPI Shift`, `Remove`.
  - Bottom **Report Rate** card: ascending `125 Hz · 250 Hz · 500 Hz · 1000 Hz`.
- **Buttons:** `Normal` / `G-Shift` toggle + fixed-height 2-pane split: clickable G502 schematic & 11-slot list on the left; `Commands`, `Keys` (inline live capture + modifiers/dropdown), `System`, and `Macros` (list + inline macro editor) on the right.
- **Lighting:** fixed-height 2-pane split: live animated mouse LED preview (clickable Zone 1/2) on the left; underline Zone tabs, Effect (`Off / Fixed / Breathing / Cycle`), Colour, Effect Rate (`ms`), Effect Brightness (`%`), and `Sync Lighting Zones` on the right.
- **Raw Bytes:** fixed-height scrollable 256-byte hex dump.

## Rules
- **Self-explanatory UI:** no instructional filler text.
- Edits save and apply on their own (no Save button). Software mode never writes to the mouse's memory.
- Unknown values are preserved byte-for-byte intact.
