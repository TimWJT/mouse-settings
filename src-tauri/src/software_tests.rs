//! Software mode against the simulated mouse: nothing may ever be written to onboard memory.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::device::{Mode, Mouse};
use crate::engine::{Action, Engine, Input};
use crate::input::{play, InputSink};
use crate::macros::{tests::ctrl_c, Macro, MacroMode, Step};
use crate::mock::{MockMouse, ZONE_EFFECTS};
use crate::profile::{tests::sample, Binding, Lighting, Settings};
use crate::software::{Soft, Store};

#[derive(Default)]
struct Recorder(Mutex<Vec<Input>>);
impl InputSink for Recorder {
    fn send(&self, inputs: &[Input]) {
        self.0.lock().unwrap().extend_from_slice(inputs);
    }
}
impl Recorder {
    fn take(&self) -> Vec<Input> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

fn temp_dir() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "mouse-settings-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

struct Rig {
    m: Mouse<MockMouse>,
    soft: Soft,
    sink: Arc<Recorder>,
    events: Arc<Mutex<Vec<(String, serde_json::Value)>>>,
    dir: PathBuf,
}

fn rig() -> Rig {
    let dir = temp_dir();
    let sink = Arc::new(Recorder::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let soft = Soft::new(
        dir.join("software.json"),
        dir.join("backups"),
        Store::default(),
        sink.clone(),
        Arc::new(move |n: &str, v| ev.lock().unwrap().push((n.to_string(), v))),
    );
    let mut r = Rig { m: Mouse::new(MockMouse::new()), soft, sink, events, dir };
    r.soft.arm(&mut r.m).unwrap();
    r
}

impl Rig {
    fn sim(&mut self) -> &mut MockMouse {
        self.m.hidpp.transport_mut()
    }
    fn press(&mut self, held: u16) {
        self.sim().press(held);
        self.soft.tick(&mut self.m, 0).unwrap();
    }
    fn settings(&self) -> Settings {
        self.soft.read_profile(1).unwrap().settings()
    }
    fn edit(&mut self, f: impl FnOnce(&mut Settings)) {
        let base = self.settings();
        let mut s = base.clone();
        f(&mut s);
        self.soft.save_profile(1, &base, &s).unwrap();
        self.soft.apply_quietly(&mut self.m);
    }
}

#[test]
fn arming_takes_control_without_writing_onboard_memory() {
    let mut r = rig();
    let s = sample().settings();
    let sim = r.sim();
    assert_eq!(sim.mode, 2, "host mode");
    assert!(sim.spying);
    assert!(sim.led_software);
    assert_eq!(sim.interval, 2);
    assert_eq!(sim.dpi, s.dpi_stages[s.default_stage as usize]);
    // Left/right/middle/back/forward stay on the mouse; key, DPI and tilt-less specials go to the app.
    assert_eq!(&sim.spy_map[..5], &[1, 2, 3, 4, 5]);
    assert_eq!(&sim.spy_map[5..9], &[0, 0, 0, 0]);
    // Both zones fixed red, effect "fixed" (index 1), RAM only.
    let fixed = ZONE_EFFECTS.iter().position(|&e| e == 0x01).unwrap() as u8;
    assert_eq!(sim.zone_effects.len(), 2);
    for (zone, (z, index, params, persist)) in sim.zone_effects.iter().enumerate() {
        assert_eq!((*z as usize, *index, *persist), (zone, fixed, 0));
        assert_eq!(&params[..3], &[255, 0, 4]);
    }
    assert!(sim.writes_started.is_empty(), "never writes onboard memory");
    assert!(r.dir.join("software.json").exists());
}

#[test]
fn edits_apply_live_and_only_what_changed() {
    let mut r = rig();
    r.sim().zone_effects.clear();
    r.edit(|s| {
        s.dpi_stages[s.default_stage as usize] = 1600;
        s.report_rate_hz = Some(1000);
    });
    assert_eq!(r.sim().dpi, 1600);
    assert_eq!(r.sim().interval, 1);
    assert!(r.sim().zone_effects.is_empty(), "lighting unchanged, not resent");

    r.edit(|s| s.lighting[1] = Lighting::Breathing { color: [0, 0, 255], period_ms: 4000, brightness: 50 });
    let breathing = ZONE_EFFECTS.iter().position(|&e| e == 0x0A).unwrap() as u8;
    let (zone, index, params, persist) = r.sim().zone_effects.last().copied().unwrap();
    assert_eq!((zone, index, persist), (1, breathing, 0));
    assert_eq!(&params[..7], &[0, 0, 255, 0x0F, 0xA0, 0, 50]);

    r.edit(|s| s.buttons[0] = Binding::Key { modifiers: 1, key: 0x06 });
    assert_eq!(r.sim().spy_map[0], 0, "left click now handled by the app");
    assert!(r.sim().writes_started.is_empty());

    // Saved in the app's file: a fresh start reads it back.
    let store = Store::load(&r.dir.join("software.json")).unwrap();
    assert_eq!(store.profile_count, 1);
    let again = Soft::new(r.dir.join("software.json"), r.dir.join("b"), store, r.sink.clone(), Arc::new(|_: &str, _| {}));
    assert_eq!(again.read_profile(1).unwrap().settings().buttons[0], Binding::Key { modifiers: 1, key: 0x06 });
}

#[test]
fn stale_base_is_refused() {
    let mut r = rig();
    let base = r.settings();
    let mut s = base.clone();
    s.dpi_stages[0] = 400;
    r.soft.save_profile(1, &base, &s).unwrap();
    assert!(r.soft.save_profile(1, &base, &s).is_err());
}

#[test]
fn buttons_send_keys_and_change_dpi() {
    let mut r = rig();
    r.edit(|s| {
        s.buttons[5] = Binding::Key { modifiers: 1, key: 0x06 };
        s.buttons[6] = Binding::Special { action: 0x03 };
        s.buttons[7] = Binding::Special { action: 0x07 };
    });
    r.press(1 << 5);
    r.press(0);
    let k = |usage, down| Input::Key { usage, down };
    assert_eq!(r.sink.take(), vec![k(0xE0, true), k(0x06, true), k(0x06, false), k(0xE0, false)]);

    let s = r.settings();
    let start = s.default_stage as usize;
    r.press(1 << 6);
    r.press(0);
    assert_eq!(r.sim().dpi, s.dpi_stages[(start + 1).min(s.dpi_stages.len() - 1)]);

    r.press(1 << 7);
    assert_eq!(r.sim().dpi, s.dpi_stages[s.shift_stage as usize]);
    r.press(0);
    assert_eq!(r.sim().dpi, s.dpi_stages[(start + 1).min(s.dpi_stages.len() - 1)]);

    // Every press is reported for the page's button flash.
    let flashes = r.events.lock().unwrap().iter().filter(|(n, _)| n == "mouse-button-pressed").count();
    assert_eq!(flashes, 3);
    // Natively handled buttons send nothing from the app.
    r.press(1);
    r.press(0);
    assert!(r.sink.take().is_empty());
}

#[test]
fn profile_cycle_switches_and_applies() {
    let mut r = rig();
    r.soft.set_profile_count(2).unwrap();
    let base = r.soft.read_profile(2).unwrap().settings();
    let mut two = base.clone();
    two.dpi_stages = vec![3200];
    two.default_stage = 0;
    two.shift_stage = 0;
    r.soft.save_profile(2, &base, &two).unwrap();
    r.edit(|s| s.buttons[8] = Binding::Special { action: 0x0A });
    r.press(1 << 8);
    r.press(0);
    assert_eq!(r.soft.store.active, 2);
    assert_eq!(r.sim().dpi, 3200);
    assert!(r.events.lock().unwrap().iter().any(|(n, v)| n == "profile-changed" && v["address"] == 2));
}

#[test]
fn macros_are_local_and_deletion_is_guarded() {
    let mut r = rig();
    let saved = r.soft.save_macro(&ctrl_c()).unwrap();
    let id = saved.id.unwrap();
    assert!((6..=255).contains(&id));
    r.edit(|s| s.buttons[5] = Binding::Macro { sector: id, offset: 0x30 });
    assert!(r.soft.delete_macro(id).is_err(), "still bound");
    r.edit(|s| s.buttons[5] = Binding::Disabled);
    let backup = r.soft.delete_macro(id).unwrap().expect("a backup for Undo");
    assert!(r.soft.list_macros().is_empty());
    let (sector, bytes) = crate::backup::load_macro(&r.dir.join("backups"), &backup).unwrap();
    r.soft.restore_macro(sector, &bytes).unwrap();
    assert_eq!(r.soft.list_macros().len(), 1);
    assert!(r.sim().writes_started.is_empty());
    // Binding to a macro that doesn't exist is refused.
    let base = r.settings();
    let mut s = base.clone();
    s.buttons[5] = Binding::Macro { sector: 200, offset: 0x30 };
    assert!(r.soft.save_profile(1, &base, &s).is_err());
}

#[test]
fn disarming_gives_the_mouse_back() {
    let mut r = rig();
    r.soft.disarm(&mut r.m).unwrap();
    let sim = r.sim();
    assert_eq!(sim.mode, 1);
    assert!(!sim.spying);
    assert!(!sim.led_software);
    assert_eq!(sim.spy_map, (1..=11).collect::<Vec<u8>>());
    assert!(sim.writes_started.is_empty());
}

#[test]
fn info_shows_the_apps_profiles() {
    let mut r = rig();
    let mut info = r.m.info().unwrap();
    r.soft.overlay(&mut info);
    assert_eq!(info.mode, Mode::Software);
    assert_eq!(info.slots.len(), 5);
    assert_eq!(info.slots.iter().filter(|s| s.enabled).count(), 1);
}

#[test]
fn engine_hold_and_toggle_macros() {
    let mut e = Engine::default();
    let mut s = sample().settings();
    s.buttons[5] = Binding::Macro { sector: 6, offset: 0x30 };
    s.buttons[6] = Binding::Macro { sector: 7, offset: 0x30 };
    e.set_settings(s, true);
    let hold = Macro { id: Some(6), mode: MacroMode::Hold, ..ctrl_c() };
    let toggle = Macro { id: Some(7), mode: MacroMode::Toggle, ..ctrl_c() };
    e.set_macros(&[hold, toggle]);
    assert!(e.on_buttons(1 << 5).contains(&Action::StartMacro { slot: 5, id: 6, repeat: true }));
    assert!(e.on_buttons(0).contains(&Action::StopMacro { slot: 5 }));
    assert!(e.on_buttons(1 << 6).contains(&Action::StartMacro { slot: 6, id: 7, repeat: true }));
    assert!(!e.on_buttons(0).iter().any(|a| matches!(a, Action::StopMacro { .. })));
    assert!(e.on_buttons(1 << 6).contains(&Action::StopMacro { slot: 6 }));
}

#[test]
fn tilts_scroll_sideways_through_the_app_and_repeat_while_held() {
    let mut r = rig();
    r.edit(|s| {
        s.buttons[9] = Binding::Special { action: 0x02 };
        s.buttons[10] = Binding::Special { action: 0x01 };
    });
    assert_eq!(&r.sim().spy_map[9..], &[0, 0], "the mouse's own tilt (button 10/11) is ignored by Windows");
    r.press(1 << 10);
    assert_eq!(r.sink.take(), vec![Input::HWheel { clicks: -1 }]);
    std::thread::sleep(Duration::from_millis(450));
    r.soft.tick(&mut r.m, 0).unwrap();
    assert_eq!(r.sink.take(), vec![Input::HWheel { clicks: -1 }], "repeats while held");
    r.press(0);
    std::thread::sleep(Duration::from_millis(450));
    r.soft.tick(&mut r.m, 0).unwrap();
    assert!(r.sink.take().is_empty(), "stops on release");
    r.press(1 << 9);
    assert_eq!(r.sink.take(), vec![Input::HWheel { clicks: 1 }]);
}

#[test]
fn macro_playback_releases_what_it_holds_when_stopped() {
    let sink = Recorder::default();
    let stop = AtomicBool::new(false);
    play(&ctrl_c().steps, false, &stop, &sink);
    let all = sink.take();
    assert_eq!(all.first(), Some(&Input::Key { usage: 0xE0, down: true }));
    assert_eq!(all.last(), Some(&Input::Key { usage: 0xE0, down: false }));

    // Stopped during a delay while a key is down: the key is released.
    let steps = [Step::KeyDown { code: 0x04, modifiers: 0 }, Step::Delay { ms: 5000 }, Step::KeyUp { code: 0x04, modifiers: 0 }];
    let stop = Arc::new(AtomicBool::new(false));
    let sink = Arc::new(Recorder::default());
    let (s2, k2) = (stop.clone(), sink.clone());
    let t = std::thread::spawn(move || play(&steps, true, &s2, k2.as_ref()));
    std::thread::sleep(Duration::from_millis(50));
    stop.store(true, Ordering::SeqCst);
    t.join().unwrap();
    assert_eq!(sink.take(), vec![Input::Key { usage: 0x04, down: true }, Input::Key { usage: 0x04, down: false }]);
}

#[test]
fn every_keyboard_key_the_page_offers_maps_to_windows() {
    use crate::input::win_key;
    let usages = (0x04..=0x65).chain([0x67]).chain(0x68..=0x73).chain(0xE0..=0xE7);
    for u in usages {
        assert!(win_key(u).is_some(), "HID usage {u:#04X} has no Windows key");
    }
}

#[test]
fn profile_switch_keeps_held_buttons_held() {
    let mut r = rig();
    r.soft.set_profile_count(2).unwrap();
    r.edit(|s| s.buttons[8] = Binding::Special { action: 0x0A });
    r.press(1 << 8);
    assert_eq!(r.soft.store.active, 2);
    r.events.lock().unwrap().clear();
    // Another report while the profile button is still down: not a new press.
    r.press(1 << 8);
    assert!(!r.events.lock().unwrap().iter().any(|(n, _)| n == "mouse-button-pressed" || n == "profile-changed"));
    r.press(0);
    assert_eq!(r.soft.store.active, 2);
}

#[test]
fn editing_a_running_toggle_macro_stops_it() {
    let mut r = rig();
    let looping = Macro { id: None, mode: MacroMode::Toggle, ..ctrl_c() };
    let id = r.soft.save_macro(&looping).unwrap().id.unwrap();
    r.edit(|s| s.buttons[5] = Binding::Macro { sector: id, offset: 0x30 });
    r.press(1 << 5);
    r.press(0);
    std::thread::sleep(Duration::from_millis(30));
    assert!(!r.sink.take().is_empty(), "macro is running");
    // Rebinding the button stops the macro (and its keys are let go).
    r.edit(|s| s.buttons[5] = Binding::Disabled);
    r.sink.take();
    std::thread::sleep(Duration::from_millis(40));
    assert!(r.sink.take().is_empty(), "macro stopped");
}

#[test]
fn backup_all_saves_every_profile_in_use() {
    let mut r = rig();
    r.soft.set_profile_count(3).unwrap();
    let files = r.soft.backup_all().unwrap();
    assert_eq!(files.len(), 3);
    for (i, f) in files.iter().enumerate() {
        let (address, image) = crate::backup::load(&r.dir.join("backups"), f).unwrap();
        assert_eq!(address, i as u16 + 1);
        assert!(image.crc_ok());
    }
    assert!(r.sim().writes_started.is_empty());
}

#[test]
fn release_after_a_button_turns_native_still_lets_go() {
    let mut e = Engine::default();
    let mut s = sample().settings();
    s.buttons[5] = Binding::Key { modifiers: 0, key: 0x06 };
    e.set_settings(s.clone(), true);
    e.button_map(&(1..=11).collect::<Vec<u8>>());
    assert!(e.on_buttons(1 << 5).contains(&Action::Send(vec![Input::Key { usage: 0x06, down: true }])));
    // While held, an autosave rebinds the slot to a plain mouse button (handled by the mouse).
    s.buttons[5] = Binding::Mouse { button: 1 };
    e.set_settings(s, false);
    e.button_map(&(1..=11).collect::<Vec<u8>>());
    assert!(e.on_buttons(0).contains(&Action::Send(vec![Input::Key { usage: 0x06, down: false }])));
}

#[test]
fn a_map_left_cleared_by_a_crash_is_not_taken_as_the_original() {
    let dir = temp_dir();
    let mut m = Mouse::new(MockMouse::new());
    m.hidpp.transport_mut().spy_map = vec![1, 2, 3, 4, 5, 0, 0, 0, 0, 0, 0];
    let mut soft = Soft::new(
        dir.join("software.json"),
        dir.join("backups"),
        Store::default(),
        Arc::new(Recorder::default()),
        Arc::new(|_: &str, _| {}),
    );
    soft.arm(&mut m).unwrap();
    soft.disarm(&mut m).unwrap();
    assert_eq!(m.hidpp.transport_mut().spy_map, (1..=11).collect::<Vec<u8>>());
}

#[test]
fn an_unreadable_settings_file_is_kept_aside_not_overwritten() {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("software.json");
    std::fs::write(&path, b"{ not json").unwrap();
    let store = Store::load(&path).unwrap();
    assert_eq!(store.profile_count, 0);
    assert!(!path.exists());
    let kept: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("software.bad-"))
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"{ not json");
}

