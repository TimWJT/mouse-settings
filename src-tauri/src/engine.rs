//! Software mode's button logic: turns button-spy bitmaps into actions. No I/O here, so it
//! is unit-tested directly; `software.rs` carries the actions out.
//!
//! Slot `n` of the spy bitmap is profile button `n` (the order the page's button list
//! uses), confirmed on a G502 HERO on 2026-12-08.

use std::collections::{HashMap, HashSet};

use crate::macros::{Macro, MacroMode};
use crate::profile::{Binding, Settings};

/// Special actions (`0x90 <id>` bindings), as named in `src/model.js`.
pub mod special {
    pub const SCROLL_LEFT: u8 = 0x01;
    pub const SCROLL_RIGHT: u8 = 0x02;
    pub const DPI_UP: u8 = 0x03;
    pub const DPI_DOWN: u8 = 0x04;
    pub const DPI_CYCLE: u8 = 0x05;
    pub const DPI_DEFAULT: u8 = 0x06;
    pub const DPI_SHIFT: u8 = 0x07;
    pub const PROFILE_NEXT: u8 = 0x08;
    pub const PROFILE_PREV: u8 = 0x09;
    pub const PROFILE_CYCLE: u8 = 0x0A;
    pub const GSHIFT: u8 = 0x0B;
}


/// One input event for the computer (sent with `SendInput` on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Keyboard key by HID usage id.
    Key { usage: u8, down: bool },
    /// Consumer-page usage (media keys).
    Media { usage: u16, down: bool },
    /// Mouse button 1..=5.
    Button { button: u8, down: bool },
    /// Horizontal wheel, in wheel clicks (negative = left).
    HWheel { clicks: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Send(Vec<Input>),
    SetDpi(u16),
    /// Start macro `id` for button `slot`; `repeat` keeps it looping until stopped.
    StartMacro { slot: usize, id: u16, repeat: bool },
    StopMacro { slot: usize },
    /// Scroll sideways now and keep repeating while `slot` is held (`clicks` < 0 = left).
    ScrollHold { slot: usize, clicks: i32 },
    ScrollStop { slot: usize },
    /// Keep sending key `usage` down while `slot` is held, like a held keyboard key
    /// (Windows never repeats keys sent with `SendInput`).
    KeyRepeat { slot: usize, usage: u8 },
    KeyRepeatStop { slot: usize },
    /// Move through the enabled profiles: +1 next, -1 previous.
    Profile(i8),
    /// A physical button went down (for the page's "test your button" flash).
    Pressed { slot: usize },
}

/// Modifier bitmask (1 Ctrl, 2 Shift, 4 Alt, 8 Win, ×16 right-hand) → HID usages, in press order.
pub fn modifier_usages(mask: u8) -> Vec<u8> {
    (0..8).filter(|b| mask & (1 << b) != 0).map(|b| 0xE0 + b).collect()
}

#[derive(Default)]
pub struct Engine {
    settings: Option<Settings>,
    macros: HashMap<u16, Macro>,
    /// Index into `dpi_stages` of the current stage.
    stage: usize,
    shift_held: bool,
    gshift_held: bool,
    held: u16,
    /// Slots the mouse handles itself (mapped to a HID button), skipped here.
    native: u16,
    /// What each held slot was bound to when pressed, so its release matches.
    pressed_as: HashMap<usize, Binding>,
    toggled_on: HashSet<usize>,
    /// How many held key bindings use each modifier (Ctrl, Shift, Alt, Win × left/right),
    /// so letting go of one binding doesn't release a modifier another still holds.
    mod_holds: [u8; 8],
}

impl Engine {
    pub fn settings(&self) -> Option<&Settings> {
        self.settings.as_ref()
    }

    pub fn set_macros(&mut self, list: &[Macro]) {
        self.macros = list.iter().filter_map(|m| Some((m.id?, m.clone()))).collect();
    }

    pub fn macro_def(&self, id: u16) -> Option<&Macro> {
        self.macros.get(&id)
    }

    /// Uses `s` from now on. Returns the DPI to apply if it changed. A new profile
    /// (`reset`) or changed stages start again from the starting stage.
    pub fn set_settings(&mut self, s: Settings, reset: bool) -> Option<u16> {
        let before = self.current_dpi();
        let stages_changed = self
            .settings
            .as_ref()
            .map_or(true, |old| old.dpi_stages != s.dpi_stages || old.default_stage != s.default_stage);
        if reset || stages_changed {
            self.stage = s.default_stage as usize;
        }
        self.stage = self.stage.min(s.dpi_stages.len().saturating_sub(1));
        self.settings = Some(s);
        let now = self.current_dpi();
        (now != before || reset).then_some(now).flatten()
    }

