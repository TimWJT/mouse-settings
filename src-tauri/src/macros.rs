//! Onboard macros: the item format the mouse runs, and the sector layout this app stores them in.
//!
//! **Item format** (HID++ 2.0 `0x8100` macro format `0x01`, as described by libratbag's
//! `hidpp20.h`; written from that description, no code copied):
//!
//! | Opcode | Bytes | Item |
//! | ---: | --- | --- |
//! | `0x40` | `[0x40, ms_hi, ms_lo]` | delay, milliseconds, big-endian |
//! | `0x41` | `[0x41, mask_hi, mask_lo]` | mouse button down (*) |
//! | `0x42` | `[0x42, mask_hi, mask_lo]` | mouse button up (*) |
//! | `0x43` | `[0x43, modifiers, key]` | key down (HID usage id) |
//! | `0x44` | `[0x44, modifiers, key]` | key up |
//! | `0x02` | `[0x02]` | repeat while the button is held (*) |
//! | `0x03` | `[0x03]` | repeat until pressed again (*) |
//! | `0xFF` | `[0xFF]` | end |
//!
//! (*) libratbag names these opcodes but doesn't give their length or placement. The
//! button mask reuses the profile binding's big-endian mask, and the repeat opcodes are
//! put just before the end marker. Both are unconfirmed against a G Hub dump.
//!
//! A button bound to a macro stores `[0x00, sector, 0x00, offset]`, where `offset` is a
//! byte offset into the sector.
//!
//! **Sector layout** (this app's own; libratbag defines no macro directory). One macro per
//! sector, so a macro's id is its sector number:
//!
//! | Offset | Size | Field |
//! | ---: | ---: | --- |
//! | 0 | 4 | magic `MSM1`, so this app never treats someone else's data as its own |
//! | 4 | 1 | mode (0 once, 1 hold, 2 toggle) |
//! | 5 | 1 | name length in bytes |
//! | 6 | 32 | name, UTF-8, unused bytes `0xFF` |
//! | 38 | 10 | reserved, `0xFF` |
//! | 48 | 206 | macro items, from `CODE_AT`; unused bytes `0xFF` |
//! | 254 | 2 | CRC-CCITT of bytes 0..254, big-endian (as for profiles) |
//!
//! The mouse only ever runs bytes from `CODE_AT` on; the header is never executed.

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::profile::{crc16, PROFILE_LEN};

pub const SECTOR_LEN: usize = PROFILE_LEN;
const CRC_AT: usize = SECTOR_LEN - 2;
pub const MAGIC: [u8; 4] = *b"MSM1";
const MODE_AT: usize = 4;
const NAME_LEN_AT: usize = 5;
const NAME_AT: usize = 6;
pub const NAME_MAX: usize = 32;
/// Where the mouse starts running the macro; every macro binding points here.
pub const CODE_AT: u8 = 0x30;
const CODE_END: usize = CRC_AT;

/// `getDescription` macro format this layout is for (libratbag: `MACRO_TYPE_G402`).
pub const MACRO_FORMAT: u8 = 0x01;

const OP_REPEAT_WHILE_HELD: u8 = 0x02;
const OP_REPEAT_UNTIL_PRESSED: u8 = 0x03;
const OP_DELAY: u8 = 0x40;
const OP_BUTTON_DOWN: u8 = 0x41;
const OP_BUTTON_UP: u8 = 0x42;
const OP_KEY_DOWN: u8 = 0x43;
const OP_KEY_UP: u8 = 0x44;
const OP_END: u8 = 0xFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MacroMode {
    /// Runs once per press.
    Once,
    /// Repeats while the button is held.
    Hold,
    /// First press starts repeating, the next press stops it.
    Toggle,
}

impl MacroMode {
    fn byte(self) -> u8 {
        match self {
            MacroMode::Once => 0,
            MacroMode::Hold => 1,
            MacroMode::Toggle => 2,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(MacroMode::Once),
            1 => Some(MacroMode::Hold),
            2 => Some(MacroMode::Toggle),
            _ => None,
        }
    }

