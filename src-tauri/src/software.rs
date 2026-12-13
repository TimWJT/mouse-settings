//! Software mode (like G Hub): while the app runs, the mouse is in host mode and the app
//! applies the settings live and runs buttons and macros itself. Nothing is written to the
//! mouse's onboard memory; when the app quits the mouse goes back to its own profiles.
//!
//! Settings live in the app's own file (`software.json`): five profiles stored as 256-byte
//! profile images (first copied from the mouse, so unknown bytes and bindings survive, and
//! a later "Save to mouse" can write them as they are) plus the macros.
//!
//! On (re)connect: host mode → button map (mouse-handled vs app-handled buttons) → button
//! spy on → LEDs to software → DPI, report rate and lighting. A replug puts the mouse back
//! in onboard mode, so the worker re-arms whenever the connection drops or `getMode` says
//! onboard.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::backup;
use crate::device::{Mode, Mouse, MouseInfo, Slot, WriteReport};
use crate::engine::{Action, Engine, Input};
use crate::error::Error;
use crate::hidpp::Transport;
use crate::input::{InputSink, Runner};
use crate::macros::{self, Macro};
use crate::profile::{Binding, ProfileImage, Settings, PROFILE_LEN};

/// Profile addresses software mode offers (the page's "profiles 1–5").
pub const ADDRESSES: [u16; 5] = [1, 2, 3, 4, 5];
/// Ids given to macros, the same range onboard macro sectors use, so bindings stay valid
/// for a later "Save to mouse".
const MACRO_IDS: std::ops::RangeInclusive<u16> = 6..=255;
/// Wait between connection attempts while the mouse is missing.
pub const RETRY: Duration = Duration::from_secs(2);
/// Tilt held: first repeat after this, then every `SCROLL_EVERY`.
const SCROLL_DELAY: Duration = Duration::from_millis(350);
const SCROLL_EVERY: Duration = Duration::from_millis(60);
/// Key binding held: first repeat after this, then every `KEY_EVERY` (Windows' defaults).
const KEY_DELAY: Duration = Duration::from_millis(500);
const KEY_EVERY: Duration = Duration::from_millis(33);
/// Software mode saves make a restore point at most this often per profile (edits come
/// every half second while you drag a slider).
const RESTORE_POINT_EVERY: Duration = Duration::from_secs(5 * 60);
/// How often to check the mouse is still in host mode.
const MODE_CHECK: Duration = Duration::from_secs(3);

pub type Emit = Arc<dyn Fn(&str, serde_json::Value) + Send + Sync>;

/// Each run has a distinct token. Odd tokens identify software backups, even ones onboard.
pub fn next_session(software: bool) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed) * 2 + u64::from(software)
}

/// The app's own settings file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub software_mode: bool,
    /// How many of `ADDRESSES` are in use (1..=5). 0 until copied from the mouse.
    pub profile_count: u8,
    pub active: u16,
    /// Address → 256-byte profile image, hex.
    pub profiles: BTreeMap<u16, String>,
    pub macros: Vec<Macro>,
    /// What `load` had to fix, for the page (not saved).
    #[serde(skip)]
    pub load_note: Option<String>,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            software_mode: true,
            profile_count: 0,
            active: 1,
            profiles: BTreeMap::new(),
            macros: Vec::new(),
            load_note: None,
        }
    }
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0)
        .then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect())
        .flatten()
}