#[test]
fn held_key_bindings_repeat_and_stop_on_release() {
    let mut e = Engine::default();
    let mut s = crate::profile::tests::sample().settings();
    s.buttons[5] = Binding::Key { modifiers: 1, key: 0x2A }; // Ctrl+Backspace
    s.buttons[6] = Binding::Key { modifiers: 2, key: 0 }; // Shift alone: no repeat
    e.set_settings(s, true);
    assert!(e.on_buttons(1 << 5).contains(&Action::KeyRepeat { slot: 5, usage: 0x2A }));
    let up = e.on_buttons(0);
    assert_eq!(up[0], Action::KeyRepeatStop { slot: 5 }, "stop repeating before the key goes up");
    assert!(!e.on_buttons(1 << 6).iter().any(|a| matches!(a, Action::KeyRepeat { .. })));
}

#[test]
fn two_bindings_sharing_ctrl_keep_it_held_until_both_are_released() {
    let mut e = Engine::default();
    let mut s = sample().settings();
    s.buttons[5] = Binding::Key { modifiers: 1, key: 0x06 }; // Ctrl+C
    s.buttons[6] = Binding::Key { modifiers: 1, key: 0x19 }; // Ctrl+V
    e.set_settings(s, true);
    let ctrl = |down| Input::Key { usage: 0xE0, down };
    let sent = |acts: Vec<Action>| -> Vec<Input> {
        acts.into_iter().filter_map(|a| if let Action::Send(i) = a { Some(i) } else { None }).flatten().collect()
    };
    assert!(sent(e.on_buttons(1 << 5)).contains(&ctrl(true)));
    assert!(!sent(e.on_buttons(1 << 5 | 1 << 6)).contains(&ctrl(true)), "already down");
    assert!(!sent(e.on_buttons(1 << 5)).contains(&ctrl(false)), "G7 still holds Ctrl");
    assert!(sent(e.on_buttons(0)).contains(&ctrl(false)), "last one lets go");
}