    fn opcode(self) -> Option<u8> {
        match self {
            MacroMode::Once => None,
            MacroMode::Hold => Some(OP_REPEAT_WHILE_HELD),
            MacroMode::Toggle => Some(OP_REPEAT_UNTIL_PRESSED),
        }
    }
}

/// One macro step. `code` is a keyboard HID usage id, `modifiers` the same bitmask as a key
/// binding (1 Ctrl, 2 Shift, 4 Alt, 8 Win; ×16 for the right-hand keys), `button` 1..=16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Step {
    KeyDown {
        code: u8,
        #[serde(default)]
        modifiers: u8,
    },
    KeyUp {
        code: u8,
        #[serde(default)]
        modifiers: u8,
    },
    MouseDown { button: u8 },
    MouseUp { button: u8 },
    Delay { ms: u16 },
}

/// A macro as the page sees it. `id` is the sector it lives in (`None` when saving a new
/// one); bind a button to it with `{ kind: "macro", sector: id, offset }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Macro {
    #[serde(default)]
    pub id: Option<u16>,
    pub name: String,
    pub mode: MacroMode,
    pub steps: Vec<Step>,
    /// Always `CODE_AT`; sent so the page can build the binding. Ignored on input.
    #[serde(default = "code_at")]
    pub offset: u8,
}

fn code_at() -> u8 {
    CODE_AT
}

fn mask(button: u8) -> Result<[u8; 2], Error> {
    if !(1..=16).contains(&button) {
        return Err(Error::Invalid(format!("Mouse button {button} doesn't exist")));
    }
    Ok((1u16 << (button - 1)).to_be_bytes())
}

fn button_from_mask(hi: u8, lo: u8) -> Option<u8> {
    let m = u16::from_be_bytes([hi, lo]);
    (m.count_ones() == 1).then(|| m.trailing_zeros() as u8 + 1)
}

impl Step {
    fn encode(&self) -> Result<[u8; 3], Error> {
        Ok(match *self {
            Step::KeyDown { code, modifiers } | Step::KeyUp { code, modifiers } => {
                if code == 0 {
                    return Err(Error::Invalid("Every key step needs a key".into()));
                }
                let op = if matches!(self, Step::KeyDown { .. }) { OP_KEY_DOWN } else { OP_KEY_UP };
                [op, modifiers, code]
            }
            Step::MouseDown { button } => {
                let [hi, lo] = mask(button)?;
                [OP_BUTTON_DOWN, hi, lo]
            }
            Step::MouseUp { button } => {
                let [hi, lo] = mask(button)?;
                [OP_BUTTON_UP, hi, lo]
            }
            Step::Delay { ms } => {
                if ms == 0 {
                    return Err(Error::Invalid("A delay must be at least 1 ms".into()));
                }
                let [hi, lo] = ms.to_be_bytes();
                [OP_DELAY, hi, lo]
            }
        })
    }
}

/// Most steps a macro can have, for the page's counter.
pub fn max_steps(mode: MacroMode) -> usize {
    (CODE_END - CODE_AT as usize - 1 - mode.opcode().map_or(0, |_| 1)) / 3
}

/// Refuses macros that would leave a key or button held down after they finish, release
/// something that isn't held, or press something that is already held. A key's release
/// must carry the same modifiers as its press, or the modifiers could stay held.
fn check_balanced(steps: &[Step]) -> Result<(), Error> {
    let mut keys: Vec<(u8, u8)> = Vec::new();
    let mut buttons: Vec<u8> = Vec::new();
    for s in steps {
        match *s {
            Step::KeyDown { code, modifiers } => {
                if keys.iter().any(|&(c, _)| c == code) {
                    return Err(Error::Invalid(format!("Key {code} is pressed again before it is released")));
                }
                keys.push((code, modifiers));
            }
            Step::KeyUp { code, modifiers } => match keys.iter().position(|&(c, _)| c == code) {
                Some(i) if keys[i].1 == modifiers => {
                    keys.remove(i);
                }
                Some(_) => {
                    return Err(Error::Invalid(format!(
                        "Key {code} is released with different modifier keys than it was pressed with"
                    )))
                }
                None => return Err(Error::Invalid(format!("Key {code} is released but was never pressed"))),
            },
            Step::MouseDown { button } => {
                if buttons.contains(&button) {
                    return Err(Error::Invalid(format!("Mouse button {button} is pressed again before it is released")));
                }
                buttons.push(button);
            }
            Step::MouseUp { button } => match buttons.iter().position(|&b| b == button) {
                Some(i) => {
                    buttons.remove(i);
                }
                None => return Err(Error::Invalid(format!("Mouse button {button} is released but was never pressed"))),
            },
            Step::Delay { .. } => {}
        }
    }
    if let Some((code, _)) = keys.first() {
        return Err(Error::Invalid(format!("Key {code} is pressed but never released")));
    }
    if let Some(b) = buttons.first() {
        return Err(Error::Invalid(format!("Mouse button {b} is pressed but never released")));
    }
    Ok(())
}

