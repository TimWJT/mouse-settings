//! Sends keys and clicks to the computer, and runs macros in software.
//!
//! Windows uses `SendInput`: keyboard keys as scan codes (what games read), media keys and
//! a few odd keys as virtual-key codes. Limits: input can't reach programs running as
//! administrator unless this app does too, and some anti-cheat games ignore it. Other
//! systems get a sink that does nothing (software mode is Windows-only for now).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::engine::{modifier_usages, Input};
use crate::macros::{Macro, Step};

pub trait InputSink: Send + Sync {
    fn send(&self, inputs: &[Input]);
}

/// Does nothing (non-Windows builds).
#[cfg_attr(windows, allow(dead_code))]
pub struct NoInput;
impl InputSink for NoInput {
    fn send(&self, _: &[Input]) {}
}

/// How Windows is told about one keyboard HID usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinKey {
    /// Set-1 scan code; `true` = extended (E0 prefix).
    Scan(u16, bool),
    /// Virtual-key code.
    Vk(u16),
}

/// HID keyboard usage (page 0x07) → Windows key.
pub fn win_key(usage: u8) -> Option<WinKey> {
    use WinKey::*;
    const LETTERS: [u16; 26] = [
        0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10,
        0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
    ];
    Some(match usage {
        0x04..=0x1D => Scan(LETTERS[(usage - 0x04) as usize], false),
        0x1E..=0x26 => Scan((usage - 0x1E + 0x02) as u16, false), // 1..9
        0x27 => Scan(0x0B, false),                                // 0
        0x28 => Scan(0x1C, false),                                // Enter
        0x29 => Scan(0x01, false),                                // Esc
        0x2A => Scan(0x0E, false),                                // Backspace
        0x2B => Scan(0x0F, false),                                // Tab
        0x2C => Scan(0x39, false),                                // Space
        0x2D => Scan(0x0C, false),
        0x2E => Scan(0x0D, false),
        0x2F => Scan(0x1A, false),
        0x30 => Scan(0x1B, false),
        0x31 | 0x32 => Scan(0x2B, false),
        0x33 => Scan(0x27, false),
        0x34 => Scan(0x28, false),
        0x35 => Scan(0x29, false),
        0x36 => Scan(0x33, false),
        0x37 => Scan(0x34, false),
        0x38 => Scan(0x35, false),
        0x39 => Scan(0x3A, false),                                // Caps Lock
        0x3A..=0x43 => Scan((usage - 0x3A + 0x3B) as u16, false), // F1..F10
        0x44 => Scan(0x57, false),                                // F11
        0x45 => Scan(0x58, false),                                // F12
        0x46 => Vk(0x2C),                                         // Print Screen
        0x47 => Scan(0x46, false),                                // Scroll Lock
        0x48 => Vk(0x13),                                         // Pause
        0x49 => Scan(0x52, true),                                 // Insert
        0x4A => Scan(0x47, true),                                 // Home
        0x4B => Scan(0x49, true),                                 // Page Up
        0x4C => Scan(0x53, true),                                 // Delete
        0x4D => Scan(0x4F, true),                                 // End
        0x4E => Scan(0x51, true),                                 // Page Down
        0x4F => Scan(0x4D, true),                                 // Right
        0x50 => Scan(0x4B, true),                                 // Left
        0x51 => Scan(0x50, true),                                 // Down
        0x52 => Scan(0x48, true),                                 // Up
        0x53 => Vk(0x90),                                         // Num Lock
        0x54 => Scan(0x35, true),                                 // Num /
        0x55 => Scan(0x37, false),                                // Num *
        0x56 => Scan(0x4A, false),                                // Num -
        0x57 => Scan(0x4E, false),                                // Num +
        0x58 => Scan(0x1C, true),                                 // Num Enter
        0x59 => Scan(0x4F, false),                                // Num 1
        0x5A => Scan(0x50, false),
        0x5B => Scan(0x51, false),
        0x5C => Scan(0x4B, false),
        0x5D => Scan(0x4C, false),
        0x5E => Scan(0x4D, false),
        0x5F => Scan(0x47, false),
        0x60 => Scan(0x48, false),
        0x61 => Scan(0x49, false),                                // Num 9
        0x62 => Scan(0x52, false),                                // Num 0
        0x63 => Scan(0x53, false),                                // Num .
        0x64 => Scan(0x56, false),                                // ISO \
        0x65 => Scan(0x5D, true),                                 // Menu / App
        0x67 => Scan(0x59, false),                                // Num =
        0x68..=0x73 => Vk(0x7C + (usage - 0x68) as u16),          // F13..F24
        0xE0 => Scan(0x1D, false),                                // L-Ctrl
        0xE1 => Scan(0x2A, false),                                // L-Shift
        0xE2 => Scan(0x38, false),                                // L-Alt
        0xE3 => Scan(0x5B, true),                                 // L-Win
        0xE4 => Scan(0x1D, true),                                 // R-Ctrl
        0xE5 => Scan(0x36, false),                                // R-Shift
        0xE6 => Scan(0x38, true),                                 // R-Alt
        0xE7 => Scan(0x5C, true),                                 // R-Win
        _ => return None,
    })
}