/// Never overwrite an earlier recovery copy, even in the same second.
fn keep_damaged(path: &Path, bytes: &[u8]) -> Result<PathBuf, Error> {
    use std::io::Write;
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let fail = |e| Error::Invalid(format!("Couldn't preserve the damaged settings file ({e}). Software mode didn't start."));
    let mut n = 0;
    loop {
        let aside = path.with_extension(format!("bad-{secs}-{n}.json"));
        match fs::OpenOptions::new().write(true).create_new(true).open(&aside) {
            Ok(mut f) => {
                f.write_all(bytes).and_then(|_| f.sync_all()).map_err(fail)?;
                return Ok(aside);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(fail(e)),
        }
    }
}

impl Store {
    /// The saved settings, or defaults if there's no file yet. A file that isn't valid JSON
    /// is moved aside (`software.bad-<time>.json`) so its macros aren't lost for good. Any
    /// other problem (say, antivirus or a sync app holding the file) is an error after a few
    /// tries: starting empty would copy the mouse again and save over the real settings.
    pub fn load(path: &Path) -> Result<Store, Error> {
        let mut tries = 0;
        let bytes = loop {
            match fs::read(path) {
                Ok(b) => break b,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Store::default()),
                Err(e) if tries >= 4 => {
                    return Err(Error::Invalid(format!(
                        "Couldn't read the app's settings file ({e}), so software mode didn't start. Close anything that might be using {}, then turn software mode on again.",
                        path.display()
                    )))
                }
                Err(_) => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        };
        match serde_json::from_slice::<Store>(&bytes) {
            Ok(mut s) => {
                s.load_note = s.repair(path, &bytes)?;
                Ok(s)
            }
            Err(_) => {
                let aside = keep_damaged(path, &bytes)?;
                fs::remove_file(path).map_err(|e| Error::Invalid(format!("Couldn't move damaged settings aside ({e})")))?;
                Ok(Store {
                    load_note: Some(format!("Unreadable settings were kept as {}.", aside.display())),
                    ..Store::default()
                })
            }
        }
    }

    /// Fixes a file that is valid JSON but damaged inside (a profile that can't be read or
    /// fails its checksum, counts out of range), so nothing is silently dropped or saved
    /// over. The file is copied aside first (`software.bad-<time>.json`); if that copy
    /// fails, software mode doesn't start. Returns what was fixed, for the page.
    fn repair(&mut self, path: &Path, bytes: &[u8]) -> Result<Option<String>, Error> {
        if self.profiles.is_empty() && self.profile_count == 0 && self.active == 1 && self.macros.is_empty() {
            return Ok(None); // never copied from the mouse yet
        }
        // Never load an ambiguous or invalid macro library into the input engine.
        let mut ids = std::collections::BTreeSet::new();
        for m in &self.macros {
            if !m.id.is_some_and(|id| MACRO_IDS.contains(&id) && ids.insert(id))
                || m.offset != macros::CODE_AT || macros::encode_sector(m).is_err()
            {
                let aside = keep_damaged(path, bytes)?;
                return Err(Error::Invalid(format!(
                    "Invalid or duplicate macro in the settings file. Software mode didn't start. A copy was kept as {}.",
                    aside.display()
                )));
            }
        }
        let good = |hex: &String| {
            from_hex(hex).and_then(|b| ProfileImage::from_bytes(&b).ok()).filter(|i| i.crc_ok()).is_some()
        };
        let readable: Vec<u16> = ADDRESSES.iter().copied().filter(|a| self.profiles.get(a).is_some_and(good)).collect();
        let damaged: Vec<u16> = ADDRESSES.iter().copied().filter(|a| !readable.contains(a)).collect();
        let extra = self.profiles.keys().any(|a| !ADDRESSES.contains(a));
        let count_ok = (1..=ADDRESSES.len() as u8).contains(&self.profile_count);
        let active_ok = count_ok && (1..=self.profile_count as u16).contains(&self.active);
        if damaged.is_empty() && !extra && count_ok && active_ok {
            return Ok(None);
        }
        let aside = keep_damaged(path, bytes)?;
        let kept = format!("The original file was kept as {}.", aside.display());
        if readable.is_empty() {
            // Nothing usable: copy the profiles and macros from the mouse again.
            self.profiles.clear();
            self.profile_count = 0;
            self.active = 1;
            return Ok(Some(format!(
                "None of the profiles in the app's settings file could be read, so they and the macros were copied from the mouse again. {kept}"
            )));
        }
        let first = self.profiles[&readable[0]].clone();
        self.profiles.retain(|a, hex| ADDRESSES.contains(a) && good(hex));
        for &a in &damaged {
            self.profiles.insert(a, first.clone());
        }
        self.profile_count = self.profile_count.clamp(1, ADDRESSES.len() as u8);
        if !(1..=self.profile_count as u16).contains(&self.active) {
            self.active = 1;
        }
        Ok(Some(if damaged.is_empty() {
            format!("The app's settings file had a wrong profile count or active profile, so it was corrected. {kept}")
        } else {
            let list = damaged.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(", ");
            format!("Profile {list} in the app's settings file couldn't be read, so it now starts as a copy of profile {}. {kept}", readable[0])
        }))
    }

    /// Writes the file through a temporary one, so a crash can't leave half a file.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        let fail = |e: std::io::Error| Error::Invalid(format!("Couldn't save the app's settings file ({e})"));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(fail)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_vec_pretty(self).map_err(|e| Error::Invalid(e.to_string()))?;
        {
            use std::io::Write;
            let mut f = fs::File::create(&tmp).map_err(fail)?;
            f.write_all(&text).map_err(fail)?;
            f.sync_all().map_err(fail)?;
        }
        fs::rename(&tmp, path).map_err(fail)
    }
}

