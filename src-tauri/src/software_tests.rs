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
