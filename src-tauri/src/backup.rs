//! Copies of a profile taken right before it is overwritten, so any save can be undone.
//! Files live in the app's data folder as `profile-<address>-<unix seconds>.bin`, and
//! macro sectors as `macro-<sector>-<unix seconds>.bin` (not listed as profile backups).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::Error;
use crate::macros::{self, SectorKind};
use crate::profile::ProfileImage;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub file: String,
    pub address: u16,
    pub saved_at: u64,
}

/// A macro sector backup. `name` is the macro it holds, or `None` if the sector was empty
/// (restoring that erases the macro).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroBackupEntry {
    pub file: String,
    pub sector: u16,
    pub saved_at: u64,
    pub name: Option<String>,
}

fn parse_name(name: &str) -> Option<(u16, u64)> {
    parse_prefixed(name, "profile-")
}

fn parse_prefixed(name: &str, prefix: &str) -> Option<(u16, u64)> {
    let rest = name.strip_prefix(prefix)?.strip_suffix(".bin")?;
    let (addr, secs) = rest.split_once('-')?;
    if !addr.bytes().all(|c| c.is_ascii_digit()) || !secs.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((addr.parse().ok()?, secs.parse().ok()?))
}

pub fn save(dir: &Path, address: u16, image: &ProfileImage) -> Result<String, Error> {
    save_bytes(dir, "profile", address, image.bytes())
}

/// Backs up a macro sector's bytes before it is overwritten or erased.
pub fn save_macro_sector(dir: &Path, sector: u16, bytes: &[u8]) -> Result<String, Error> {
    save_bytes(dir, "macro", sector, bytes)
}

/// Backups kept per profile (or macro sector); older ones are deleted after each new one.
pub const KEEP: usize = 30;

/// The backups of `prefix`-`address`: (time stamp, path).
fn backups_of(dir: &Path, prefix: &str, address: u16) -> Vec<(u64, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let (a, secs) = parse_prefixed(&e.file_name().to_string_lossy(), &format!("{prefix}-"))?;
            (a == address).then(|| (secs, e.path()))
        })
        .collect()
}

/// Deletes all but the newest `KEEP` backups of `prefix`-`address`.
fn prune(dir: &Path, prefix: &str, address: u16) {
    let mut mine = backups_of(dir, prefix, address);
    if mine.len() <= KEEP {
        return;
    }
    mine.sort_by_key(|(secs, _)| std::cmp::Reverse(*secs));
    for (_, path) in mine.into_iter().skip(KEEP) {
        let _ = fs::remove_file(path);
    }
}

fn save_bytes(dir: &Path, prefix: &str, address: u16, bytes: &[u8]) -> Result<String, Error> {
    fs::create_dir_all(dir).map_err(|e| Error::Refused(format!("couldn't create the backup folder ({e})")))?;
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // Always newer than every backup already there (several saves in one second, or a clock
    // set back), so pruning never takes the one just made. create_new avoids TOCTOU races.
    let newest = backups_of(dir, prefix, address).into_iter().map(|(s, _)| s).max();
    let mut stamp = newest.map_or(secs, |n| secs.max(n + 1));
    let mut path: PathBuf;
    let mut file = loop {
        path = dir.join(format!("{prefix}-{address}-{stamp}.bin"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => break f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => stamp += 1,
            Err(e) => return Err(Error::Refused(format!("couldn't save a backup first ({e})"))),
        }
    };
    // sync_all: make sure the backup is really on disk before the mouse is written.
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(Error::Refused(format!("couldn't save a backup first ({e})")));
    }
    prune(dir, prefix, address);
    Ok(path.file_name().unwrap().to_string_lossy().into_owned())
}

pub fn list(dir: &Path) -> Vec<BackupEntry> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<BackupEntry> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let (address, saved_at) = parse_name(&file)?;
            Some(BackupEntry { file, address, saved_at })
        })
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.saved_at));
    out
}

/// Loads a backup by file name (a bare name from `list`, never a path).
pub fn load(dir: &Path, file: &str) -> Result<(u16, ProfileImage), Error> {
    let (address, _) = parse_name(file).ok_or_else(|| Error::Invalid(format!("{file} isn't a backup file")))?;
    let bytes = fs::read(dir.join(file)).map_err(|e| Error::Invalid(format!("Couldn't read {file} ({e})")))?;
    let image = ProfileImage::from_bytes(&bytes)?;
    if !image.crc_ok() {
        return Err(Error::Invalid(format!("{file} is damaged (checksum mismatch)")));
    }
    Ok((address, image))
}