pub struct Soft {
    /// This run's number (see `next_session`).
    pub session: u64,
    path: PathBuf,
    backups: PathBuf,
    pub store: Store,
    images: BTreeMap<u16, ProfileImage>,
    engine: Engine,
    runner: Runner,
    emit: Emit,
    pub armed: bool,
    /// The button map the mouse had before this app changed it, put back on exit.
    orig_map: Option<Vec<u8>>,
    /// Effect ids per lighting zone (index = effect index), from the mouse.
    leds: Vec<Vec<u16>>,
    applied: Option<Settings>,
    applied_dpi: Option<u16>,
    /// What the mouse refused on the last apply: sent again next time even if unchanged.
    refused: Refused,
    pub last_error: Option<String>,
    /// `last_error` is from settings the mouse refused, so a clean apply clears it.
    apply_problem: bool,
    /// A problem found when loading the settings file, shown once software mode starts.
    load_note: Option<String>,
    last_attempt: Option<Instant>,
    last_mode_check: Instant,
    /// Set when arming was refused (not a lost connection): no more automatic retries
    /// until the mouse is replugged or software mode is turned off and on.
    pub gave_up: bool,
    /// A held tilt: (slot, clicks, next repeat).
    scrolling: Option<(usize, i32, Instant)>,
    /// A held key binding: (slot, key usage, next repeat). Only the latest one repeats,
    /// like a keyboard.
    repeating: Option<(usize, u8, Instant)>,
    /// When each profile last got a restore point.
    restore_points: BTreeMap<u16, Instant>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    pub armed: bool,
    pub last_error: Option<String>,
    pub supported: bool,
    /// Token of the current mode run. The page sends it back with each change.
    pub session: u64,
}

/// Live settings the mouse refused (not a lost connection), retried on the next apply.
#[derive(Default)]
struct Refused {
    rate: bool,
    map: bool,
    zones: Vec<usize>,
}

impl Soft {
    pub fn new(path: PathBuf, backups: PathBuf, mut store: Store, sink: Arc<dyn InputSink>, emit: Emit) -> Soft {
        // `Store::load` already fixed what it could, and says what in `load_note`.
        let images: BTreeMap<u16, ProfileImage> = store
            .profiles
            .iter()
            .filter(|(a, _)| ADDRESSES.contains(a))
            .filter_map(|(&a, hex)| Some((a, ProfileImage::from_bytes(&from_hex(hex)?).ok()?)))
            .collect();
        let load_note = store.load_note.take();
        let mut soft = Soft {
            session: next_session(true),
            path,
            backups,
            store,
            images,
            engine: Engine::default(),
            runner: Runner::new(sink),
            emit,
            armed: false,
            orig_map: None,
            leds: Vec::new(),
            applied: None,
            applied_dpi: None,
            refused: Refused::default(),
            last_error: None,
            apply_problem: false,
            load_note,
            last_attempt: None,
            last_mode_check: Instant::now(),
            gave_up: false,
            scrolling: None,
            repeating: None,
            restore_points: BTreeMap::new(),
        };
        soft.engine.set_macros(&soft.store.macros);
        if let Some(s) = soft.active_settings() {
            soft.engine.set_settings(s, true);
        }
        soft
    }

    pub fn status(&self) -> Status {
        Status {
            enabled: true,
            armed: self.armed,
            last_error: self.last_error.clone(),
            supported: cfg!(windows),
            session: self.session,
        }
    }

    fn emit_status(&self) {
        (self.emit)("software-status", json!(self.status()));
    }

    /// Records a problem and tells the page (only when it's a new one, so a mouse that
    /// stays unplugged doesn't send the same status every retry).
    pub fn fail(&mut self, e: &Error) {
        let msg = e.to_string();
        if self.last_error.as_deref() != Some(msg.as_str()) {
            self.last_error = Some(msg);
            self.apply_problem = false;
            self.emit_status();
        }
    }

    /// Stops the macros on `slots` (their binding or macro changed, so their button might
    /// no longer stop them).
    fn stop_slots(&mut self, slots: impl IntoIterator<Item = usize>) {
        for slot in slots {
            self.runner.stop(slot);
            self.engine.clear_toggle(slot);
        }
    }

    /// Buttons of the active profile (either layer) bound to macro `id`.
    fn slots_running(&self, id: u16) -> Vec<usize> {
        let Some(s) = self.engine.settings() else { return Vec::new() };
        (0..s.buttons.len().max(s.gshift_buttons.len()))
            .filter(|&i| {
                [s.buttons.get(i), s.gshift_buttons.get(i)]
                    .into_iter()
                    .flatten()
                    .any(|b| matches!(b, Binding::Macro { sector, .. } if *sector == id))
            })
            .collect()
    }

    pub fn seeded(&self) -> bool {
        !self.images.is_empty()
    }

    fn active_settings(&self) -> Option<Settings> {
        self.images.get(&self.store.active).map(|i| i.settings())
    }

    /// Writes `store` with `images` to the file and only then makes them the app's own, so
    /// a failed write leaves the running app matching the file.
    fn commit(&mut self, mut store: Store, images: BTreeMap<u16, ProfileImage>) -> Result<(), Error> {
        store.profiles = images.iter().map(|(&a, i)| (a, to_hex(i.bytes()))).collect();
        store.save(&self.path)?;
        self.store = store;
        self.images = images;
        Ok(())
    }