#[test]
fn a_settings_file_that_cant_be_read_is_an_error_not_defaults() {
    // A folder where the file should be: reading fails with something other than "not found".
    let dir = temp_dir();
    let path = dir.join("software.json");
    std::fs::create_dir_all(&path).unwrap();
    assert!(Store::load(&path).is_err());
    assert!(path.exists(), "left alone");
    assert!(Store::load(&dir.join("missing.json")).unwrap().software_mode, "no file yet: defaults");
}

/// Real Windows typing through the app's macro runner. Types into whatever window has focus,
/// so it only runs on request with an empty Notepad in front:
/// `cargo test real_macros_type_and_let_go -- --ignored`. Expected text: `hi` then `xxx…`.
#[cfg(windows)]
#[test]
#[ignore]
fn real_macros_type_and_let_go() {
    use crate::input::{platform_sink, Runner};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let key = |code| [Step::KeyDown { code, modifiers: 0 }, Step::Delay { ms: 20 }, Step::KeyUp { code, modifiers: 0 }];
    let mk = |mode, steps: Vec<Step>| Macro { id: Some(6), name: "t".into(), mode, steps, offset: 0x30 };
    let mut runner = Runner::new(platform_sink());

    // No Repeat: types "hi" once.
    let once = mk(MacroMode::Once, [key(0x0B), key(0x0C)].concat());
    runner.start(5, &once, false);
    std::thread::sleep(Duration::from_millis(400));

    // While Holding / Toggle: repeats "x" until stopped.
    let mut steps = key(0x1B).to_vec();
    steps.push(Step::Delay { ms: 60 });
    runner.start(6, &mk(MacroMode::Hold, steps), true);
    std::thread::sleep(Duration::from_millis(400));
    runner.stop(6);

    // Stopped mid-hold: Shift must be let go.
    let held = vec![Step::KeyDown { code: 0xE1, modifiers: 0 }, Step::Delay { ms: 5000 }];
    runner.start(7, &mk(MacroMode::Hold, held), true);
    std::thread::sleep(Duration::from_millis(200));
    // SAFETY: plain Win32 query.
    let shift_while = unsafe { GetAsyncKeyState(0x10) } as u16 & 0x8000 != 0;
    runner.stop_all();
    std::thread::sleep(Duration::from_millis(100));
    let shift_after = unsafe { GetAsyncKeyState(0x10) } as u16 & 0x8000 != 0;
    assert!(shift_while, "Shift was held by the macro");
    assert!(!shift_after, "Shift was let go when the macro stopped");
    for vk in [0x10u16, 0x11, 0x12, 0x48, 0x49, 0x58] {
        assert_eq!(unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000, 0, "key {vk:#x} stuck");
    }
}

