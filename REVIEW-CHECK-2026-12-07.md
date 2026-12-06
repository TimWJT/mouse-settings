# Check of the other AI's review changes (2026-12-07)

The other AI left no report. Its work is uncommitted changes from 7 Dec 00:21: Rust fixes, CI pinning and a full UI redesign (`src/app.css`, `src/index.html`, `src/main.js`). A Claude subagent read the whole diff and ran the tests. It changed nothing. It didn't build `dist/` (that writes into the repo), so the new UI hasn't been looked at in a browser yet.

## Verdict
**Keep all of it.** It has no broken wiring, lost features or wrong Rust logic. The fixes below are optional.

**Tests:** `npm test` passed 6/6, and `cargo test` passed 36/36, including 2 new tests. esbuild bundles the JS and CSS with no errors.

## What changed (all good)
- `device.rs:74`: the profile list no longer reads the 2 CRC bytes as a fake extra profile slot. Tested.
- `profile.rs:144-166`: breathing and cycle lighting with an out-of-range speed is kept byte for byte. Before, saving any unrelated change failed. Tested.
- `worker.rs:66-76`: after you unplug and replug the mouse, it reconnects once before any write, so you no longer get one error. A failed write is never retried. Tested.
- `backup.rs:37-47`: two saves can't pick the same backup file name.
- `transport.rs:48`: Linux-only. It looks right but can't be compiled on Windows.
- `release.yml`: Actions are pinned to commit SHAs. The pins were checked against their tags. (The `dtolnay/rust-toolchain` pin is a real commit but is no longer on the `stable` branch. It still installs stable, so it's harmless.)
- `serve.mjs`: a bad URL returns 400 instead of crashing the preview server. `api.js`: sample-mouse mode handles duplicate or missing backups.
- **UI redesign:** every id `main.js` uses exists in `index.html`, and it makes the same 8 API calls. Dropdowns became chips, and backups moved from the sidebar to a dialog (the README was updated). Read-only profiles disable every control.
  - New: draggable DPI pins, action search, a key-picker dialog, Ctrl+S to save, "Sync Zone 2 to Zone 1" and per-button undo.

## Optional fixes (minor bugs the review missed)
1. **DPI tick labels are in the wrong places** (`app.css:727`). The pins use a log scale but the labels are spaced evenly, so they don't line up. Move them to log positions or drop them.
2. **The top bar goes stale when the mouse disconnects** (`main.js:163-173`). The G Hub warning and the old device name stay on screen. This was already the case before the redesign.
3. **A failed backup write leaves a partial file** that still shows in the Backups list. Loading it safely rejects it on checksum. Delete the file on error.
4. **The DPI track pins only work with a mouse.** Keyboard users can still set DPI from the left panel.

## Next step
Run the app (or `npm run build` and open `dist/`) and look at the new UI before committing.