    /// `commit` with the store changed by `change` (profile images unchanged).
    fn commit_store(&mut self, change: impl FnOnce(&mut Store)) -> Result<(), Error> {
        let mut store = self.store.clone();
        change(&mut store);
        self.commit(store, self.images.clone())
    }

    /// True when it's time to try connecting again.
    pub fn due(&mut self) -> bool {
        let due = !self.gave_up && self.last_attempt.map_or(true, |t| t.elapsed() >= RETRY);
        if due {
            self.last_attempt = Some(Instant::now());
        }
        due
    }

    /// First run: copies the mouse's profiles and this app's onboard macros. Read-only.
    fn seed<T: Transport>(&mut self, m: &mut Mouse<T>) -> Result<(), Error> {
        let info = m.info()?;
        let mut images = BTreeMap::new();
        let mut enabled = 0u8;
        for slot in info.slots.iter().filter(|s| s.writable && ADDRESSES.contains(&s.address)) {
            let image = m.read_profile(slot.address)?;
            if image.crc_ok() {
                images.insert(slot.address, image);
                enabled += slot.enabled as u8;
            }
        }
        // Empty slots start as a copy of the first good profile (or a factory one).
        let template = match images.values().next() {
            Some(i) => *i,
            None => {
                let rom = info.slots.iter().find(|s| !s.writable).ok_or_else(|| {
                    Error::Refused("the mouse has no readable profile to start from".into())
                })?;
                let image = m.read_profile(rom.address)?;
                if !image.crc_ok() {
                    return Err(Error::Refused("the mouse's profiles fail their checksums".into()));
                }
                image
            }
        };
        for a in ADDRESSES {
            images.entry(a).or_insert(template);
        }
        let mut store = self.store.clone();
        store.profile_count = enabled.clamp(1, ADDRESSES.len() as u8);
        store.active = if ADDRESSES.contains(&info.current_profile) { info.current_profile } else { 1 };
        if store.active > store.profile_count as u16 {
            store.active = 1;
        }
        // Macros that can't be read: try again later if the connection dropped, otherwise
        // start without them and say so.
        let mut note = None;
        store.macros = match m.list_macros() {
            Ok(list) => list,
            Err(e) if e.drops_connection() => return Err(e),
            Err(e) => {
                note = Some(format!("The mouse's macros couldn't be copied ({e}), so software mode started without them."));
                Vec::new()
            }
        };
        self.commit(store, images)?;
        if note.is_some() {
            self.last_error = note;
        }
        self.engine.set_macros(&self.store.macros);
        self.engine.set_settings(self.active_settings().unwrap_or_else(|| template.settings()), true);
        Ok(())
    }

    /// Takes control of the mouse: host mode, button map and spy, LEDs, then all settings.
    pub fn arm<T: Transport>(&mut self, m: &mut Mouse<T>) -> Result<(), Error> {
        self.last_error = self.load_note.take();
        self.apply_problem = false;
        if !self.seeded() {
            self.seed(m)?;
        }
        m.hidpp.listening = true;
        m.set_mode(false)?;
        let count = m.spy_button_count()?;
        if self.orig_map.is_none() {
            // A slot sending nothing means an earlier run (crash, kill, log off) left the
            // mouse diverted: its real map is the default 1..=count.
            let read = m.spy_map(count)?;
            self.orig_map = Some(if read.contains(&0) { (1..=count).collect() } else { read });
        }
        m.start_spy()?;
        // Lighting is optional: a failure here leaves the LEDs as they were. The effect list
        // is fixed in the mouse, so it's read once (11 requests) rather than on every re-arm.
        if self.leds.is_empty() {
            match m.led_effects() {
                Ok(l) => self.leds = l,
                Err(e) if e.drops_connection() => return Err(e),
                Err(e) => self.last_error = Some(format!("Lighting can't be changed live: {e}")),
            }
        }
        if let Err(e) = m.led_software_control(true) {
            if e.drops_connection() {
                return Err(e);
            }
        }
        self.engine.reset_held();
        self.applied = None;
        self.applied_dpi = None;
        self.refused = Refused::default();
        self.armed = true;
        self.last_mode_check = Instant::now();
        self.apply(m)?;
        self.emit_status();
        #[cfg(debug_assertions)]
        eprintln!("armed: host mode, button map set, spy on");
        Ok(())
    }