/// The real G502 (close the app first): the five checks that used to need hands. Each
/// "press" is the exact button-spy report the mouse sends (bit n = button slot n, as seen
/// from real presses on 2026-12-08), fed through software mode's real button logic, and
/// the result is read back from the mouse itself. Uses a temporary settings file seeded
/// from the mouse's own profiles, and gives the mouse back at the end.
/// `cargo test real_hand_checks -- --ignored --nocapture --test-threads=1`
#[test]
#[ignore]
fn real_hand_checks() {
    use crate::live::{FEATURE_DPI, FEATURE_SPY};
    use std::time::Instant;

    type Real = Mouse<Box<dyn crate::hidpp::Transport>>;
    let dir = temp_dir();
    let sink = Arc::new(Recorder::default());
    let events = Arc::new(Mutex::new(Vec::<(String, serde_json::Value)>::new()));
    let ev = events.clone();
    let mut soft = Soft::new(
        dir.join("software.json"),
        dir.join("backups"),
        Store::default(),
        sink.clone(),
        Arc::new(move |n: &str, v| ev.lock().unwrap().push((n.to_string(), v))),
    );
    let mut m: Real = Mouse::new(crate::hidpp::transport::open_g502().expect("the G502 is plugged in"));
    m.hidpp.drain().unwrap();
    soft.arm(&mut m).expect("software mode takes control");
    let spy = m.hidpp.cached_index(FEATURE_SPY).unwrap();

    let press = |soft: &mut Soft, m: &mut Real, held: u16| -> f64 {
        let mut r = [0u8; 20];
        r[0] = 0x11;
        r[1] = 0xFF;
        r[2] = spy;
        r[4..6].copy_from_slice(&held.to_be_bytes());
        m.hidpp.push_event(r);
        let t = Instant::now();
        soft.tick(m, 0).unwrap();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let mouse_dpi = |m: &mut Real| {
        let r = m.hidpp.call(FEATURE_DPI, 2, &[0]).unwrap();
        u16::from_be_bytes([r[1], r[2]])
    };
    let settings = |soft: &Soft| soft.read_profile(soft.store.active).unwrap().settings();
    let edit = |soft: &mut Soft, m: &mut Real, f: &dyn Fn(&mut Settings)| {
        let base = settings(soft);
        let mut s = base.clone();
        f(&mut s);
        soft.save_profile(soft.store.active, &base, &s).unwrap();
        soft.apply_quietly(m);
        assert_eq!(soft.last_error.as_deref(), None, "the mouse accepted the change");
    };
    // The slot your own profile gives `action`, or a spare slot bound to it for the test.
    let slot_for = |soft: &mut Soft, m: &mut Real, action: u8, spare: usize| -> usize {
        let s = settings(soft);
        if let Some(i) = s.buttons.iter().position(|b| *b == Binding::Special { action }) {
            return i;
        }
        edit(soft, m, &|s| s.buttons[spare] = Binding::Special { action });
        spare
    };
    let flashes = |events: &Mutex<Vec<(String, serde_json::Value)>>| {
        events.lock().unwrap().iter().filter(|(n, _)| n == "mouse-button-pressed").count()
    };

    // 1. DPI up / down / Sniper (DPI Shift).
    let s = settings(&soft);
    let stages = s.dpi_stages.clone();
    let up = slot_for(&mut soft, &mut m, crate::engine::special::DPI_UP, 6);
    let down = slot_for(&mut soft, &mut m, crate::engine::special::DPI_DOWN, 7);
    let shift = slot_for(&mut soft, &mut m, crate::engine::special::DPI_SHIFT, 5);
    let start = mouse_dpi(&mut m);
    let lat = press(&mut soft, &mut m, 1 << down);
    press(&mut soft, &mut m, 0);
    let lowest = mouse_dpi(&mut m);
    for _ in 0..stages.len() {
        press(&mut soft, &mut m, 1 << down);
        press(&mut soft, &mut m, 0);
    }
    assert_eq!(mouse_dpi(&mut m), stages[0], "DPI down reaches the lowest stage");
    press(&mut soft, &mut m, 1 << up);
    press(&mut soft, &mut m, 0);
    let after_up = mouse_dpi(&mut m);
    if stages.len() > 1 {
        assert_eq!(after_up, stages[1], "DPI up goes one stage up");
    }
    press(&mut soft, &mut m, 1 << shift);
    let held = mouse_dpi(&mut m);
    press(&mut soft, &mut m, 0);
    let released = mouse_dpi(&mut m);
    assert_eq!(held, stages[s.shift_stage as usize], "Sniper held: the shift DPI");
    assert_eq!(released, after_up, "Sniper let go: back to where it was");
    eprintln!(
        "1. DPI: start {start}, down {lowest}, lowest {}, up {after_up}, sniper held {held}, let go {released} \
         (slots up {up} down {down} sniper {shift}; one press handled in {lat:.2} ms)",
        stages[0]
    );

    // 2. A G8-style macro in each mode (slot 7 = G8 on the G502's map).
    let typed = |soft: &mut Soft, m: &mut Real, mode: MacroMode| {
        let mut mac = ctrl_c();
        mac.mode = mode;
        mac.name = format!("{mode:?}");
        let id = soft.save_macro(&mac).unwrap().id.unwrap();
        edit(soft, m, &|s| s.buttons[7] = Binding::Macro { sector: id, offset: 0x30 });
        sink.take();
        press(soft, m, 1 << 7);
        std::thread::sleep(Duration::from_millis(250));
        press(soft, m, 0);
        std::thread::sleep(Duration::from_millis(250));
        let during_release = sink.take().len();
        if mode == MacroMode::Toggle {
            press(soft, m, 1 << 7);
            press(soft, m, 0);
            std::thread::sleep(Duration::from_millis(150));
        }
        let all = during_release + sink.take().len();
        std::thread::sleep(Duration::from_millis(200));
        let after = sink.take().len();
        edit(soft, m, &|s| s.buttons[7] = Binding::Disabled);
        soft.delete_macro(id).unwrap();
        (all, after)
    };
    let (once, once_after) = typed(&mut soft, &mut m, MacroMode::Once);
    let (hold, hold_after) = typed(&mut soft, &mut m, MacroMode::Hold);
    let (toggle, toggle_after) = typed(&mut soft, &mut m, MacroMode::Toggle);
    assert_eq!(once, 4, "No Repeat: Ctrl+C typed once (4 key events)");
    assert!(hold > 4 && hold % 4 == 0, "While Holding: repeated while held, {hold} events");
    assert!(toggle > hold, "Toggle: kept going after release until pressed again");
    assert_eq!((once_after, hold_after, toggle_after), (0, 0, 0), "every macro stopped");
    eprintln!("2. Macros on G8: No Repeat {once} key events, While Holding {hold}, Toggle {toggle}; all stopped");

    // 3. Lighting: the mouse takes a new colour on both zones (it can't report colours back).
    let old_light = settings(&soft).lighting.clone();
    edit(&mut soft, &mut m, &|s| {
        for l in s.lighting.iter_mut() {
            *l = Lighting::Fixed { color: [0, 120, 255] };
        }
    });
    std::thread::sleep(Duration::from_millis(300));
    edit(&mut soft, &mut m, &|s| s.lighting = old_light.clone());
    eprintln!("3. Lighting: both zones accepted blue and then your own colours (how it looks still needs eyes)");

    // 4. G9 profile button.
    let g9 = slot_for(&mut soft, &mut m, crate::engine::special::PROFILE_CYCLE, 8);
    let first = soft.store.active;
    let count = soft.store.profile_count;
    press(&mut soft, &mut m, 1 << g9);
    press(&mut soft, &mut m, 0);
    let second = soft.store.active;
    let want = settings(&soft);
    let dpi_now = mouse_dpi(&mut m);
    if count > 1 {
        assert_ne!(first, second, "G9 moved to the next profile");
    }
    assert_eq!(dpi_now, want.dpi_stages[want.default_stage as usize], "the new profile's DPI is on the mouse");
    for _ in 1..count {
        press(&mut soft, &mut m, 1 << g9);
        press(&mut soft, &mut m, 0);
    }
    assert_eq!(soft.store.active, first, "cycling round comes back to the first profile");
    eprintln!("4. G9 (slot {g9}): profile {first} -> {second} (mouse at {dpi_now} DPI) -> back to {first} after {count} presses");

    // 5. Button flash: every press told the page.
    let n = flashes(&events);
    assert!(n >= 10, "the page heard every press ({n})");
    eprintln!("5. Button flash: the page was sent {n} button-pressed events");

    soft.disarm(&mut m).unwrap();
    assert_eq!(m.mode().unwrap(), Mode::Onboard, "mouse handed back");
    eprintln!("Mouse handed back to its onboard profiles.");
}

#[test]
fn a_settings_file_that_cant_be_written_leaves_the_app_as_it_was() {
    let mut r = rig();
    let base = r.settings();
    let mut wanted = base.clone();
    wanted.dpi_stages[0] = 400;
    // A folder where the temporary file goes makes the write fail.
    let tmp = r.dir.join("software.json.tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    assert!(r.soft.save_profile(1, &base, &wanted).is_err());
    assert_eq!(r.settings(), base, "memory still matches the file");
    assert!(r.soft.set_profile_count(3).is_err());
    assert_eq!(r.soft.store.profile_count, 1);
    let m = Macro { id: None, ..ctrl_c() };
    assert!(r.soft.save_macro(&m).is_err());
    assert!(r.soft.list_macros().is_empty());

    // Once the file can be written again, the same edit against the same base goes through.
    std::fs::remove_dir_all(&tmp).unwrap();
    r.soft.save_profile(1, &base, &wanted).unwrap();
    assert_eq!(r.settings(), wanted);
    let store = Store::load(&r.dir.join("software.json")).unwrap();
    let again = Soft::new(r.dir.join("software.json"), r.dir.join("b"), store, r.sink.clone(), Arc::new(|_: &str, _| {}));
    assert_eq!(again.read_profile(1).unwrap().settings(), wanted);
}

#[test]
fn a_live_setting_the_mouse_refused_is_sent_again_next_time() {
    let mut r = rig();
    let breathing = Lighting::Breathing { color: [0, 0, 255], period_ms: 4000, brightness: 50 };
    let before = r.sim().dpi;
    r.sim().refuse_dpi_once = true;
    r.sim().refuse_zone_once = Some(1);
    r.sim().zone_effects.clear();
    r.edit(|s| {
        s.dpi_stages[s.default_stage as usize] = 1600;
        s.lighting[0] = breathing.clone();
        s.lighting[1] = breathing.clone();
    });
    assert_eq!(r.sim().dpi, before, "refused");
    assert_eq!(r.sim().zone_effects.iter().map(|z| z.0).collect::<Vec<_>>(), vec![0], "zone 1 refused");

    // An unrelated edit later: the refused DPI and zone go again, zone 0 isn't resent.
    r.sim().zone_effects.clear();
    r.edit(|s| s.report_rate_hz = Some(1000));
    assert_eq!(r.sim().dpi, 1600);
    assert_eq!(r.sim().zone_effects.iter().map(|z| z.0).collect::<Vec<_>>(), vec![1]);
    assert_eq!(r.soft.last_error, None, "the old refusal is cleared once it went through");
}

#[test]
fn a_settings_file_with_an_unreadable_profile_is_repaired_and_kept_aside() {
    let r = rig();
    let path = r.dir.join("software.json");
    let mut store = Store::load(&path).unwrap();
    store.profiles.insert(2, "zz".into());
    store.profile_count = 9;
    store.save(&path).unwrap();

    let mut soft = Soft::new(path.clone(), r.dir.join("b"), Store::load(&path).unwrap(), r.sink.clone(), Arc::new(|_: &str, _| {}));
    for a in 1..=5 {
        assert!(soft.read_profile(a).is_ok(), "profile {a} present");
    }
    assert_eq!(soft.store.profile_count, 5);
    let mut m = Mouse::new(MockMouse::new());
    soft.arm(&mut m).unwrap();
    let note = soft.last_error.clone().unwrap();
    assert!(note.contains("Profile 2"), "{note}");
    let kept = std::fs::read_dir(&r.dir).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().contains(".bad-"));
    assert!(kept, "the damaged file was copied aside");
}

#[test]
fn a_missing_macro_only_blocks_buttons_newly_set_to_it() {
    let mut r = rig();
    // A button already bound to macro 9, which isn't in the app's list (say, it failed to import).
    let path = r.dir.join("software.json");
    let mut s = r.settings();
    s.buttons[5] = Binding::Macro { sector: 9, offset: crate::macros::CODE_AT };
    let mut store = Store::load(&path).unwrap();
    let image = r.soft.read_profile(1).unwrap().with_settings(&s).unwrap();
    store.profiles.insert(1, image.bytes().iter().map(|b| format!("{b:02x}")).collect());
    store.save(&path).unwrap();
    r.soft = Soft::new(path.clone(), r.dir.join("b"), Store::load(&path).unwrap(), r.sink.clone(), Arc::new(|_: &str, _| {}));

    r.edit(|s| s.dpi_stages[0] = 400); // unrelated: saves
    let base = r.settings();
    let mut bad = base.clone();
    bad.buttons[6] = Binding::Macro { sector: 9, offset: crate::macros::CODE_AT };
    assert!(r.soft.save_profile(1, &base, &bad).is_err(), "a new binding to it is still refused");
}

#[test]
fn restoring_always_keeps_what_it_replaces() {
    let mut r = rig();
    r.edit(|s| s.dpi_stages[0] = 400); // makes a restore point (the 5-minute timer starts)
    let backups = r.dir.join("backups");
    let before = std::fs::read_dir(&backups).unwrap().count();
    let image = r.soft.read_profile(1).unwrap();
    let mut s = image.settings();
    s.dpi_stages[0] = 800;
    r.soft.restore_profile(1, &image.with_settings(&s).unwrap()).unwrap();
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), before + 1, "restore made its own restore point");
}