/// Builds the 256-byte sector for `m`, CRC included.
pub fn encode_sector(m: &Macro) -> Result<[u8; SECTOR_LEN], Error> {
    let name = m.name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("Give the macro a name".into()));
    }
    if name.len() > NAME_MAX {
        return Err(Error::Invalid(format!("Macro names can be at most {NAME_MAX} bytes")));
    }
    if m.steps.is_empty() {
        return Err(Error::Invalid("A macro needs at least one step".into()));
    }
    if m.steps.len() > max_steps(m.mode) {
        return Err(Error::Invalid(format!("A macro can have at most {} steps", max_steps(m.mode))));
    }
    let mut b = [0xFFu8; SECTOR_LEN];
    b[..4].copy_from_slice(&MAGIC);
    b[MODE_AT] = m.mode.byte();
    b[NAME_LEN_AT] = name.len() as u8;
    b[NAME_AT..NAME_AT + name.len()].copy_from_slice(name.as_bytes());
    let mut at = CODE_AT as usize;
    for s in &m.steps {
        b[at..at + 3].copy_from_slice(&s.encode()?);
        at += 3;
    }
    check_balanced(&m.steps)?;
    if let Some(op) = m.mode.opcode() {
        b[at] = op;
        at += 1;
    }
    b[at] = OP_END;
    let crc = crc16(&b[..CRC_AT]);
    b[CRC_AT..].copy_from_slice(&crc.to_be_bytes());
    Ok(b)
}

/// What a sector holds, as far as this app is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectorKind {
    /// All `0xFF`: free for a new macro.
    Empty,
    /// A macro this app wrote.
    Ours(Macro),
    /// Anything else (G Hub data, a damaged macro): never overwritten.
    Foreign,
}

/// True if `bytes` hold nothing: all `0xFF` (erased) or all `0x00`. The G502 HERO's unused
/// sectors come from the factory as zeros, and this app erases to `0xFF`.
pub fn is_blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|&x| x == 0xFF) || bytes.iter().all(|&x| x == 0x00)
}

pub fn classify(sector: u16, bytes: &[u8]) -> SectorKind {
    if is_blank(bytes) {
        return SectorKind::Empty;
    }
    match decode_sector(sector, bytes) {
        Some(m) => SectorKind::Ours(m),
        None => SectorKind::Foreign,
    }
}