    /// Sends whatever changed since the last apply (everything after `arm`). Problems
    /// that don't lose the connection are recorded, and the rest still applies.
    pub fn apply<T: Transport>(&mut self, m: &mut Mouse<T>) -> Result<(), Error> {
        let Some(s) = self.engine.settings().cloned() else { return Ok(()) };
        let old = self.applied.clone();
        // Anything refused last time is sent again; anything refused now waits for next time.
        let retry = std::mem::take(&mut self.refused);
        let mut refused = Refused::default();
        let mut problems: Vec<String> = Vec::new();
        // Ok(true): the mouse took it. Ok(false): refused (recorded, the rest still applies).
        let mut check = |r: Result<(), Error>| -> Result<bool, Error> {
            match r {
                Err(e) if e.drops_connection() => Err(e),
                Err(e) => {
                    problems.push(e.to_string());
                    Ok(false)
                }
                Ok(()) => Ok(true),
            }
        };
        if retry.rate || old.as_ref().map(|o| o.report_rate_hz) != Some(s.report_rate_hz) {
            if let Some(ms) = s.report_rate_hz.and_then(|hz| u8::try_from(1000 / hz.max(1)).ok()) {
                refused.rate = !check(m.set_report_interval(ms))?;
            }
        }
        if retry.map || old.as_ref().map_or(true, |o| o.buttons != s.buttons || o.gshift_buttons != s.gshift_buttons) {
            if let Some(orig) = self.orig_map.clone() {
                let map = self.engine.button_map(&orig);
                refused.map = !check(m.set_spy_map(&map))?;
            }
        }
        for (zone, light) in s.lighting.iter().enumerate() {
            if !retry.zones.contains(&zone) && old.as_ref().and_then(|o| o.lighting.get(zone)) == Some(light) {
                continue;
            }
            if let Some(effects) = self.leds.get(zone) {
                if !check(m.set_zone_lighting(zone as u8, effects, light))? {
                    refused.zones.push(zone);
                }
            }
        }
        if let Some(dpi) = self.engine.current_dpi() {
            if self.applied_dpi != Some(dpi) && check(m.set_dpi(dpi))? {
                self.applied_dpi = Some(dpi);
            }
        }
        self.applied = Some(s);
        self.refused = refused;
        if !problems.is_empty() {
            self.last_error = Some(problems.join(" "));
            self.apply_problem = true;
            self.emit_status();
        } else if self.apply_problem && self.refused_nothing() {
            // Everything the mouse refused before has now gone through.
            self.last_error = None;
            self.apply_problem = false;
            self.emit_status();
        }
        Ok(())
    }

    fn refused_nothing(&self) -> bool {
        !self.refused.rate && !self.refused.map && self.refused.zones.is_empty()
            && self.engine.current_dpi().map_or(true, |d| self.applied_dpi == Some(d))
    }

    /// `apply` for after a page command: a lost connection only marks the mouse for
    /// re-arming (the edit itself is already saved in the app's file).
    pub fn apply_quietly<T: Transport>(&mut self, m: &mut Mouse<T>) {
        if !self.armed {
            return;
        }
        if let Err(e) = self.apply(m) {
            self.fail(&e);
            if e.drops_connection() {
                self.lost();
            }
        }
    }

    /// Records whether software mode is on in the app's file.
    pub fn save_enabled(&mut self, on: bool) -> Result<(), Error> {
        let mut store = self.store.clone();
        store.software_mode = on;
        store.save(&self.path)?;
        self.store = store;
        Ok(())
    }

    /// Gives the mouse back: stops macros, restores the button map, LEDs and onboard mode.
    pub fn disarm<T: Transport>(&mut self, m: &mut Mouse<T>) -> Result<(), Error> {
        self.release_everything();
        self.armed = false;
        let mut first: Option<Error> = None;
        let mut note = |r: Result<(), Error>| {
            if let Err(e) = r {
                first.get_or_insert(e);
            }
        };
        note(m.stop_spy());
        if let Some(orig) = self.orig_map.clone() {
            note(m.set_spy_map(&orig));
        }
        if !self.leds.is_empty() {
            note(m.led_software_control(false));
        }
        note(m.set_mode(true));
        m.hidpp.listening = false;
        self.emit_status();
        first.map_or(Ok(()), Err)
    }

    /// Stops macros and lets go of every key or button the app is holding down.
    pub fn release_everything(&mut self) {
        self.scrolling = None;
        self.repeating = None;
        self.runner.stop_all();
        let actions = self.engine.release_all();
        for a in actions {
            if let Action::Send(inputs) = a {
                self.runner.sink().send(&inputs);
            }
        }
    }

    /// True once this run has taken control of the mouse (it may still be diverted).
    pub fn ever_armed(&self) -> bool {
        self.orig_map.is_some()
    }

    /// The connection was lost.
    pub fn lost(&mut self) {
        self.gave_up = false;
        if self.armed {
            self.release_everything();
            self.armed = false;
            self.emit_status();
        }
    }