#[test]
fn a_settings_file_with_a_bad_checksum_or_nothing_readable_is_kept_aside() {
    let r = rig();
    let path = r.dir.join("software.json");
    let good = Store::load(&path).unwrap();
    let aside = || std::fs::read_dir(&r.dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains(".bad-")).count();

    // Right length, wrong checksum: treated as damaged, not loaded.
    let mut store = good.clone();
    let mut hex = store.profiles[&3].clone();
    hex.replace_range(20..22, if &hex[20..22] == "00" { "01" } else { "00" });
    store.profiles.insert(3, hex);
    store.save(&path).unwrap();
    let fixed = Store::load(&path).unwrap();
    assert_eq!(fixed.profiles[&3], fixed.profiles[&1]);
    assert!(fixed.load_note.unwrap().contains("Profile 3"));
    assert_eq!(aside(), 1);

    // Nothing readable: not saved over as a fresh start without keeping the original.
    let mut store = good.clone();
    for hex in store.profiles.values_mut() {
        *hex = "zz".into();
    }
    store.save(&path).unwrap();
    let fixed = Store::load(&path).unwrap();
    assert!(fixed.profiles.is_empty() && fixed.profile_count == 0, "copied from the mouse again");
    assert!(fixed.load_note.unwrap().contains("None of the profiles"));
    assert_eq!(aside(), 2);
}