/// Decodes a sector written by `encode_sector`. `None` if it isn't one, or is damaged.
pub fn decode_sector(sector: u16, b: &[u8]) -> Option<Macro> {
    if b.len() != SECTOR_LEN || b[..4] != MAGIC {
        return None;
    }
    if crc16(&b[..CRC_AT]) != u16::from_be_bytes([b[CRC_AT], b[CRC_AT + 1]]) {
        return None;
    }
    let mode = MacroMode::from_byte(b[MODE_AT])?;
    let len = b[NAME_LEN_AT] as usize;
    if len == 0 || len > NAME_MAX {
        return None;
    }
    let name = std::str::from_utf8(&b[NAME_AT..NAME_AT + len]).ok()?.to_string();

    let mut steps = Vec::new();
    let mut saw_repeat = false;
    let mut at = CODE_AT as usize;
    loop {
        let op = *b.get(at).filter(|_| at < CODE_END)?;
        if op == OP_END {
            break;
        }
        if op == OP_REPEAT_WHILE_HELD || op == OP_REPEAT_UNTIL_PRESSED {
            // The repeat item must match the header and sit right before the end marker.
            if mode.opcode() != Some(op) || b.get(at + 1) != Some(&OP_END) {
                return None;
            }
            saw_repeat = true;
            at += 1;
            continue;
        }
        if at + 3 > CODE_END {
            return None;
        }
        let (x, y) = (b[at + 1], b[at + 2]);
        steps.push(match op {
            OP_DELAY => Step::Delay { ms: u16::from_be_bytes([x, y]) },
            OP_KEY_DOWN => Step::KeyDown { modifiers: x, code: y },
            OP_KEY_UP => Step::KeyUp { modifiers: x, code: y },
            OP_BUTTON_DOWN => Step::MouseDown { button: button_from_mask(x, y)? },
            OP_BUTTON_UP => Step::MouseUp { button: button_from_mask(x, y)? },
            _ => return None,
        });
        at += 3;
    }
    if saw_repeat != mode.opcode().is_some() {
        return None;
    }
    Some(Macro { id: Some(sector), name, mode, steps, offset: CODE_AT })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn ctrl_c() -> Macro {
        Macro {
            id: None,
            name: "Copy".into(),
            mode: MacroMode::Once,
            steps: vec![
                Step::KeyDown { code: 0x06, modifiers: 0x01 },
                Step::Delay { ms: 30 },
                Step::KeyUp { code: 0x06, modifiers: 0x01 },
            ],
            offset: CODE_AT,
        }
    }

    #[test]
    fn encodes_the_documented_bytes() {
        let b = encode_sector(&ctrl_c()).unwrap();
        assert_eq!(&b[..6], b"MSM1\x00\x04");
        assert_eq!(&b[6..10], b"Copy");
        assert!(b[10..48].iter().all(|&x| x == 0xFF));
        let code = &b[48..58];
        assert_eq!(code, &[0x43, 0x01, 0x06, 0x40, 0x00, 0x1E, 0x44, 0x01, 0x06, 0xFF]);
        assert!(b[58..254].iter().all(|&x| x == 0xFF));
        assert_eq!(crc16(&b[..254]), u16::from_be_bytes([b[254], b[255]]));
    }

    #[test]
    fn every_mode_and_step_round_trips() {
        for mode in [MacroMode::Once, MacroMode::Hold, MacroMode::Toggle] {
            let m = Macro {
                id: Some(7),
                name: "Ünïcode name".into(),
                mode,
                steps: vec![
                    Step::MouseDown { button: 1 },
                    Step::Delay { ms: 65535 },
                    Step::MouseUp { button: 1 },
                    Step::KeyDown { code: 0x2C, modifiers: 0x22 },
                    Step::KeyUp { code: 0x2C, modifiers: 0x22 },
                ],
                offset: CODE_AT,
            };
            let b = encode_sector(&m).unwrap();
            assert_eq!(decode_sector(7, &b), Some(m.clone()), "{mode:?}");
            assert_eq!(classify(7, &b), SectorKind::Ours(m));
        }
    }

    #[test]
    fn repeat_opcode_sits_before_the_end_marker() {
        let mut m = ctrl_c();
        m.mode = MacroMode::Hold;
        let b = encode_sector(&m).unwrap();
        assert_eq!(&b[57..59], &[0x02, 0xFF]);
        m.mode = MacroMode::Toggle;
        let b = encode_sector(&m).unwrap();
        assert_eq!(&b[57..59], &[0x03, 0xFF]);
    }

    #[test]
    fn the_longest_macro_fits_and_one_more_step_is_refused() {
        for mode in [MacroMode::Once, MacroMode::Hold] {
            let n = max_steps(mode);
            let mut m = ctrl_c();
            m.mode = mode;
            m.steps = vec![Step::Delay { ms: 1 }; n];
            let b = encode_sector(&m).unwrap();
            assert_eq!(decode_sector(1, &b).unwrap().steps.len(), n);
            m.steps.push(Step::Delay { ms: 1 });
            assert!(encode_sector(&m).is_err());
        }
    }

    #[test]
    fn bad_macros_are_refused() {
        let cases: Vec<(Macro, &str)> = vec![
            (Macro { name: "  ".into(), ..ctrl_c() }, "name"),
            (Macro { name: "x".repeat(33), ..ctrl_c() }, "at most"),
            (Macro { steps: vec![], ..ctrl_c() }, "at least one"),
            (Macro { steps: vec![Step::KeyDown { code: 4, modifiers: 0 }], ..ctrl_c() }, "never released"),
            (Macro { steps: vec![Step::MouseDown { button: 2 }], ..ctrl_c() }, "never released"),
            (Macro { steps: vec![Step::MouseDown { button: 17 }], ..ctrl_c() }, "doesn't exist"),
            (Macro { steps: vec![Step::Delay { ms: 0 }], ..ctrl_c() }, "at least 1 ms"),
            (Macro { steps: vec![Step::KeyUp { code: 0, modifiers: 0 }], ..ctrl_c() }, "needs a key"),
            (Macro { steps: vec![Step::KeyUp { code: 4, modifiers: 0 }], ..ctrl_c() }, "never pressed"),
            (Macro { steps: vec![Step::MouseUp { button: 1 }], ..ctrl_c() }, "never pressed"),
            (
                Macro {
                    steps: vec![Step::KeyDown { code: 6, modifiers: 1 }, Step::KeyUp { code: 6, modifiers: 0 }],
                    ..ctrl_c()
                },
                "different modifier",
            ),
            (
                Macro {
                    steps: vec![
                        Step::KeyDown { code: 4, modifiers: 0 },
                        Step::KeyDown { code: 4, modifiers: 2 },
                        Step::KeyUp { code: 4, modifiers: 0 },
                        Step::KeyUp { code: 4, modifiers: 2 },
                    ],
                    ..ctrl_c()
                },
                "pressed again",
            ),
            (
                Macro {
                    steps: vec![
                        Step::MouseDown { button: 1 },
                        Step::MouseDown { button: 1 },
                        Step::MouseUp { button: 1 },
                        Step::MouseUp { button: 1 },
                    ],
                    ..ctrl_c()
                },
                "pressed again",
            ),
        ];
        for (m, needle) in cases {
            let err = encode_sector(&m).unwrap_err().to_string();
            assert!(err.contains(needle), "{needle}: {err}");
        }
    }

    #[test]
    fn foreign_and_damaged_sectors_are_not_ours() {
        assert_eq!(classify(6, &[0xFF; SECTOR_LEN]), SectorKind::Empty);
        assert_eq!(classify(6, &[0x00; SECTOR_LEN]), SectorKind::Empty, "factory-blank sectors are zeros");
        let mut b = encode_sector(&ctrl_c()).unwrap();
        b[50] ^= 1;
        assert_eq!(classify(6, &b), SectorKind::Foreign, "CRC no longer matches");
    }

    #[test]
    fn json_shape_matches_the_page() {
        let m: Macro = serde_json::from_str(
            r#"{"id":null,"name":"A","mode":"toggle","steps":[
                {"kind":"keyDown","code":4},{"kind":"delay","ms":10},
                {"kind":"keyUp","code":4,"modifiers":2},{"kind":"mouseDown","button":1},{"kind":"mouseUp","button":1}]}"#,
        )
        .unwrap();
        assert_eq!(m.mode, MacroMode::Toggle);
        assert_eq!(m.steps[0], Step::KeyDown { code: 4, modifiers: 0 });
        assert_eq!(m.offset, CODE_AT);
        let out = serde_json::to_string(&Macro { id: Some(6), ..ctrl_c() }).unwrap();
        assert!(out.starts_with(r#"{"id":6,"name":"Copy","mode":"once","steps":[{"kind":"keyDown","code":6,"modifiers":1}"#), "{out}");
    }
}