    /// Time until `tick` has timed work to do: a held button's next repeat or scroll, or
    /// the next host-mode check.
    pub fn until_next_timer(&self) -> Duration {
        let mut next = self.last_mode_check + MODE_CHECK;
        if let Some((.., at)) = self.scrolling {
            next = next.min(at);
        }
        if let Some((.., at)) = self.repeating {
            next = next.min(at);
        }
        next.saturating_duration_since(Instant::now())
    }

    /// Handles button events for up to `timeout_ms`, and checks the mouse is still in host
    /// mode now and then (it isn't after a replug or if G Hub took over).
    pub fn tick<T: Transport>(&mut self, m: &mut Mouse<T>, timeout_ms: i32) -> Result<(), Error> {
        let mut wait = timeout_ms;
        while let Some(r) = m.hidpp.next_event(wait)? {
            wait = 0;
            if let Some(held) = m.spy_event(&r) {
                self.on_buttons(m, held)?;
            }
        }
        if let Some((slot, clicks, next)) = self.scrolling {
            if Instant::now() >= next {
                self.runner.sink().send(&[Input::HWheel { clicks }]);
                self.scrolling = Some((slot, clicks, Instant::now() + SCROLL_EVERY));
            }
        }
        if let Some((slot, usage, next)) = self.repeating {
            if Instant::now() >= next {
                self.runner.sink().send(&[Input::Key { usage, down: true }]);
                self.repeating = Some((slot, usage, Instant::now() + KEY_EVERY));
            }
        }
        if self.last_mode_check.elapsed() >= MODE_CHECK {
            self.last_mode_check = Instant::now();
            if m.mode()? != Mode::Host {
                self.lost();
            }
        }
        Ok(())
    }

    pub fn on_buttons<T: Transport>(&mut self, m: &mut Mouse<T>, held: u16) -> Result<(), Error> {
        // Debug builds log every button event, for checking the bit → button order.
        #[cfg(debug_assertions)]
        eprintln!("buttons held {held:#06X}");
        // Every action runs even if one fails (a key-up skipped here would stay stuck,
        // since the engine already forgot the button); the first error is returned after.
        let mut first: Option<Error> = None;
        for action in self.engine.on_buttons(held) {
            #[cfg(debug_assertions)]
            eprintln!("  {action:?}");
            match action {
                Action::Send(inputs) => self.runner.sink().send(&inputs),
                Action::SetDpi(dpi) => match m.set_dpi(dpi) {
                    Ok(()) => {
                        self.applied_dpi = Some(dpi);
                        (self.emit)("dpi-changed", json!({ "dpi": dpi, "stage": self.engine.stage() }));
                    }
                    Err(e) => {
                        first.get_or_insert(e);
                    }
                },
                Action::StartMacro { slot, id, repeat } => {
                    if let Some(def) = self.engine.macro_def(id).cloned() {
                        self.runner.start(slot, &def, repeat);
                    }
                }
                Action::StopMacro { slot } => self.runner.stop(slot),
                Action::KeyRepeat { slot, usage } => {
                    self.repeating = Some((slot, usage, Instant::now() + KEY_DELAY));
                }
                Action::KeyRepeatStop { slot } => {
                    if matches!(self.repeating, Some((s, ..)) if s == slot) {
                        self.repeating = None;
                    }
                }
                Action::ScrollHold { slot, clicks } => {
                    self.runner.sink().send(&[Input::HWheel { clicks }]);
                    self.scrolling = Some((slot, clicks, Instant::now() + SCROLL_DELAY));
                }
                Action::ScrollStop { slot } => {
                    if matches!(self.scrolling, Some((s, ..)) if s == slot) {
                        self.scrolling = None;
                    }
                }
                Action::Profile(step) => {
                    let n = self.store.profile_count.max(1) as i32;
                    let at = (self.store.active as i32 - 1).clamp(0, n - 1);
                    let next = ((at + step as i32).rem_euclid(n) + 1) as u16;
                    if let Err(e) = self.set_active(next) {
                        self.fail(&e);
                    }
                    if let Err(e) = self.apply(m) {
                        first.get_or_insert(e);
                    }
                }
                Action::Pressed { slot } => (self.emit)("mouse-button-pressed", json!({ "slot": slot })),
            }
        }
        first.map_or(Ok(()), Err)
    }

    // ---- What the page's commands do in software mode ----

    fn image(&self, address: u16) -> Result<ProfileImage, Error> {
        self.images
            .get(&address)
            .copied()
            .ok_or_else(|| Error::Refused(format!("profile {address} isn't set up yet. Plug in the mouse first")))
    }

    pub fn read_profile(&self, address: u16) -> Result<ProfileImage, Error> {
        self.image(address)
    }