#[test]
fn restoring_leaves_buttons_it_would_point_at_a_macro() {
    let mut r = rig();
    let image = r.soft.read_profile(1).unwrap();
    let mut s = image.settings();
    let before = s.buttons[5];
    s.buttons[5] = Binding::Macro { sector: 9, offset: crate::macros::CODE_AT };
    s.dpi_stages[0] = 400;
    let report = r.soft.restore_profile(1, &image.with_settings(&s).unwrap()).unwrap();
    assert_eq!(report.kept_macro_buttons, 1);
    assert_eq!(r.settings().buttons[5], before);
    assert_eq!(r.settings().dpi_stages[0], 400);
}

#[test]
fn updater_does_not_launch_after_a_disconnect_or_timeout() {
    use crate::{error::Error, hidpp::Transport, worker::Worker};
    fn missing() -> Result<Box<dyn Transport>, Error> {
        Err(Error::NotFound("disconnected".into()))
    }
    let worker = Worker::spawn(missing, Some(rig().soft), None, None);
    let started = Arc::new(AtomicBool::new(false));
    let flag = started.clone();
    let err = worker.install_after_handback(Duration::from_secs(2), move || {
        flag.store(true, Ordering::SeqCst);
        Ok(())
    }).unwrap_err();
    assert!(err.contains("disconnected"), "{err}");
    assert!(!started.load(Ordering::SeqCst));
    let wait = Duration::from_secs(2);
    worker.session_blocking(wait, |s| s.stop_software()).unwrap().unwrap();
    assert!(worker.install_after_handback(wait, || Ok(())).is_err(), "still disconnected after switching off");

    let worker = Worker::spawn(missing, None, None, None);
    let (tx, rx) = std::sync::mpsc::channel();
    worker.session_blocking(Duration::ZERO, move |_| rx.recv().unwrap());
    let flag = started.clone();
    assert!(worker.install_after_handback(Duration::from_millis(10), move || {
        flag.store(true, Ordering::SeqCst);
        Ok(())
    }).is_err());
    tx.send(()).unwrap();
    worker.session_blocking(Duration::from_secs(2), |_| ()).unwrap();
    assert!(!started.load(Ordering::SeqCst));
}

