# Mouse Settings

An offline settings app for gaming mice. It currently supports only the **Logitech G502 HERO** (wired, USB `046D:C08B`). It sets DPI stages, polling rate, buttons (normal and G-Shift), macros and the two lighting zones.

It has two modes:

- **Software mode** (Windows, on by default): like Logitech G Hub, the app controls the mouse while it runs. Changes apply straight away and never write to the mouse's memory. Keys, macros, DPI and profile buttons are run by the app; left, right, middle, back and forward stay on the mouse. Closing the window keeps it running in the tray; **Quit** in the tray menu gives the mouse back to its own settings.
- **Onboard mode** (software mode off, and always on Mac and Linux): the app edits the profiles stored on the mouse itself, so they work on any PC without software.

No account. The only network use is a check for a new version on GitHub, once a day and from **Check for updates** in the tray menu (Windows). A new version is offered once; updates are only installed if their signature matches the key built into the app.

Unofficial: not made by, affiliated with or endorsed by Logitech. Source: https://github.com/TimWJT/mouse-settings.

## Download

### [⬇️ Download Mouse Settings for Windows](https://github.com/TimWJT/mouse-settings/releases/latest)

**Recommended for most people.** On that page, click **Download Mouse Settings for Windows** at the top, then open the file it downloads.

On a Mac or Linux? The same page lists every other file under **Other downloads**. Close Logitech G Hub before you open the app.

## Software mode

- **Turn it on or off:** Settings → **Software mode**, or the tray icon's menu.
- **Start with Windows:** Settings → **Start with Windows**. The app then starts hidden in the tray.
- **Profiles:** software mode keeps its own 5 profiles (copied from the mouse the first time) in `%APPDATA%\com.mousesettings.desktop\software.json`. Settings → **Profiles** sets how many are in use.
- **Macros:** No Repeat, While Holding and Toggle. Anything a macro holds down is let go when it stops.
- **Tilt left/right** scroll sideways, repeating while held.
- **If the app is closed by force** (Task Manager, crash), unplug and replug the mouse to give it back its own settings.
- Software mode never writes to the mouse's memory, so it can't wear it out or damage a profile.

## How it keeps your mouse safe

1. **Edits start from what's on the mouse.** The app reads the profile, you change things, and on save it re-reads the profile and changes only the fields you touched. If the profile on the mouse changed since you loaded it, nothing is written and you're asked to Refresh. Anything it doesn't understand (macros, unknown lighting effects, reserved bytes) is kept byte for byte.
2. **Checks before writing.** It refuses unless: the profile's checksum is valid, the mouse uses 256-byte memory sectors, the profile list's checksum is valid, and the profile slot is switched on in that list. It never writes the profile list (sector 0) or the factory profiles.
3. **Backup first.** The old profile is saved to the app's data folder before every write. If the backup fails, nothing is written. Restore any backup from Settings → **Restore Points**; **Back up all profiles** saves every profile at once.
4. **Read-back.** After writing, it reads the profile back and compares every byte. If anything fails once writing has started, the error names the backup to restore.

### Recovering changes

If a tray or mouse switch interrupts a failed save, the sidebar offers **Recover** or **Discard**. Switch back to the original mode to recover. The app keeps these profile drafts locally across restarts and checks for newer edits before applying them.

New backups live in separate `backups/onboard` and `backups/software` folders. Software mode normally takes one restore point per edited profile every five minutes. A restore that changes a profile always backs up its previous state first.

Older files in the shared folder appear as **Unknown mode**. Select **Import** twice to apply one to the current mode. An imported profile changes known settings only. Profile restores keep the current button assignment when a backup would introduce a macro binding, because macro numbers can be reused. Check the macro and bind it manually if needed. Importing a macro itself replaces the indicated slot and can affect every button that uses it.

## Running it

```bash
npm install
```

```bash
npm run app:dev
```

`npm run app:build` makes the installer. Close Logitech G Hub first; it can hold the mouse's settings interface.