    /// Backs up every profile in use (the page's "Backup All"). Returns the files.
    pub fn backup_all(&self) -> Result<Vec<String>, Error> {
        if !self.seeded() {
            return Err(Error::Refused("there are no profiles yet. Plug in the mouse first".into()));
        }
        ADDRESSES[..self.store.profile_count.max(1) as usize]
            .iter()
            .map(|&a| backup::save(&self.backups, a, &self.image(a)?))
            .collect()
    }

    /// Like the onboard save: refused if the stored profile no longer matches `base`.
    pub fn save_profile(&mut self, address: u16, base: &Settings, wanted: &Settings) -> Result<WriteReport, Error> {
        self.write_settings(address, base, wanted, false)
    }

    /// `save_profile`; `restore_point` makes a restore point even if one was made recently.
    fn write_settings(
        &mut self,
        address: u16,
        base: &Settings,
        wanted: &Settings,
        restore_point: bool,
    ) -> Result<WriteReport, Error> {
        let current = self.image(address)?;
        if &current.settings() != base {
            return Err(Error::Refused(
                "the profile changed since it was loaded. Press Refresh and make your changes again".into(),
            ));
        }
        // Only buttons newly pointed at a macro are checked (as onboard), so a macro that
        // went missing doesn't block saving an unrelated change.
        let newly = |now: &[Binding], before: &[Binding]| -> Vec<Binding> {
            now.iter().enumerate().filter(|(i, b)| before.get(*i) != Some(*b)).map(|(_, b)| *b).collect()
        };
        let mut added = newly(&wanted.buttons, &base.buttons);
        added.extend(newly(&wanted.gshift_buttons, &base.gshift_buttons));
        for b in added {
            if let Binding::Macro { sector, .. } = b {
                if !self.store.macros.iter().any(|m| m.id == Some(sector)) {
                    return Err(Error::Refused(format!("there's no macro {sector}")));
                }
            }
        }
        let new = current.with_settings(wanted)?;
        let changed = new.diff(&current).len();
        let mut backup_file = None;
        if changed > 0 {
            let restore_point = restore_point
                || self.restore_points.get(&address).map_or(true, |t| t.elapsed() >= RESTORE_POINT_EVERY);
            if restore_point {
                backup_file = Some(backup::save(&self.backups, address, &current)?);
            }
            let mut images = self.images.clone();
            images.insert(address, new);
            self.commit(self.store.clone(), images)?;
            if restore_point {
                self.restore_points.insert(address, Instant::now());
            }
            if address == self.store.active {
                let (old, now) = (current.settings(), new.settings());
                let differs = |a: &[Binding], b: &[Binding], i: usize| a.get(i) != b.get(i);
                let changed_slots: Vec<usize> = (0..old.buttons.len().max(now.buttons.len()))
                    .chain(0..old.gshift_buttons.len().max(now.gshift_buttons.len()))
                    .filter(|&i| {
                        differs(&old.buttons, &now.buttons, i) || differs(&old.gshift_buttons, &now.gshift_buttons, i)
                    })
                    .collect();
                self.stop_slots(changed_slots);
                self.engine.set_settings(now, false);
            }
        }
        Ok(WriteReport {
            backup_file,
            bytes_changed: changed,
            reloaded: address == self.store.active,
            reload_failed: false,
            kept_macro_buttons: 0,
        })
    }

    /// Puts a profile backup file's settings into the app's profile `address`.
    pub fn restore_profile(&mut self, address: u16, image: &ProfileImage) -> Result<WriteReport, Error> {
        if !image.crc_ok() {
            return Err(Error::Refused("that backup fails its checksum".into()));
        }
        let current = self.image(address)?;
        let base = current.settings();
        let (settings, kept) = crate::profile::keep_macro_buttons(&base, &image.settings());
        // Always keep what's being replaced, so the restore itself can be undone.
        let mut report = self.write_settings(address, &base, &settings, true)?;
        report.kept_macro_buttons = kept;
        Ok(report)
    }

    pub fn set_active(&mut self, address: u16) -> Result<(), Error> {
        if !ADDRESSES[..self.store.profile_count as usize].contains(&address) {
            return Err(Error::Refused(format!("profile {address} is switched off")));
        }
        let s = self.image(address)?.settings();
        self.commit_store(|store| store.active = address)?;
        self.switched_to(address, s);
        Ok(())
    }

    /// After `address` became the active profile in the file: runs its settings.
    fn switched_to(&mut self, address: u16, s: Settings) {
        self.release_everything();
        self.engine.set_settings(s, true);
        (self.emit)("profile-changed", json!({ "address": address, "session": self.session }));
    }

    pub fn set_profile_count(&mut self, count: u8) -> Result<(), Error> {
        if !(1..=ADDRESSES.len() as u8).contains(&count) {
            return Err(Error::Invalid(format!("Use 1 to {} profiles", ADDRESSES.len())));
        }
        // Switching off the active profile moves to profile 1, in the same file write.
        let to_first = self.store.active > count as u16;
        let first = if to_first { Some(self.image(1)?.settings()) } else { None };
        self.commit_store(|store| {
            store.profile_count = count;
            if to_first {
                store.active = 1;
            }
        })?;
        if let Some(s) = first {
            self.switched_to(1, s);
        }
        Ok(())
    }

