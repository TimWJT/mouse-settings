//! A simulated G502 HERO for tests. It parses requests with the real byte layout and
//! answers bad layouts with HID++ errors, so a framing bug fails a test instead of a mouse.

use std::collections::{HashMap, VecDeque};

use crate::device::{FEATURE_FW_INFO, FEATURE_NAME, FEATURE_ONBOARD};
use crate::error::Error;
use crate::hidpp::{Report, Transport, DEVICE_WIRED, REPORT_ID_LONG, REPORT_LEN};
use crate::live::{FEATURE_DPI, FEATURE_LEDS, FEATURE_RATE, FEATURE_SPY};
use crate::profile::{crc16, tests::sample, PROFILE_LEN};

const INDEX_FW: u8 = 1;
const INDEX_NAME: u8 = 2;
const INDEX_ONBOARD: u8 = 3;
const INDEX_DPI: u8 = 4;
const INDEX_RATE: u8 = 5;
const INDEX_LEDS: u8 = 6;
pub const INDEX_SPY: u8 = 7;
/// Effect ids each simulated lighting zone offers, by effect index.
pub const ZONE_EFFECTS: [u16; 4] = [0x00, 0x01, 0x03, 0x0A];

pub struct MockMouse {
    pub sectors: HashMap<u16, Vec<u8>>,
    pub sector_size: u16,
    pub mode: u8,
    pub current: u16,
    /// Every sector a write was started on.
    pub writes_started: Vec<u16>,
    /// When set, memoryWriteEnd stores this instead of what was sent (simulates a bad write).
    pub corrupt_next_write: bool,
    pub reloads: usize,
    pub fail_active_read: bool,
    pub unplugged: bool,
    /// When set, memoryWriteEnd fails with a hardware error after storing nothing.
    pub fail_write_end: bool,
    /// When set, the next setDpi is refused (invalid argument) and changes nothing.
    pub refuse_dpi_once: bool,
    /// When set, the next setZoneEffect for this zone is refused and changes nothing.
    pub refuse_zone_once: Option<u8>,
    write_target: Option<u16>,
    write_buf: Vec<u8>,
    outbox: VecDeque<Report>,
    // Live (host-mode) state.
    pub dpi: u16,
    pub interval: u8,
    pub spy_map: Vec<u8>,
    pub spying: bool,
    pub led_software: bool,
    /// Every setZoneEffect: (zone, effect index, params, persistence byte).
    pub zone_effects: Vec<(u8, u8, [u8; 10], u8)>,
}

impl MockMouse {
    pub fn new() -> Self {
        let mut directory = vec![0xFF; PROFILE_LEN];
        directory[0..4].copy_from_slice(&[0x00, 0x01, 0x01, 0x00]); // profile 1, on
        directory[4..8].copy_from_slice(&[0x00, 0x02, 0x00, 0x00]); // profile 2, off
        directory[8..12].copy_from_slice(&[0x01, 0x01, 0x01, 0x00]); // ROM profile
        let crc = crc16(&directory[..PROFILE_LEN - 2]);
        directory[PROFILE_LEN - 2..].copy_from_slice(&crc.to_be_bytes());
        let mut sectors = HashMap::new();
        sectors.insert(0x0000, directory);
        sectors.insert(0x0001, sample().bytes().to_vec());
        sectors.insert(0x0002, sample().bytes().to_vec());
        sectors.insert(0x0101, sample().bytes().to_vec());
        // Empty sectors above the 5 profile slots, for macros. Sectors 9..16 answer
        // "invalid argument", as an unreadable sector would.
        for s in 6..=8 {
            sectors.insert(s, vec![0xFF; PROFILE_LEN]);
        }
        MockMouse {
            sectors,
            sector_size: PROFILE_LEN as u16,
            mode: 1,
            current: 0x0001,
            writes_started: Vec::new(),
            corrupt_next_write: false,
            reloads: 0,
            fail_active_read: false,
            unplugged: false,
            fail_write_end: false,
            refuse_dpi_once: false,
            refuse_zone_once: None,
            write_target: None,
            write_buf: Vec::new(),
            outbox: VecDeque::new(),
            dpi: 1000,
            interval: 2,
            spy_map: (1..=11).collect(),
            spying: false,
            led_software: false,
            zone_effects: Vec::new(),
        }
    }

