//! Mouse Settings: an offline settings app for gaming mice. Currently supports the Logitech G502 HERO.
//!
//! It edits the mouse's onboard profiles over HID++ 2.0. Every save starts from the bytes
//! on the mouse, changes only what the user changed, backs the old profile up first, and
//! reads the result back. No network, no background service.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod device;
mod error;
mod hidpp;
mod macros;
#[cfg(test)]
mod mock;
mod profile;
#[cfg(test)]
mod tests;
mod worker;

use std::path::PathBuf;

use serde::Serialize;
use tauri::{Manager, State};

use device::{MouseInfo, WriteReport};
use error::Error;
use macros::Macro;
use profile::Settings;
use worker::Worker;

struct App {
    worker: Worker,
    backups: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileView {
    address: u16,
    settings: Settings,
    crc_ok: bool,
    /// The raw 256 bytes, for the "show raw bytes" panel.
    raw: Vec<u8>,
}

#[tauri::command]
async fn mouse_info(app: State<'_, App>) -> Result<MouseInfo, String> {
    Ok(app.worker.run(|m| m.info()).await?)
}

#[tauri::command]
async fn read_profile(app: State<'_, App>, address: u16) -> Result<ProfileView, String> {
    let image = app.worker.run(move |m| m.read_profile(address)).await?;
    Ok(ProfileView {
        address,
        settings: image.settings(),
        crc_ok: image.crc_ok(),
        raw: image.bytes().to_vec(),
    })
}

#[tauri::command]
async fn save_profile(
    app: State<'_, App>,
    address: u16,
    base: Settings,
    settings: Settings,
) -> Result<WriteReport, String> {
    let dir = app.backups.clone();
    Ok(app
        .worker
        .run(move |m| m.save_settings(address, &base, &settings, |old| backup::save(&dir, address, old)))
        .await?)
}

#[tauri::command]
async fn set_onboard_mode(app: State<'_, App>, onboard: bool) -> Result<(), String> {
    Ok(app.worker.run(move |m| m.set_mode(onboard)).await?)
}

#[tauri::command]
async fn set_current_profile(app: State<'_, App>, address: u16) -> Result<(), String> {
    Ok(app.worker.run(move |m| m.set_current_profile(address)).await?)
}

#[tauri::command]
fn list_backups(app: State<'_, App>) -> Vec<backup::BackupEntry> {
    backup::list(&app.backups)
}

#[tauri::command]
async fn restore_backup(app: State<'_, App>, file: String) -> Result<WriteReport, String> {
    let dir = app.backups.clone();
    let (address, image) = backup::load(&dir, &file)?;
    Ok(app
        .worker
        .run(move |m| m.write_profile(address, &image, |old| backup::save(&dir, address, old)))
        .await?)
}

/// Macros this app saved on the mouse. Each `id` is a sector; bind a button to one with
/// `{ kind: "macro", sector: id, offset }`.
#[tauri::command]
async fn list_macros(app: State<'_, App>) -> Result<Vec<Macro>, String> {
    Ok(app.worker.run(|m| m.list_macros()).await?)
}

/// Saves `macroDef` (`id: null` for a new one) and returns it as stored, with its `id`.
#[tauri::command]
async fn save_macro(app: State<'_, App>, macro_def: Macro) -> Result<Macro, String> {
    let dir = app.backups.clone();
    Ok(app
        .worker
        .run(move |m| m.save_macro(&macro_def, |sector, old| backup::save_macro_sector(&dir, sector, old)))
        .await?)
}

/// Erases the macro `id` and returns the backup file of what was erased (for Undo).
/// Refused while a button still runs it.
#[tauri::command]
async fn delete_macro(app: State<'_, App>, id: u16) -> Result<Option<String>, String> {
    let dir = app.backups.clone();
    Ok(app
        .worker
        .run(move |m| m.delete_macro(id, |sector, old| backup::save_macro_sector(&dir, sector, old)))
        .await?)
}

#[tauri::command]
fn list_macro_backups(app: State<'_, App>) -> Vec<backup::MacroBackupEntry> {
    backup::list_macros(&app.backups)
}

/// Puts a macro backup back into its sector (the sector's current bytes are backed up first).
#[tauri::command]
async fn restore_macro_backup(app: State<'_, App>, file: String) -> Result<(), String> {
    let dir = app.backups.clone();
    let (sector, bytes) = backup::load_macro(&dir, &file)?;
    Ok(app
        .worker
        .run(move |m| m.restore_macro(sector, &bytes, |s, old| backup::save_macro_sector(&dir, s, old)))
        .await?)
}

fn open_mouse()-> Result<Box<dyn hidpp::Transport>, Error> {
    hidpp::transport::open_g502()
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let backups = app.path().app_data_dir()?.join("backups");
            app.manage(App { worker: Worker::spawn(open_mouse), backups });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            mouse_info,
            read_profile,
            save_profile,
            set_onboard_mode,
            set_current_profile,
            list_backups,
            restore_backup,
            list_macros,
            save_macro,
            delete_macro,
            list_macro_backups,
            restore_macro_backup,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Mouse Settings");
}