Windows is the tested platform. Linux and macOS builds use the same code through `hidapi` but haven't been tried on a real mouse. On Linux, building needs `libudev-dev`, and the app needs access to the mouse's hidraw device, e.g. `/etc/udev/rules.d/70-mouse-settings.rules`:

```
KERNEL=="hidraw*", ATTRS{idVendor}=="046d", ATTRS{idProduct}=="c08b", TAG+="uaccess"
```

To look at the page without the mouse (uses a built-in sample profile):

```bash
npm run preview
```

## Tests

```bash
npm test
```

```bash
npm run test:rust
```

The Rust tests run every operation against a simulated mouse that parses the real HID++ byte layout and rejects wrong layouts, so a framing mistake fails a test rather than touching hardware.

## Updates

Windows copies installed with the setup file check GitHub once a day (and from **Check for updates** in the tray). A new version is offered once in a Yes/No box; afterwards the tray item reads **Install update x.y.z**. Installing hands the mouse back, runs the new setup file with a progress bar, and the app reopens by itself.

An update is only run if `<setup file>.sig` matches `assets/update-key.pub`. The release workflow makes the `.sig` with `tools/sign-release.ps1` and the `UPDATE_SIGNING_KEY` repository secret, the private half from `tools/make-signing-key.ps1` (run once; a new key stops installed copies from updating).

`cargo test real_github -- --ignored` checks the real GitHub answer.

## Where the protocol details come from

Clean-room: written from public sources only, with no Logitech code and nothing decompiled.

| What | Source | Confidence |
| --- | --- | --- |
| HID++ 2.0 framing, IRoot, feature lookup | Logitech's public HID++ 2.0 docs, Solaar, libratbag | High |
| `0x8100` onboard profiles: read/write/mode/current profile | libratbag (MIT), Solaar behaviour | High |
| Profile layout: DPI, report rate, button and name offsets, CRC | libratbag `hidpp20_internal_profile`, checked against a real G502 HERO dump | High |
| Button types: mouse, key, media, disabled | libratbag; mouse and key confirmed in the real dump | High |
| Special function ids (DPI up/down, sniper, profile cycle…) | libratbag's table | **Medium: confirm on the mouse** |
| Lighting: off and fixed colour | libratbag; fixed confirmed in the real dump | High |
| Lighting: breathing and colour cycle byte layout | libratbag | **Medium: confirm on the mouse** |
| Which lighting zone is the logo and which the DPI lights | not known | Labelled "zone 1/2" |
| Which slot is which physical G-button | checked on a real G502 HERO (button-press events) | High |
| Software mode: `0x8110` button spy/remap, `0x2201` DPI, `0x8060` report rate, `0x8070` lighting | Logitech's public feature docs, Solaar, libratbag; checked on a real G502 HERO | High |
| Onboard macro byte layout for mouse buttons and repeats | not documented anywhere public | **Low: only matters for a later "Save to mouse"** |

First check on real hardware: press Refresh and compare what the app shows with what the buttons actually do now. If they match, the medium-confidence rows are right.

## Layout

```
src-tauri/src/
  main.rs        Tauri commands (async; the UI thread never touches USB)
  worker.rs      one thread owns the USB handle and runs jobs in order
  hidpp/         HID++ 2.0 framing, feature-index cache, hidapi transport
  device.rs      onboard-profile operations and the write safety checks
  software.rs    software mode: its profiles file, taking and giving back control
  engine.rs      what each button press does in software mode
  live.rs        live HID++ calls (DPI, report rate, lighting, buttons)
  input.rs       sends keys, mouse buttons and macros to Windows
  macros.rs      onboard macro codec
  autostart.rs   Start with Windows
  profile.rs     lossless 256-byte profile codec
  backup.rs      backup files
  mock.rs        simulated mouse for tests
src-tauri/examples/
  probe.rs       read-only check of what the mouse supports
  restore.rs     gives the mouse back if the app was killed
src/
  main.js        page: render + collect edits
  model.js       labels, key codes, change summaries (unit-tested)
  api.js         backend calls, or a sample mouse in a plain browser
```

The previous version (v1) is archived in `../_archive/`.