    /// `info` from the mouse, with the app's profiles in place of the onboard ones.
    pub fn overlay(&self, info: &mut MouseInfo) {
        if self.armed {
            info.mode = Mode::Software;
        }
        if self.seeded() {
            info.slots = ADDRESSES
                .iter()
                .map(|&address| Slot { address, enabled: address <= self.store.profile_count as u16, writable: true })
                .collect();
            info.current_profile = self.store.active;
        }
    }

    pub fn list_macros(&self) -> Vec<Macro> {
        self.store.macros.clone()
    }

    /// Writes a macro backup (the same file format as onboard ones) so Undo works.
    fn backup_macro(&self, id: u16) -> Result<Option<String>, Error> {
        match self.store.macros.iter().find(|m| m.id == Some(id)) {
            Some(old) => Ok(Some(backup::save_macro_sector(&self.backups, id, &macros::encode_sector(old)?)?)),
            None => Ok(None),
        }
    }

    pub fn save_macro(&mut self, m: &Macro) -> Result<Macro, Error> {
        // Same limits as onboard (name, length, keys released), so a later "Save to mouse" fits.
        let bytes = macros::encode_sector(m)?;
        let id = match m.id {
            Some(id) if self.store.macros.iter().any(|x| x.id == Some(id)) => id,
            Some(_) => return Err(Error::Refused("that macro no longer exists".into())),
            None => MACRO_IDS
                .clone()
                .find(|i| !self.store.macros.iter().any(|x| x.id == Some(*i)) && self.macro_user(*i).is_none())
                .ok_or_else(|| Error::Refused("there's no room for another macro".into()))?,
        };
        let saved = macros::decode_sector(id, &bytes).ok_or_else(|| Error::Invalid("The macro couldn't be stored".into()))?;
        if self.store.macros.iter().any(|x| x.id == Some(id) && *x == saved) {
            return Ok(saved);
        }
        self.backup_macro(id)?;
        let kept = saved.clone();
        self.commit_store(|store| {
            store.macros.retain(|x| x.id != Some(id));
            store.macros.push(kept);
            store.macros.sort_by_key(|x| x.id);
        })?;
        self.stop_slots(self.slots_running(id));
        self.engine.set_macros(&self.store.macros);
        Ok(saved)
    }

    fn macro_user(&self, id: u16) -> Option<(u16, usize, bool)> {
        for (&address, image) in &self.images {
            let s = image.settings();
            for (gshift, list) in [(false, &s.buttons), (true, &s.gshift_buttons)] {
                if let Some(i) = list.iter().position(|b| matches!(b, Binding::Macro { sector, .. } if *sector == id)) {
                    return Some((address, i, gshift));
                }
            }
        }
        None
    }

    pub fn delete_macro(&mut self, id: u16) -> Result<Option<String>, Error> {
        if let Some((profile, button, gshift)) = self.macro_user(id) {
            let which = if gshift { "G-Shift button" } else { "button" };
            return Err(Error::Refused(format!(
                "profile {profile}'s {which} {} still runs this macro. Change that button first",
                button + 1
            )));
        }
        let file = self.backup_macro(id)?;
        self.commit_store(|store| store.macros.retain(|x| x.id != Some(id)))?;
        self.engine.set_macros(&self.store.macros);
        Ok(file)
    }

    /// Restores a macro backup file (`bytes`: a whole sector, empty or one of this app's).
    pub fn restore_macro(&mut self, id: u16, bytes: &[u8]) -> Result<(), Error> {
        if !MACRO_IDS.contains(&id) {
            return Err(Error::Invalid("That macro number is out of range".into()));
        }
        if bytes.len() != PROFILE_LEN {
            return Err(Error::Invalid("That macro backup isn't 256 bytes".into()));
        }
        if macros::is_blank(bytes) {
            if self.store.macros.iter().any(|m| m.id == Some(id)) {
                self.delete_macro(id)?;
            }
            return Ok(());
        }
        let m = macros::decode_sector(id, bytes).ok_or_else(|| Error::Refused("that backup isn't a macro this app wrote".into()))?;
        self.backup_macro(id)?;
        self.commit_store(|store| {
            store.macros.retain(|x| x.id != Some(id));
            store.macros.push(m);
            store.macros.sort_by_key(|x| x.id);
        })?;
        self.stop_slots(self.slots_running(id));
        self.engine.set_macros(&self.store.macros);
        Ok(())
    }
}

impl Drop for Soft {
    fn drop(&mut self) {
        self.release_everything();
    }
}