    pub fn current_dpi(&self) -> Option<u16> {
        let s = self.settings.as_ref()?;
        let i = if self.shift_held { s.shift_stage as usize } else { self.stage };
        s.dpi_stages.get(i).or(s.dpi_stages.last()).copied()
    }

    pub fn stage(&self) -> usize {
        self.stage
    }

    /// The spy button map for `orig` (one entry per slot): a slot bound to mouse button N
    /// (in both layers, when G-Shift is used) sends N itself; every other slot sends nothing
    /// and is handled here.
    pub fn button_map(&mut self, orig: &[u8]) -> Vec<u8> {
        let Some(s) = &self.settings else { return orig.to_vec() };
        let uses_gshift = s.buttons.contains(&Binding::Special { action: special::GSHIFT });
        let mut native = 0u16;
        let map = orig
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let base = s.buttons.get(i).copied().unwrap_or(Binding::Disabled);
                let same_in_gshift = !uses_gshift || s.gshift_buttons.get(i) == Some(&base);
                let value = match base {
                    Binding::Mouse { button } if same_in_gshift && (1..=16).contains(&button) => button,
                    // Everything else, tilts included: in host mode the mouse would send its
                    // tilt as plain button 10/11, which Windows ignores.
                    _ => 0,
                };
                if value != 0 {
                    native |= 1 << i;
                }
                value
            })
            .collect();
        self.native = native;
        map
    }

    /// Turns a new held-buttons bitmap into actions.
    pub fn on_buttons(&mut self, held: u16) -> Vec<Action> {
        let mut out = Vec::new();
        let changed = held ^ self.held;
        self.held = held;
        for slot in 0..16 {
            let bit = 1u16 << slot;
            if changed & bit == 0 {
                continue;
            }
            let down = held & bit != 0;
            if down {
                out.push(Action::Pressed { slot });
                if self.native & bit != 0 {
                    continue;
                }
                let Some(s) = &self.settings else { continue };
                let layer = if self.gshift_held { &s.gshift_buttons } else { &s.buttons };
                let b = layer.get(slot).copied().unwrap_or(Binding::Disabled);
                self.pressed_as.insert(slot, b);
                self.press(slot, b, &mut out);
            } else if let Some(b) = self.pressed_as.remove(&slot) {
                self.release(slot, b, &mut out);
            }
        }
        out
    }

    fn press(&mut self, slot: usize, b: Binding, out: &mut Vec<Action>) {
        match b {
            Binding::Mouse { button } if (1..=5).contains(&button) => {
                out.push(Action::Send(vec![Input::Button { button, down: true }]))
            }
            Binding::Key { modifiers, key } => {
                out.push(Action::Send(self.key_down(modifiers, key)));
                if key != 0 && !(0xE0..=0xE7).contains(&key) {
                    out.push(Action::KeyRepeat { slot, usage: key });
                }
            }
            Binding::Media { usage } => out.push(Action::Send(vec![Input::Media { usage, down: true }])),
            Binding::Special { action: special::SCROLL_LEFT } => out.push(Action::ScrollHold { slot, clicks: -1 }),
            Binding::Special { action: special::SCROLL_RIGHT } => out.push(Action::ScrollHold { slot, clicks: 1 }),
            Binding::Special { action } => self.special(action, out),
            Binding::Macro { sector, .. } => {
                let Some(m) = self.macros.get(&sector) else { return };
                match m.mode {
                    MacroMode::Once => out.push(Action::StartMacro { slot, id: sector, repeat: false }),
                    MacroMode::Hold => out.push(Action::StartMacro { slot, id: sector, repeat: true }),
                    MacroMode::Toggle => {
                        if self.toggled_on.remove(&slot) {
                            out.push(Action::StopMacro { slot });
                        } else {
                            self.toggled_on.insert(slot);
                            out.push(Action::StartMacro { slot, id: sector, repeat: true });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn release(&mut self, slot: usize, b: Binding, out: &mut Vec<Action>) {
        match b {
            Binding::Mouse { button } if (1..=5).contains(&button) => {
                out.push(Action::Send(vec![Input::Button { button, down: false }]))
            }
            Binding::Key { modifiers, key } => {
                out.push(Action::KeyRepeatStop { slot });
                out.push(Action::Send(self.key_up(modifiers, key)));
            }
            Binding::Media { usage } => out.push(Action::Send(vec![Input::Media { usage, down: false }])),
            Binding::Special { action: special::DPI_SHIFT } => {
                self.shift_held = false;
                out.extend(self.current_dpi().map(Action::SetDpi));
            }
            Binding::Special { action: special::GSHIFT } => self.gshift_held = false,
            Binding::Special { action: special::SCROLL_LEFT | special::SCROLL_RIGHT } => {
                out.push(Action::ScrollStop { slot })
            }
            Binding::Macro { sector, .. } => {
                if matches!(self.macros.get(&sector), Some(m) if m.mode == MacroMode::Hold) {
                    out.push(Action::StopMacro { slot });
                }
            }
            _ => {}
        }
    }

    /// Presses `modifiers` (those not already held by another binding), then `key`.
    fn key_down(&mut self, modifiers: u8, key: u8) -> Vec<Input> {
        let mut v = Vec::new();
        for usage in modifier_usages(modifiers) {
            let n = &mut self.mod_holds[(usage - 0xE0) as usize];
            if *n == 0 {
                v.push(Input::Key { usage, down: true });
            }
            *n = n.saturating_add(1);
        }
        v.push(Input::Key { usage: key, down: true });
        v
    }

    /// Lets go of `key`, then of each modifier no other held binding still uses.
    fn key_up(&mut self, modifiers: u8, key: u8) -> Vec<Input> {
        let mut v = vec![Input::Key { usage: key, down: false }];
        for usage in modifier_usages(modifiers).into_iter().rev() {
            let n = &mut self.mod_holds[(usage - 0xE0) as usize];
            *n = n.saturating_sub(1);
            if *n == 0 {
                v.push(Input::Key { usage, down: false });
            }
        }
        v
    }

    fn special(&mut self, action: u8, out: &mut Vec<Action>) {
        let n = self.settings.as_ref().map_or(0, |s| s.dpi_stages.len());
        let default = self.settings.as_ref().map_or(0, |s| s.default_stage as usize);
        let before = self.current_dpi();
        match action {
            special::DPI_UP if n > 0 => self.stage = (self.stage + 1).min(n - 1),
            special::DPI_DOWN => self.stage = self.stage.saturating_sub(1),
            special::DPI_CYCLE if n > 0 => self.stage = (self.stage + 1) % n,
            special::DPI_DEFAULT => self.stage = default.min(n.saturating_sub(1)),
            special::DPI_SHIFT => self.shift_held = true,
            special::PROFILE_NEXT | special::PROFILE_CYCLE => out.push(Action::Profile(1)),
            special::PROFILE_PREV => out.push(Action::Profile(-1)),
            special::GSHIFT => self.gshift_held = true,
            _ => {}
        }
        let after = self.current_dpi();
        if after != before {
            out.extend(after.map(Action::SetDpi));
        }
    }

    /// Releases everything held through the app (keys, clicks), then forgets held buttons.
    pub fn release_all(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        let held: Vec<(usize, Binding)> = self.pressed_as.drain().collect();
        for (slot, b) in held {
            if matches!(b, Binding::Mouse { .. } | Binding::Key { .. } | Binding::Media { .. }) {
                self.release(slot, b, &mut out);
            }
        }
        self.clear_active_state();
        out
    }

    /// Forgets everything pressed through the app (shifts, held bindings, toggles) but
    /// keeps which buttons are physically down, so a button still held after a profile
    /// switch isn't seen as a new press.
    pub fn clear_active_state(&mut self) {
        self.shift_held = false;
        self.gshift_held = false;
        self.pressed_as.clear();
        self.toggled_on.clear();
        self.mod_holds = [0; 8];
    }

    /// `clear_active_state`, and also forgets which buttons are down (after a reconnect).
    pub fn reset_held(&mut self) {
        self.clear_active_state();
        self.held = 0;
    }

    /// Forgets that `slot`'s toggle macro is on (it was stopped from outside).
    pub fn clear_toggle(&mut self, slot: usize) {
        self.toggled_on.remove(&slot);
    }
}
