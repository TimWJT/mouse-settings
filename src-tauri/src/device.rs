//! What the app can do with the mouse, built on HID++ 2.0 features:
//! `0x0000` Root, `0x0003` firmware info, `0x0005` device name, `0x8100` onboard profiles.
//!
//! `0x8100` functions used (parameters big-endian, no memory-type byte, as in Solaar and libratbag):
//! - 0 getDescription → memModel, profileFormat, macroFormat, profileCount, profileCountOOB,
//!   buttonCount, sectorCount, sectorSize (u16), …
//! - 1 setMode `[mode]`, 2 getMode → `[mode]` (1 = onboard, 2 = host)
//! - 3 setCurrentProfile `[addr_hi, addr_lo]`, 4 getCurrentProfile → `[addr_hi, addr_lo]`
//! - 5 memoryRead `[sector_hi, sector_lo, offset_hi, offset_lo]` → 16 bytes
//! - 6 memoryWriteStart `[sector_hi, sector_lo, offset_hi, offset_lo, len_hi, len_lo]`
//! - 7 memoryWrite `[16 bytes]`, 8 memoryWriteEnd
//!
//! Macros (see `macros.rs`) live one per sector, in sectors above the profile slots that the
//! profile directory doesn't list. A sector is only written if it is empty (all `0xFF`) or
//! holds a macro this app wrote; anything else on the mouse is never overwritten.

use serde::Serialize;

use crate::error::Error;
use crate::hidpp::{Hidpp, Transport, FEATURE_ROOT, PARAMS_LEN};
use crate::macros::{self, Macro, SectorKind, CODE_AT, MACRO_FORMAT};
use crate::profile::{crc16, Binding, ProfileImage, Settings, PROFILE_LEN};

pub const FEATURE_FW_INFO: u16 = 0x0003;
pub const FEATURE_NAME: u16 = 0x0005;
pub const FEATURE_ONBOARD: u16 = 0x8100;