    /// Queues a button-spy event with `held` as the bitmap.
    pub fn press(&mut self, held: u16) {
        let mut r = [0u8; REPORT_LEN];
        r[0] = REPORT_ID_LONG;
        r[1] = DEVICE_WIRED;
        r[2] = INDEX_SPY;
        r[3] = 0x00;
        r[4..6].copy_from_slice(&held.to_be_bytes());
        self.outbox.push_back(r);
    }

    fn reply(&mut self, req: &Report, params: &[u8]) {
        let mut r = [0u8; REPORT_LEN];
        r[..4].copy_from_slice(&req[..4]);
        r[4..4 + params.len()].copy_from_slice(params);
        self.outbox.push_back(r);
    }

    fn error(&mut self, req: &Report, code: u8) {
        let mut r = [0u8; REPORT_LEN];
        r[0] = REPORT_ID_LONG;
        r[1] = DEVICE_WIRED;
        r[2] = 0xFF;
        r[3] = req[2];
        r[4] = req[3];
        r[5] = code;
        self.outbox.push_back(r);
    }
}

impl Transport for MockMouse {
    fn write(&mut self, req: &Report) -> Result<(), Error> {
        if self.unplugged {
            return Err(Error::Connection("device gone".into()));
        }
        // A button notification arrives before every reply, to exercise filtering.
        let mut noise = [0u8; REPORT_LEN];
        noise[0] = REPORT_ID_LONG;
        noise[1] = DEVICE_WIRED;
        noise[2] = INDEX_ONBOARD;
        noise[3] = 0x00;
        self.outbox.push_back(noise);

        let p = &req[4..];
        let u16at = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
        match (req[2], req[3] >> 4) {
            (0, 0) => {
                let idx = match u16at(0) {
                    FEATURE_FW_INFO => INDEX_FW,
                    FEATURE_NAME => INDEX_NAME,
                    FEATURE_ONBOARD => INDEX_ONBOARD,
                    FEATURE_DPI => INDEX_DPI,
                    FEATURE_RATE => INDEX_RATE,
                    FEATURE_LEDS => INDEX_LEDS,
                    FEATURE_SPY => INDEX_SPY,
                    _ => 0,
                };
                self.reply(req, &[idx]);
            }
            (0, 1) => self.reply(req, &[4, 2, p[2]]),
            (INDEX_FW, 0) => self.reply(req, &[1]),
            (INDEX_FW, 1) => self.reply(req, &[0x00, b'U', b'1', b' ', 0x27, 0x03, 0x00, 0x16]),
            (INDEX_NAME, 0) => self.reply(req, &[9]),
            (INDEX_NAME, 1) => {
                let name = b"G502 HERO";
                let from = (p[0] as usize).min(name.len());
                self.reply(req, &name[from..]);
            }
            (INDEX_ONBOARD, 0) => {
                let [hi, lo] = self.sector_size.to_be_bytes();
                self.reply(req, &[1, 3, 1, 5, 1, 11, 16, hi, lo, 0]);
            }
            (INDEX_ONBOARD, 1) => {
                self.mode = p[0];
                self.reply(req, &[]);
            }
            (INDEX_ONBOARD, 2) => {
                let m = self.mode;
                self.reply(req, &[m]);
            }
            (INDEX_ONBOARD, 3) => {
                self.current = u16at(0);
                self.reloads += 1;
                self.reply(req, &[]);
            }
            (INDEX_ONBOARD, 4) if self.fail_active_read => self.error(req, 0x02),
            (INDEX_ONBOARD, 4) => {
                let c = self.current.to_be_bytes();
                self.reply(req, &c);
            }
            // memoryRead: [sector(2), offset(2)], rest zero
            (INDEX_ONBOARD, 5) if p[4..].iter().all(|&b| b == 0) => {
                let (sector, offset) = (u16at(0), u16at(2) as usize);
                match self.sectors.get(&sector) {
                    Some(s) if offset + 16 <= s.len() => {
                        let chunk = s[offset..offset + 16].to_vec();
                        self.reply(req, &chunk);
                    }
                    _ => self.error(req, 0x02),
                }
            }
            // memoryWriteStart: [sector(2), offset(2), length(2)], rest zero
            (INDEX_ONBOARD, 6) if p[6..].iter().all(|&b| b == 0) => {
                let (sector, offset, len) = (u16at(0), u16at(2), u16at(4));
                self.writes_started.push(sector);
                if (1..0x100).contains(&sector) && offset == 0 && len == self.sector_size {
                    self.write_target = Some(sector);
                    self.write_buf.clear();
                    self.reply(req, &[]);
                } else {
                    self.error(req, 0x02);
                }
            }
            (INDEX_ONBOARD, 7) if self.write_target.is_some() => {
                self.write_buf.extend_from_slice(p);
                self.reply(req, &[]);
            }
            (INDEX_ONBOARD, 8) if self.fail_write_end => {
                self.write_target = None;
                self.error(req, 0x04);
            }
            (INDEX_ONBOARD, 8) => match self.write_target.take() {
                Some(sector) if self.write_buf.len() == self.sector_size as usize => {
                    let mut data = std::mem::take(&mut self.write_buf);
                    if std::mem::take(&mut self.corrupt_next_write) {
                        data[10] ^= 0xFF;
                    }
                    self.sectors.insert(sector, data);
                    self.reply(req, &[]);
                }
                _ => self.error(req, 0x02),
            },
            (INDEX_DPI, 3) if std::mem::take(&mut self.refuse_dpi_once) => self.error(req, 0x02),
            (INDEX_LEDS, 3) if self.refuse_zone_once == Some(p[0]) => {
                self.refuse_zone_once = None;
                self.error(req, 0x02);
            }
            (INDEX_DPI, 3) if p[0] == 0 => {
                self.dpi = u16at(1);
                self.reply(req, &[]);
            }
            // setReportRate is refused outside host mode, as on the real mouse.
            (INDEX_RATE, 2) if self.mode == 2 && [1, 2, 4, 8].contains(&p[0]) => {
                self.interval = p[0];
                self.reply(req, &[]);
            }
            (INDEX_RATE, 2) => self.error(req, 0x02),
            (INDEX_SPY, 0) => self.reply(req, &[11]),
            (INDEX_SPY, 1) => {
                self.spying = true;
                self.reply(req, &[]);
            }
            (INDEX_SPY, 2) => {
                self.spying = false;
                self.reply(req, &[]);
            }
            (INDEX_SPY, 3) => {
                let map = self.spy_map.clone();
                self.reply(req, &map);
            }
            (INDEX_SPY, 4) => {
                self.spy_map = p[..11].to_vec();
                self.reply(req, &[]);
            }
            (INDEX_LEDS, 0) => self.reply(req, &[2]),
            (INDEX_LEDS, 1) if p[0] < 2 => self.reply(req, &[p[0], 0, 1 + p[0], ZONE_EFFECTS.len() as u8]),
            (INDEX_LEDS, 2) if p[0] < 2 && (p[1] as usize) < ZONE_EFFECTS.len() => {
                let [hi, lo] = ZONE_EFFECTS[p[1] as usize].to_be_bytes();
                self.reply(req, &[p[0], p[1], hi, lo, 0, 0, 0, 0]);
            }
            (INDEX_LEDS, 3) if p[0] < 2 && (p[1] as usize) < ZONE_EFFECTS.len() => {
                self.zone_effects.push((p[0], p[1], p[2..12].try_into().unwrap(), p[12]));
                self.reply(req, &[]);
            }
            (INDEX_LEDS, 8) => {
                self.led_software = p[0] == 1;
                self.reply(req, &[]);
            }
            _ => self.error(req, 0x07),
        }
        Ok(())
    }

    fn read(&mut self, _timeout_ms: i32) -> Result<Option<Report>, Error> {
        Ok(self.outbox.pop_front())
    }
}
