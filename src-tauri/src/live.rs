//! Live (host-mode) control over HID++: changes that last until the mouse is unplugged and
//! never touch its onboard memory. Used by software mode (`software.rs`).
//!
//! - `0x2201` adjustable DPI: fn 3 setSensorDpi `[sensor, dpi_hi, dpi_lo]`.
//! - `0x8060` report rate: fn 2 setReportRate `[interval_ms]`; only accepted in host mode.
//! - `0x8070` colour LED effects: fn 1 getZoneInfo `[zone]` → `[zone, location(2), effect_count]`,
//!   fn 2 getZoneEffectInfo `[zone, i]` → `[zone, i, effect_id(2), caps(2), period(2)]`,
//!   fn 3 setZoneEffect `[zone, effect_index, params × 10, persistence]` (persistence 0 = RAM
//!   only: **never** 1 or 2, those write EEPROM), fn 8 setSwControl `[1 = software, sync, 0]`.
//!   The 10 params use the same layout as the onboard profile's lighting bytes 1..11.
//! - `0x8110` mouse button spy (reverse-engineered by libratbag #1831 / OpenLogi; no public
//!   spec): fn 0 getButtonCount, fn 1 startSpy, fn 2 stopSpy, fn 3 getButtonMap → one byte
//!   per slot (HID button it sends in host mode, 0 = none), fn 4 setButtonMap. Event 0 is a
//!   big-endian u16 bitmap of held slots. Spying alone doesn't stop a button's own action;
//!   clearing its map entry does.

use crate::device::Mouse;
use crate::error::Error;
use crate::hidpp::{Report, Transport};
use crate::profile::{Lighting, LED_LEN};

pub const FEATURE_DPI: u16 = 0x2201;
pub const FEATURE_RATE: u16 = 0x8060;
pub const FEATURE_LEDS: u16 = 0x8070;
pub const FEATURE_SPY: u16 = 0x8110;

/// Persistence byte for setZoneEffect: RAM only.
const VOLATILE: u8 = 0;

impl<T: Transport> Mouse<T> {
    pub fn set_dpi(&mut self, dpi: u16) -> Result<(), Error> {
        let [hi, lo] = dpi.to_be_bytes();
        self.hidpp.call(FEATURE_DPI, 3, &[0, hi, lo])?;
        Ok(())
    }

    pub fn set_report_interval(&mut self, ms: u8) -> Result<(), Error> {
        self.hidpp.call(FEATURE_RATE, 2, &[ms])?;
        Ok(())
    }

    pub fn spy_button_count(&mut self) -> Result<u8, Error> {
        Ok(self.hidpp.call(FEATURE_SPY, 0, &[])?[0].min(16))
    }

    pub fn spy_map(&mut self, count: u8) -> Result<Vec<u8>, Error> {
        Ok(self.hidpp.call(FEATURE_SPY, 3, &[])?[..count as usize].to_vec())
    }

    pub fn set_spy_map(&mut self, map: &[u8]) -> Result<(), Error> {
        self.hidpp.call(FEATURE_SPY, 4, map)?;
        Ok(())
    }

    pub fn start_spy(&mut self) -> Result<(), Error> {
        self.hidpp.call(FEATURE_SPY, 1, &[])?;
        Ok(())
    }

    pub fn stop_spy(&mut self) -> Result<(), Error> {
        self.hidpp.call(FEATURE_SPY, 2, &[])?;
        Ok(())
    }

    /// The held-buttons bitmap if `r` is a button-spy event.
    pub fn spy_event(&self, r: &Report) -> Option<u16> {
        let index = self.hidpp.cached_index(FEATURE_SPY)?;
        (r[2] == index && r[3] >> 4 == 0).then(|| u16::from_be_bytes([r[4], r[5]]))
    }

    /// Hands the LEDs to software (`true`) or back to the firmware.
    pub fn led_software_control(&mut self, software: bool) -> Result<(), Error> {
        self.hidpp.call(FEATURE_LEDS, 8, &[software as u8, 0, 0])?;
        Ok(())
    }

    /// For each zone, the effect id at each effect index.
    pub fn led_effects(&mut self) -> Result<Vec<Vec<u16>>, Error> {
        let zones = self.hidpp.call(FEATURE_LEDS, 0, &[])?[0];
        let mut out = Vec::new();
        for zone in 0..zones {
            let count = self.hidpp.call(FEATURE_LEDS, 1, &[zone])?[3];
            let mut ids = Vec::new();
            for i in 0..count {
                let r = self.hidpp.call(FEATURE_LEDS, 2, &[zone, i])?;
                ids.push(u16::from_be_bytes([r[2], r[3]]));
            }
            out.push(ids);
        }
        Ok(out)
    }

    /// Shows `light` on `zone` until replug, using the zone's effect list from `led_effects`.
    pub fn set_zone_lighting(&mut self, zone: u8, effects: &[u16], light: &Lighting) -> Result<(), Error> {
        let b: [u8; LED_LEN] = light.encode()?;
        let id = b[0] as u16;
        let index = effects
            .iter()
            .position(|&e| e == id)
            .ok_or_else(|| Error::Invalid(format!("Lighting zone {} can't show effect {id:#04X}", zone + 1)))?;
        let mut params = [0u8; 13];
        params[0] = zone;
        params[1] = index as u8;
        params[2..12].copy_from_slice(&b[1..]);
        params[12] = VOLATILE;
        self.hidpp.call(FEATURE_LEDS, 3, &params)?;
        Ok(())
    }
}