/// Reads a macro backup, if it is a whole sector that is empty or one of this app's macros.
fn read_macro_file(dir: &Path, file: &str, sector: u16) -> Result<(Vec<u8>, Option<String>), Error> {
    let bytes = fs::read(dir.join(file)).map_err(|e| Error::Invalid(format!("Couldn't read {file} ({e})")))?;
    match macros::classify(sector, &bytes) {
        SectorKind::Empty if bytes.len() == macros::SECTOR_LEN => Ok((bytes, None)),
        SectorKind::Ours(m) => Ok((bytes, Some(m.name))),
        _ => Err(Error::Invalid(format!("{file} isn't a macro this app wrote, or it is damaged"))),
    }
}

/// Macro backups that can be restored, newest first.
pub fn list_macros(dir: &Path) -> Vec<MacroBackupEntry> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<MacroBackupEntry> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let (sector, saved_at) = parse_prefixed(&file, "macro-")?;
            let (_, name) = read_macro_file(dir, &file, sector).ok()?;
            Some(MacroBackupEntry { file, sector, saved_at, name })
        })
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.saved_at));
    out
}

/// Loads a macro backup by file name (a bare name from `list_macros`, never a path).
pub fn load_macro(dir: &Path, file: &str) -> Result<(u16, Vec<u8>), Error> {
    let (sector, _) =
        parse_prefixed(file, "macro-").ok_or_else(|| Error::Invalid(format!("{file} isn't a macro backup")))?;
    let (bytes, _) = read_macro_file(dir, file, sector)?;
    Ok((sector, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::tests::sample;

    #[test]
    fn save_list_load_round_trip_and_rejects_paths() {
        let dir = std::env::temp_dir().join(format!("g502-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let a = save(&dir, 1, &sample()).unwrap();
        let b = save(&dir, 1, &sample()).unwrap();
        assert_ne!(a, b);
        let listed = list(&dir);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].file, b, "newest first");
        assert_eq!(load(&dir, &a).unwrap(), (1, sample()));
        assert!(load(&dir, "../profile-1-1.bin").is_err());
        assert!(load(&dir, "notes.txt").is_err());
        let m = save_macro_sector(&dir, 6, &[0xFF; 256]).unwrap();
        assert!(m.starts_with("macro-6-"), "{m}");
        assert_eq!(list(&dir).len(), 2, "macro backups aren't listed as profile backups");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_newest_backups_are_kept() {
        let dir = std::env::temp_dir().join(format!("g502-backup-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let files: Vec<String> = (0..KEEP + 5).map(|_| save(&dir, 2, &sample()).unwrap()).collect();
        save(&dir, 3, &sample()).unwrap();
        let left = list(&dir);
        assert_eq!(left.iter().filter(|e| e.address == 2).count(), KEEP);
        assert_eq!(left.iter().filter(|e| e.address == 3).count(), 1, "other profiles untouched");
        assert!(left.iter().any(|e| &e.file == files.last().unwrap()), "newest kept");
        assert!(!left.iter().any(|e| e.file == files[0]), "oldest deleted");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn macro_backups_list_and_load_only_empty_or_our_sectors() {
        let dir = std::env::temp_dir().join(format!("g502-macro-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let empty = save_macro_sector(&dir, 6, &[0xFF; 256]).unwrap();
        let ours = save_macro_sector(&dir, 7, &macros::encode_sector(&macros::tests::ctrl_c()).unwrap()).unwrap();
        let foreign = save_macro_sector(&dir, 8, &[0x12; 256]).unwrap();
        save(&dir, 1, &sample()).unwrap();
        let listed = list_macros(&dir);
        assert_eq!(listed.len(), 2, "{listed:?}");
        assert!(listed.iter().any(|e| e.file == empty && e.sector == 6 && e.name.is_none()));
        assert!(listed.iter().any(|e| e.file == ours && e.sector == 7 && e.name.as_deref() == Some("Copy")));
        assert_eq!(load_macro(&dir, &ours).unwrap().0, 7);
        assert!(load_macro(&dir, &foreign).is_err());
        assert!(load_macro(&dir, "../macro-6-1.bin").is_err());
        assert!(load_macro(&dir, "profile-1-1.bin").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