#[test]
fn failed_installer_keeps_the_same_software_session() {
    use crate::{error::Error, hidpp::Transport, worker::Worker};
    fn open() -> Result<Box<dyn Transport>, Error> { Ok(Box::new(MockMouse::new())) }
    let soft = rig().soft;
    let token = soft.session;
    let worker = Worker::spawn(open, Some(soft), None, None);
    let wait = Duration::from_secs(2);
    assert_eq!(worker.install_after_handback(wait, || Err("launch failed".into())).unwrap_err(), "launch failed");
    assert_eq!(worker.session_blocking(wait, |s| s.token()), Some(token));
}

#[test]
fn empty_profiles_with_an_active_count_are_damaged_not_a_fresh_install() {
    let r = rig();
    let path = r.dir.join("software.json");
    let mut store = Store::load(&path).unwrap();
    store.profiles.clear();
    store.save(&path).unwrap();
    let repaired = Store::load(&path).unwrap();
    assert_eq!(repaired.profile_count, 0);
    assert!(repaired.load_note.is_some());
}

#[test]
fn duplicate_macro_ids_cannot_reach_the_engine() {
    let mut r = rig();
    let path = r.dir.join("software.json");
    let m = r.soft.save_macro(&Macro { id: None, ..ctrl_c() }).unwrap();
    let mut store = Store::load(&path).unwrap();
    store.macros.push(m);
    store.save(&path).unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(Store::load(&path).is_err());
    assert_eq!(std::fs::read(path).unwrap(), before);
}