/// Sector 0 holds the profile directory; it is read, never written.
pub const DIRECTORY_SECTOR: u16 = 0x0000;
/// Addresses from 0x0100 up are factory (ROM) profiles: readable, never writable.
pub const ROM_BASE: u16 = 0x0100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// The mouse runs from its own memory (what this app edits).
    Onboard,
    /// Software (G Hub) is driving the mouse; onboard profiles are ignored.
    Host,
    /// This app is driving the mouse live (host mode, see `software.rs`).
    Software,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Description {
    pub profile_count: u8,
    pub button_count: u8,
    pub sector_count: u8,
    pub sector_size: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub address: u16,
    pub enabled: bool,
    pub writable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MouseInfo {
    pub name: String,
    pub firmware: Option<String>,
    pub protocol: String,
    pub mode: Mode,
    pub description: Description,
    pub slots: Vec<Slot>,
    pub current_profile: u16,
}

pub struct Mouse<T: Transport> {
    pub hidpp: Hidpp<T>,
    /// Facts that can't change while connected (a new connection makes a new `Mouse`),
    /// read once instead of on every Refresh.
    fixed: Fixed,
}

#[derive(Default)]
struct Fixed {
    protocol: Option<String>,
    name: Option<String>,
    firmware: Option<Option<String>>,
    /// The onboard-profiles getDescription reply.
    description: Option<crate::hidpp::Params>,
}

/// Parses the sector-0 directory: 4-byte entries `[addr_hi, addr_lo, enabled, _]` up to `FF FF`.
/// Excludes the trailing 2-byte CRC-CCITT.
pub fn parse_directory(bytes: &[u8]) -> Vec<Slot> {
    bytes[..bytes.len().saturating_sub(2)]
        .chunks_exact(4)
        .map(|e| (u16::from_be_bytes([e[0], e[1]]), e[2] != 0))
        .take_while(|&(addr, _)| addr != 0xFFFF)
        .map(|(address, enabled)| Slot { address, enabled, writable: address != 0 && address < ROM_BASE })
        .collect()
}

impl<T: Transport> Mouse<T> {
    pub fn new(transport: T) -> Self {
        Mouse { hidpp: Hidpp::new(transport), fixed: Fixed::default() }
    }

    pub fn protocol_version(&mut self) -> Result<String, Error> {
        if let Some(p) = &self.fixed.protocol {
            return Ok(p.clone());
        }
        let r = self.hidpp.call(FEATURE_ROOT, 1, &[0, 0, 0x5A])?;
        let p = format!("{}.{}", r[0], r[1]);
        self.fixed.protocol = Some(p.clone());
        Ok(p)
    }

    /// The getDescription reply (read once per connection).
    fn description_reply(&mut self) -> Result<crate::hidpp::Params, Error> {
        if let Some(r) = self.fixed.description {
            return Ok(r);
        }
        let r = self.hidpp.call(FEATURE_ONBOARD, 0, &[])?;
        self.fixed.description = Some(r);
        Ok(r)
    }

    fn cached_name(&mut self) -> String {
        if self.fixed.name.is_none() {
            self.fixed.name = self.name().ok();
        }
        self.fixed.name.clone().unwrap_or_else(|| "G502 HERO".into())
    }

    fn cached_firmware(&mut self) -> Option<String> {
        if self.fixed.firmware.is_none() {
            self.fixed.firmware = Some(self.firmware().ok());
        }
        self.fixed.firmware.clone().flatten()
    }

    /// The profile directory's entries, reading only up to the end-of-list marker (2 or 3
    /// reads instead of 16). No checksum check: only for showing, never before a write.
    fn quick_directory(&mut self) -> Result<Vec<Slot>, Error> {
        let mut bytes = Vec::with_capacity(PROFILE_LEN);
        while bytes.len() < PROFILE_LEN {
            let [o_hi, o_lo] = (bytes.len() as u16).to_be_bytes();
            let chunk = self.hidpp.call(FEATURE_ONBOARD, 5, &[0, 0, o_hi, o_lo])?;
            bytes.extend_from_slice(&chunk);
            let ended = bytes.chunks_exact(4).any(|e| e[0] == 0xFF && e[1] == 0xFF);
            if ended {
                break;
            }
        }
        if bytes.len() < PROFILE_LEN {
            // parse_directory drops the last 2 bytes (the checksum); keep every entry read.
            bytes.extend_from_slice(&[0xFF, 0xFF]);
        }
        Ok(parse_directory(&bytes))
    }

    pub fn name(&mut self) -> Result<String, Error> {
        let len = self.hidpp.call(FEATURE_NAME, 0, &[])?[0] as usize;
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let chunk = self.hidpp.call(FEATURE_NAME, 1, &[out.len() as u8])?;
            let take = (len - out.len()).min(PARAMS_LEN);
            out.extend_from_slice(&chunk[..take]);
        }
        Ok(String::from_utf8_lossy(&out).trim_end_matches('\0').trim().to_string())
    }

    /// Main firmware version, e.g. `U1 27.03.B0016` (number and revision are BCD).
    pub fn firmware(&mut self) -> Result<String, Error> {
        let count = self.hidpp.call(FEATURE_FW_INFO, 0, &[])?[0];
        for entity in 0..count {
            let r = self.hidpp.call(FEATURE_FW_INFO, 1, &[entity])?;
            if r[0] & 0x0F == 0 {
                let prefix: String = r[1..4].iter().map(|&c| c as char).collect();
                let build = u16::from_be_bytes([r[6], r[7]]);
                return Ok(format!("{} {:02X}.{:02X}.B{:04X}", prefix.trim(), r[4], r[5], build));
            }
        }
        Err(Error::Invalid("The mouse reported no main firmware".into()))
    }

    pub fn description(&mut self) -> Result<Description, Error> {
        let r = self.description_reply()?;
        Ok(Description {
            profile_count: r[3],
            button_count: r[5],
            sector_count: r[6],
            sector_size: u16::from_be_bytes([r[7], r[8]]),
        })
    }

    pub fn mode(&mut self) -> Result<Mode, Error> {
        Ok(match self.hidpp.call(FEATURE_ONBOARD, 2, &[])?[0] {
            1 => Mode::Onboard,
            2 => Mode::Host,
            _ => Mode::Unknown,
        })
    }

    pub fn set_mode(&mut self, onboard: bool) -> Result<(), Error> {
        self.hidpp.call(FEATURE_ONBOARD, 1, &[if onboard { 1 } else { 2 }])?;
        Ok(())
    }

    pub fn current_profile(&mut self) -> Result<u16, Error> {
        let r = self.hidpp.call(FEATURE_ONBOARD, 4, &[])?;
        Ok(u16::from_be_bytes([r[0], r[1]]))
    }

    pub fn set_current_profile(&mut self, address: u16) -> Result<(), Error> {
        self.hidpp.call(FEATURE_ONBOARD, 3, &address.to_be_bytes())?;
        Ok(())
    }

    /// Reads `len` bytes of a sector, 16 at a time. A last partial chunk is read at
    /// `len - 16` because the mouse refuses reads that run past the sector end.
    pub fn read_sector(&mut self, sector: u16, len: usize) -> Result<Vec<u8>, Error> {
        if len < PARAMS_LEN {
            return Err(Error::Invalid(format!("Sector length {len} is too small")));
        }
        let [s_hi, s_lo] = sector.to_be_bytes();
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let offset = out.len().min(len - PARAMS_LEN);
            let skip = out.len() - offset;
            let [o_hi, o_lo] = (offset as u16).to_be_bytes();
            let chunk = self.hidpp.call(FEATURE_ONBOARD, 5, &[s_hi, s_lo, o_hi, o_lo])?;
            out.extend_from_slice(&chunk[skip..]);
        }
        Ok(out)
    }

    fn write_sector(&mut self, sector: u16, bytes: &[u8]) -> Result<(), Error> {
        if sector == DIRECTORY_SECTOR || sector >= ROM_BASE {
            return Err(Error::Refused(format!("sector {sector:#06X} is never written by this app")));
        }
        if bytes.len() % PARAMS_LEN != 0 {
            return Err(Error::Invalid("Sector data must be a multiple of 16 bytes".into()));
        }
        let [s_hi, s_lo] = sector.to_be_bytes();
        let [l_hi, l_lo] = (bytes.len() as u16).to_be_bytes();
        self.hidpp.call(FEATURE_ONBOARD, 6, &[s_hi, s_lo, 0, 0, l_hi, l_lo])?;
        for chunk in bytes.chunks_exact(PARAMS_LEN) {
            self.hidpp.call(FEATURE_ONBOARD, 7, chunk)?;
        }
        self.hidpp.call(FEATURE_ONBOARD, 8, &[])?;
        Ok(())
    }

    pub fn info(&mut self) -> Result<MouseInfo, Error> {
        let mut info = self.fixed_info()?;
        let sector_size = info.description.sector_size as usize;
        info.slots = if sector_size == PROFILE_LEN {
            self.quick_directory()?
        } else {
            parse_directory(&self.read_sector(DIRECTORY_SECTOR, sector_size)?)
        };
        info.mode = self.mode()?;
        info.current_profile = self.current_profile()?;
        Ok(info)
    }

    /// The part of `info` that can't change while connected (read once per connection, so
    /// usually no USB at all). Mode, slots and current profile are left blank: software
    /// mode fills them in from its own settings.
    pub fn fixed_info(&mut self) -> Result<MouseInfo, Error> {
        // Protocol first: it's the cheapest proof the connection works.
        let protocol = self.protocol_version()?;
        let description = self.description()?;
        Ok(MouseInfo {
            name: self.cached_name(),
            firmware: self.cached_firmware(),
            protocol,
            mode: Mode::Unknown,
            slots: Vec::new(),
            current_profile: 0,
            description,
        })
    }

    /// Returns the description after checking the mouse uses the sector size this app handles.
    fn checked_description(&mut self) -> Result<Description, Error> {
        let description = self.description()?;
        if description.sector_size as usize != PROFILE_LEN {
            return Err(Error::Refused(format!(
                "the mouse uses {}-byte memory sectors and this app only handles {PROFILE_LEN}",
                description.sector_size
            )));
        }
        Ok(description)
    }

    /// Reads the profile directory, refusing if its checksum fails.
    fn checked_directory(&mut self) -> Result<Vec<Slot>, Error> {
        let directory = self.read_sector(DIRECTORY_SECTOR, PROFILE_LEN)?;
        // Like a profile, the directory ends in a CRC-CCITT (libratbag checks it too). If it
        // fails, the mouse ignores the directory and runs a factory profile: don't write.
        let stored = u16::from_be_bytes([directory[PROFILE_LEN - 2], directory[PROFILE_LEN - 1]]);
        if crc16(&directory[..PROFILE_LEN - 2]) != stored {
            return Err(Error::Refused(
                "the mouse's profile list fails its checksum. Set the mouse up once in Logitech G Hub".into(),
            ));
        }
        Ok(parse_directory(&directory))
    }

    /// Checks that `address` is a profile this app may write, and returns the description.
    fn check_writable(&mut self, address: u16) -> Result<Description, Error> {
        let description = self.checked_description()?;
        match self.checked_directory()?.into_iter().find(|s| s.address == address) {
            Some(s) if s.writable && s.enabled => Ok(description),
            Some(s) if !s.writable => Err(Error::Refused("factory profiles can't be changed".into())),
            Some(_) => Err(Error::Refused(format!("profile {address} is switched off on the mouse"))),
            None => Err(Error::Refused(format!("profile {address} isn't set up on the mouse"))),
        }
    }

    pub fn read_profile(&mut self, address: u16) -> Result<ProfileImage, Error> {
        let bytes = self.read_sector(address, PROFILE_LEN)?;
        ProfileImage::from_bytes(&bytes)
    }

    /// Writes `new` to `address` after the safety checks, then reads it back.
    ///
    /// `backup` is called with the profile currently on the mouse *before* anything is
    /// written; if it fails, nothing is written. (The app restores through
    /// `restore_profile`, which adds the macro check; the tests drive this directly.)
    #[cfg(test)]
    pub fn write_profile(
        &mut self,
        address: u16,
        new: &ProfileImage,
        backup: impl FnOnce(&ProfileImage) -> Result<String, Error>,
    ) -> Result<WriteReport, Error> {
        if !new.crc_ok() {
            return Err(Error::Refused("the new profile's checksum is wrong".into()));
        }
        self.check_writable(address)?;
        let before = self.read_profile(address)?;
        self.write_profile_checked(address, &before, new, backup)
    }

    fn write_profile_checked(
        &mut self,
        address: u16,
        before: &ProfileImage,
        new: &ProfileImage,
        backup: impl FnOnce(&ProfileImage) -> Result<String, Error>,
    ) -> Result<WriteReport, Error> {
        let changed = new.diff(before).len();
        if changed == 0 {
            return Ok(WriteReport { backup_file: None, bytes_changed: 0, reloaded: false, reload_failed: false, kept_macro_buttons: 0 });
        }
        let backup_file = backup(before)?;

        // From here on the profile may be half-written, so every error names the backup.
        let after_write = |cause: Error| Error::AfterWrite { cause: Box::new(cause), backup: backup_file.clone() };
        self.write_sector(address, new.bytes()).map_err(after_write)?;
        let after = self.read_profile(address).map_err(after_write)?;
        if &after != new {
            return Err(after_write(Error::Invalid("The mouse saved something different from what was sent.".into())));
        }
        // Make the mouse pick up the new settings now if this is the profile in use. The
        // write already succeeded and was verified, so a failure here isn't reported as one.
        // Don't switch profiles if the active slot couldn't be read.
        let (reloaded, reload_failed) = match self.current_profile() {
            Ok(active) if active != address => (false, false),
            Ok(_) => {
                let ok = self.set_current_profile(address).is_ok();
                (ok, !ok)
            }
            Err(_) => (false, true),
        };
        Ok(WriteReport {
            backup_file: Some(backup_file),
            bytes_changed: changed,
            reloaded,
            reload_failed,
            kept_macro_buttons: 0,
        })
    }

    /// Applies the page's edits to the profile on the mouse and writes it.
    ///
    /// `base` is the settings the page loaded and `wanted` the edited ones. If the mouse's
    /// profile no longer matches `base` (changed by G Hub or a button since), nothing is
    /// written: otherwise fields the user never touched could be overwritten with stale values.
    pub fn save_settings(
        &mut self,
        address: u16,
        base: &Settings,
        wanted: &Settings,
        backup: impl FnOnce(&ProfileImage) -> Result<String, Error>,
    ) -> Result<WriteReport, Error> {
        self.check_writable(address)?;
        let current = self.read_profile(address)?;
        if &current.settings() != base {
            return Err(Error::Refused(
                "the profile on the mouse changed since it was loaded. Press Refresh and make your changes again".into(),
            ));
        }
        let new = current.with_settings(wanted)?;
        self.check_new_macro_bindings(base, wanted)?;
        self.write_profile_checked(address, &current, &new, backup)
    }

    /// Puts a whole profile backup back. Buttons it would point at a macro the profile
    /// doesn't already use keep their current setting (see `keep_macro_buttons`); what's
    /// left gets the same macro check as an edit.
    pub fn restore_profile(
        &mut self,
        address: u16,
        image: &ProfileImage,
        backup: impl FnOnce(&ProfileImage) -> Result<String, Error>,
    ) -> Result<WriteReport, Error> {
        if !image.crc_ok() {
            return Err(Error::Refused("that backup fails its checksum".into()));
        }
        self.check_writable(address)?;
        let current = self.read_profile(address)?;
        let (settings, kept) = crate::profile::keep_macro_buttons(&current.settings(), &image.settings());
        let image = &image.with_settings(&settings)?;
        self.check_new_macro_bindings(&current.settings(), &image.settings())
            .map_err(|e| match e {
                Error::Refused(why) => {
                    Error::Refused(format!("that backup can't be restored, {why}. Restore or recreate the macro first"))
                }
                other => other,
            })?;
        let mut report = self.write_profile_checked(address, &current, image, backup)?;
        report.kept_macro_buttons = kept;
        Ok(report)
    }

    /// A button newly pointed at a macro (`wanted` vs `base`) must point at one this app
    /// wrote, at its start.
    fn check_new_macro_bindings(&mut self, base: &Settings, wanted: &Settings) -> Result<(), Error> {
        let changed_macros: Vec<Binding> = wanted
            .buttons
            .iter()
            .zip(&base.buttons)
            .chain(wanted.gshift_buttons.iter().zip(&base.gshift_buttons))
            .filter(|(w, b)| w != b)
            .filter_map(|(w, _)| matches!(w, Binding::Macro { .. }).then_some(*w))
            .collect();
        if changed_macros.is_empty() {
            return Ok(());
        }
        let sectors = self.macro_sectors()?;
        for b in changed_macros {
            let Binding::Macro { sector, offset } = b else { continue };
            let ours = sectors.contains(&sector)
                && matches!(self.read_macro_sector(sector)?, Some(SectorKind::Ours(_)));
            if !ours || offset != CODE_AT {
                return Err(Error::Refused(format!("there's no macro at sector {sector}, offset {offset}")));
            }
        }
        Ok(())
    }

    /// Backs up every enabled profile the app may write (the page's "Backup All") with
    /// `backup`, and returns the files. Read-only on the mouse.
    pub fn backup_all(&mut self, mut backup: impl FnMut(u16, &ProfileImage) -> Result<String, Error>) -> Result<Vec<String>, Error> {
        let mut files = Vec::new();
        for slot in self.checked_directory()?.into_iter().filter(|s| s.writable && s.enabled) {
            let image = self.read_profile(slot.address)?;
            if !image.crc_ok() {
                return Err(Error::Refused(format!("profile {} fails its checksum, so it wasn't backed up", slot.address)));
            }
            files.push(backup(slot.address, &image)?);
        }
        Ok(files)
    }

    /// The `getDescription` macro format byte.
    pub fn macro_format(&mut self) -> Result<u8, Error> {
        Ok(self.description_reply()?[2])
    }

    /// Sectors this app may keep macros in: above the profile slots, below the factory
    /// area, and not listed in the profile directory.
    fn macro_sectors(&mut self) -> Result<Vec<u16>, Error> {
        self.macro_sectors_from(true)
    }

    /// `checked`: verify the directory's checksum (before any write). Listing skips it and
    /// reads only the directory's entries.
    fn macro_sectors_from(&mut self, checked: bool) -> Result<Vec<u16>, Error> {
        let description = self.checked_description()?;
        let format = self.macro_format()?;
        if format != MACRO_FORMAT {
            return Err(Error::Refused(format!("the mouse uses macro format {format:#04X}, which this app doesn't know")));
        }
        let slots = if checked { self.checked_directory()? } else { self.quick_directory()? };
        let listed: Vec<u16> = slots.iter().map(|s| s.address).collect();
        let first = description.profile_count as u16 + 1;
        let end = (description.sector_count as u16).min(ROM_BASE);
        Ok((first..end).filter(|s| !listed.contains(s)).collect())
    }

    /// Reads and classifies a macro sector. `None` if the mouse won't read that sector.
    fn read_macro_sector(&mut self, sector: u16) -> Result<Option<SectorKind>, Error> {
        Ok(self.read_macro_bytes(sector)?.map(|b| macros::classify(sector, &b)))
    }

    /// True if `sector` begins with this app's macro header (false if it can't be read).
    fn starts_with_magic(&mut self, sector: u16) -> Result<bool, Error> {
        let [s_hi, s_lo] = sector.to_be_bytes();
        match self.hidpp.call(FEATURE_ONBOARD, 5, &[s_hi, s_lo, 0, 0]) {
            Ok(chunk) => Ok(chunk[..4] == macros::MAGIC),
            Err(Error::Device { code: 0x02 | 0x03, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// True if the first 16 bytes of `sector` are blank (it may be empty).
    fn starts_empty(&mut self, sector: u16) -> Result<bool, Error> {
        let [s_hi, s_lo] = sector.to_be_bytes();
        match self.hidpp.call(FEATURE_ONBOARD, 5, &[s_hi, s_lo, 0, 0]) {
            Ok(chunk) => Ok(macros::is_blank(&chunk)),
            Err(Error::Device { code: 0x02 | 0x03, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn read_macro_bytes(&mut self, sector: u16) -> Result<Option<Vec<u8>>, Error> {
        match self.read_sector(sector, macros::SECTOR_LEN) {
            Ok(b) => Ok(Some(b)),
            // Invalid argument / out of range: the sector isn't there to use.
            Err(Error::Device { code: 0x02 | 0x03, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Every macro this app saved on the mouse, by sector.
    pub fn list_macros(&mut self) -> Result<Vec<Macro>, Error> {
        let mut out = Vec::new();
        for sector in self.macro_sectors_from(false)? {
            // One read of the first 16 bytes rules out every sector without this app's
            // header; only ours are read whole.
            if !self.starts_with_magic(sector)? {
                continue;
            }
            if let Some(SectorKind::Ours(m)) = self.read_macro_sector(sector)? {
                out.push(m);
            }
        }
        Ok(out)
    }

    /// Profiles (address, button index from 0, G-Shift?) whose buttons run the macro in `sector`.
    fn macro_users(&mut self, sector: u16) -> Result<Vec<(u16, usize, bool)>, Error> {
        let mut users = Vec::new();
        for slot in self.checked_directory()?.into_iter().filter(|s| s.writable) {
            let s = self.read_profile(slot.address)?.settings();
            for (gshift, list) in [(false, &s.buttons), (true, &s.gshift_buttons)] {
                for (i, b) in list.iter().enumerate() {
                    if matches!(b, Binding::Macro { sector: at, .. } if *at == sector) {
                        users.push((slot.address, i, gshift));
                    }
                }
            }
        }
        Ok(users)
    }

    /// Saves `m` to its sector (`m.id`), or to the first empty one if `m.id` is `None`.
    /// `backup` gets the sector's old bytes before anything is written.
    pub fn save_macro(
        &mut self,
        m: &Macro,
        backup: impl FnOnce(u16, &[u8]) -> Result<String, Error>,
    ) -> Result<Macro, Error> {
        let new = macros::encode_sector(m)?;
        let sectors = self.macro_sectors()?;
        let (sector, before) = match m.id {
            Some(id) => {
                if !sectors.contains(&id) {
                    return Err(Error::Refused(format!("sector {id} isn't a macro sector")));
                }
                let before = self.read_macro_bytes(id)?.ok_or_else(|| Error::Refused(format!("sector {id} can't be read")))?;
                match macros::classify(id, &before) {
                    SectorKind::Ours(_) => (id, before),
                    SectorKind::Empty => return Err(Error::Refused("that macro is no longer on the mouse".into())),
                    SectorKind::Foreign => {
                        return Err(Error::Refused(format!("sector {id} holds data this app didn't write")))
                    }
                }
            }
            None => {
                let mut free = None;
                for s in sectors {
                    // Skip sectors already in use with one read; confirm a free one whole.
                    if !self.starts_empty(s)? {
                        continue;
                    }
                    if let Some(b) = self.read_macro_bytes(s)? {
                        if macros::classify(s, &b) == SectorKind::Empty {
                            free = Some((s, b));
                            break;
                        }
                    }
                }
                free.ok_or_else(|| Error::Refused("the mouse has no free space for another macro".into()))?
            }
        };
        self.write_macro_checked(sector, &before, &new, backup)?;
        self.reload_if_current_uses(sector);
        match macros::decode_sector(sector, &new) {
            Some(saved) => Ok(saved),
            None => Err(Error::Invalid("The saved macro couldn't be read back".into())),
        }
    }

    /// Erases the macro in sector `id`. Refused while any profile's button still runs it.
    /// Returns the backup file of the erased bytes (None when the sector was already empty).
    pub fn delete_macro(
        &mut self,
        id: u16,
        backup: impl FnOnce(u16, &[u8]) -> Result<String, Error>,
    ) -> Result<Option<String>, Error> {
        if !self.macro_sectors()?.contains(&id) {
            return Err(Error::Refused(format!("sector {id} isn't a macro sector")));
        }
        let before = self.read_macro_bytes(id)?.ok_or_else(|| Error::Refused(format!("sector {id} can't be read")))?;
        match macros::classify(id, &before) {
            SectorKind::Ours(_) => {}
            SectorKind::Empty => return Ok(None),
            SectorKind::Foreign => return Err(Error::Refused(format!("sector {id} holds data this app didn't write"))),
        }
        if let Some(&(profile, button, gshift)) = self.macro_users(id)?.first() {
            let which = if gshift { "G-Shift button" } else { "button" };
            return Err(Error::Refused(format!(
                "profile {profile}'s {which} {} still runs this macro. Change that button first",
                button + 1
            )));
        }
        self.write_macro_checked(id, &before, &[0xFF; macros::SECTOR_LEN], backup)
    }

    /// Backs up, writes and reads back one macro sector.
    fn write_macro_checked(
        &mut self,
        sector: u16,
        before: &[u8],
        new: &[u8; macros::SECTOR_LEN],
        backup: impl FnOnce(u16, &[u8]) -> Result<String, Error>,
    ) -> Result<Option<String>, Error> {
        let empty = new.iter().all(|&b| b == 0xFF);
        if !empty && macros::decode_sector(sector, new).is_none() {
            return Err(Error::Refused("the new macro's checksum is wrong".into()));
        }
        if before == new {
            return Ok(None);
        }
        let backup_file = backup(sector, before)?;
        let after_write =
            |cause: Error| Error::MacroAfterWrite { cause: Box::new(cause), backup: backup_file.clone() };
        self.write_sector(sector, new).map_err(after_write)?;
        let after = self.read_sector(sector, macros::SECTOR_LEN).map_err(after_write)?;
        if after != new {
            return Err(after_write(Error::Invalid("The mouse saved something different from what was sent.".into())));
        }
        Ok(Some(backup_file))
    }

    /// Puts a macro backup (`bytes`, a whole sector: empty or one of this app's macros) back
    /// into `sector`. Only into a sector that is empty or holds this app's macro, and an
    /// empty backup is refused while a button still runs the macro it would erase.
    pub fn restore_macro(
        &mut self,
        sector: u16,
        bytes: &[u8],
        backup: impl FnOnce(u16, &[u8]) -> Result<String, Error>,
    ) -> Result<(), Error> {
        let new: [u8; macros::SECTOR_LEN] =
            bytes.try_into().map_err(|_| Error::Invalid("That macro backup isn't 256 bytes".into()))?;
        let restoring_empty = macros::classify(sector, &new) == SectorKind::Empty;
        if !restoring_empty && macros::decode_sector(sector, &new).is_none() {
            return Err(Error::Refused("that backup isn't a macro this app wrote".into()));
        }
        if !self.macro_sectors()?.contains(&sector) {
            return Err(Error::Refused(format!("sector {sector} isn't a macro sector")));
        }
        let before =
            self.read_macro_bytes(sector)?.ok_or_else(|| Error::Refused(format!("sector {sector} can't be read")))?;
        match macros::classify(sector, &before) {
            SectorKind::Foreign => {
                return Err(Error::Refused(format!("sector {sector} holds data this app didn't write")))
            }
            SectorKind::Ours(_) if restoring_empty => {
                if let Some(&(profile, button, gshift)) = self.macro_users(sector)?.first() {
                    let which = if gshift { "G-Shift button" } else { "button" };
                    return Err(Error::Refused(format!(
                        "profile {profile}'s {which} {} still runs the macro this would erase. Change that button first",
                        button + 1
                    )));
                }
            }
            _ => {}
        }
        self.write_macro_checked(sector, &before, &new, backup)?;
        self.reload_if_current_uses(sector);
        Ok(())
    }

    /// Makes the mouse reload its profile if it runs the macro in `sector`. Best effort:
    /// the write already succeeded and was verified. Only the current profile matters, so
    /// only it is read.
    fn reload_if_current_uses(&mut self, sector: u16) {
        let Ok(current) = self.current_profile() else { return };
        let Ok(slots) = self.quick_directory() else { return };
        if !slots.iter().any(|s| s.address == current && s.writable && s.enabled) {
            return;
        }
        let Ok(profile) = self.read_profile(current) else { return };
        let s = profile.settings();
        if s.buttons.iter().chain(&s.gshift_buttons).any(|b| matches!(b, Binding::Macro { sector: at, .. } if *at == sector)) {
            let _ = self.set_current_profile(current);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteReport {
    pub backup_file: Option<String>,
    pub bytes_changed: usize,
    pub reloaded: bool,
    /// Couldn't determine the active profile or reload the active slot after a write.
    pub reload_failed: bool,
    /// A restore: buttons left as they were because the backup pointed them at a macro
    /// (macro numbers get reused, so it could have run a different macro).
    pub kept_macro_buttons: usize,
}