/// Consumer usage (page 0x0C) → virtual-key code.
pub fn media_vk(usage: u16) -> Option<u16> {
    Some(match usage {
        0xCD => 0xB3,  // play/pause
        0xB7 => 0xB2,  // stop
        0xB5 => 0xB0,  // next track
        0xB6 => 0xB1,  // previous track
        0xE9 => 0xAF,  // volume up
        0xEA => 0xAE,  // volume down
        0xE2 => 0xAD,  // mute
        0x18A => 0xB4, // mail
        0x223 => 0xAC, // browser home
        0x224 => 0xA6, // browser back
        0x225 => 0xA7, // browser forward
        0x221 => 0xAA, // browser search
        0x192 => 0xB7, // calculator (launch app 2)
        _ => return None,
    })
}

#[cfg(windows)]
pub struct WinInput;

#[cfg(windows)]
impl InputSink for WinInput {
    fn send(&self, inputs: &[Input]) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

        fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
            }
        }
        fn mouse(flags: u32, data: i32) -> INPUT {
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 },
                },
            }
        }

        // XBUTTON1 / XBUTTON2 (winuser.h), the mouseData of an X-button event.
        const XBUTTON1: i32 = 0x0001;
        const XBUTTON2: i32 = 0x0002;
        let mut out: Vec<INPUT> = Vec::with_capacity(inputs.len());
        for i in inputs {
            match *i {
                Input::Key { usage, down } => {
                    let up = if down { 0 } else { KEYEVENTF_KEYUP };
                    match win_key(usage) {
                        Some(WinKey::Scan(scan, ext)) => {
                            let ext = if ext { KEYEVENTF_EXTENDEDKEY } else { 0 };
                            out.push(key(0, scan, KEYEVENTF_SCANCODE | ext | up));
                        }
                        Some(WinKey::Vk(vk)) => out.push(key(vk, 0, up)),
                        None => {}
                    }
                }
                Input::Media { usage, down } => {
                    if let Some(vk) = media_vk(usage) {
                        out.push(key(vk, 0, KEYEVENTF_EXTENDEDKEY | if down { 0 } else { KEYEVENTF_KEYUP }));
                    }
                }
                Input::Button { button, down } => {
                    let (flags, data) = match (button, down) {
                        (1, true) => (MOUSEEVENTF_LEFTDOWN, 0),
                        (1, false) => (MOUSEEVENTF_LEFTUP, 0),
                        (2, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                        (2, false) => (MOUSEEVENTF_RIGHTUP, 0),
                        (3, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                        (3, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                        (4, true) => (MOUSEEVENTF_XDOWN, XBUTTON1),
                        (4, false) => (MOUSEEVENTF_XUP, XBUTTON1),
                        (5, true) => (MOUSEEVENTF_XDOWN, XBUTTON2),
                        (5, false) => (MOUSEEVENTF_XUP, XBUTTON2),
                        _ => continue,
                    };
                    out.push(mouse(flags, data));
                }
                Input::HWheel { clicks } => out.push(mouse(MOUSEEVENTF_HWHEEL, clicks * 120)),
            }
        }
        if !out.is_empty() {
            // SAFETY: `out` is a valid slice of initialised INPUT structs of the size given.
            unsafe { SendInput(out.len() as u32, out.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
        }
    }
}

/// The input sink for this platform.
pub fn platform_sink() -> Arc<dyn InputSink> {
    #[cfg(windows)]
    return Arc::new(WinInput);
    #[cfg(not(windows))]
    return Arc::new(NoInput);
}

/// Shortest time one pass of a repeating macro may take, so a macro without delays can't
/// flood the computer with input.
const MIN_PASS: Duration = Duration::from_millis(10);
/// How often a running macro checks whether it should stop during a delay.
const STOP_CHECK: Duration = Duration::from_millis(5);

struct Run {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Run {
    /// Stops the run and waits for it to let go of its keys (within `STOP_CHECK`), so a
    /// new run or the app quitting can't race its cleanup.
    fn finish(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Runs macros on their own threads, one per button.
pub struct Runner {
    sink: Arc<dyn InputSink>,
    runs: HashMap<usize, Run>,
}

impl Runner {
    pub fn new(sink: Arc<dyn InputSink>) -> Self {
        Runner { sink, runs: HashMap::new() }
    }

    pub fn sink(&self) -> &Arc<dyn InputSink> {
        &self.sink
    }

    /// Starts `m` for button `slot`. A run already going on that button is stopped first,
    /// except a one-shot macro that is still running, which is left to finish.
    pub fn start(&mut self, slot: usize, m: &Macro, repeat: bool) {
        if let Some(run) = self.runs.get(&slot) {
            if !run.done.load(Ordering::SeqCst) && !repeat {
                return;
            }
        }
        self.stop(slot);
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (steps, sink) = (m.steps.clone(), self.sink.clone());
        let (stop2, done2) = (stop.clone(), done.clone());
        let started = thread::Builder::new().name(format!("macro-{slot}")).spawn(move || {
            play(&steps, repeat, &stop2, sink.as_ref());
            done2.store(true, Ordering::SeqCst);
        });
        if let Ok(t) = started {
            self.runs.insert(slot, Run { stop, done, thread: Some(t) });
        }
    }

    pub fn stop(&mut self, slot: usize) {
        if let Some(run) = self.runs.remove(&slot) {
            run.finish();
        }
    }

    pub fn stop_all(&mut self) {
        let runs: Vec<Run> = self.runs.drain().map(|(_, r)| r).collect();
        for run in &runs {
            run.stop.store(true, Ordering::SeqCst);
        }
        for run in runs {
            run.finish();
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// Plays `steps` (once, or until `stop` when `repeat`), then releases anything still held.
pub fn play(steps: &[Step], repeat: bool, stop: &AtomicBool, sink: &dyn InputSink) {
    let mut held: Vec<Input> = Vec::new();
    let stopped = || stop.load(Ordering::SeqCst);
    'outer: loop {
        let pass = Instant::now();
        for s in steps {
            if stopped() {
                break 'outer;
            }
            let inputs: Vec<Input> = match *s {
                Step::KeyDown { code, modifiers } => modifier_usages(modifiers)
                    .into_iter()
                    .chain([code])
                    .map(|usage| Input::Key { usage, down: true })
                    .collect(),
                Step::KeyUp { code, modifiers } => [code]
                    .into_iter()
                    .chain(modifier_usages(modifiers).into_iter().rev())
                    .map(|usage| Input::Key { usage, down: false })
                    .collect(),
                Step::MouseDown { button } => vec![Input::Button { button, down: true }],
                Step::MouseUp { button } => vec![Input::Button { button, down: false }],
                Step::Delay { ms } => {
                    let end = Instant::now() + Duration::from_millis(ms as u64);
                    while Instant::now() < end {
                        if stopped() {
                            break 'outer;
                        }
                        thread::sleep(STOP_CHECK.min(end.saturating_duration_since(Instant::now())));
                    }
                    continue;
                }
            };
            for i in &inputs {
                track(&mut held, *i);
            }
            sink.send(&inputs);
        }
        if !repeat || stopped() {
            break;
        }
        let end = pass + MIN_PASS;
        while !stopped() && Instant::now() < end {
            thread::sleep(STOP_CHECK.min(end.saturating_duration_since(Instant::now())));
        }
    }
    if !held.is_empty() {
        let release: Vec<Input> = held
            .iter()
            .rev()
            .map(|i| match *i {
                Input::Key { usage, .. } => Input::Key { usage, down: false },
                Input::Button { button, .. } => Input::Button { button, down: false },
                other => other,
            })
            .collect();
        sink.send(&release);
    }
}

/// Keeps `held` as the list of keys and buttons currently pressed by a macro.
fn track(held: &mut Vec<Input>, i: Input) {
    match i {
        Input::Key { usage, down } => {
            held.retain(|h| !matches!(h, Input::Key { usage: u, .. } if *u == usage));
            if down {
                held.push(i);
            }
        }
        Input::Button { button, down } => {
            held.retain(|h| !matches!(h, Input::Button { button: b, .. } if *b == button));
            if down {
                held.push(i);
            }
        }
        _ => {}
    }
}
