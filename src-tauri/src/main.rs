//! Mouse Settings: an offline settings app for gaming mice. Currently supports the Logitech G502 HERO.
//!
//! **Software mode** (Windows, on by default): while the app runs it drives the mouse live,
//! like G Hub (see `software.rs`). Edits go to the app's own settings file and apply at
//! once; nothing is written to the mouse's memory. Closing the window keeps it running in
//! the tray; Quit gives the mouse back to its onboard profiles.
//!
//! **Onboard mode** (software mode off, and other systems): it edits the mouse's onboard
//! profiles over HID++ 2.0. Every save starts from the bytes on the mouse, changes only
//! what the user changed, backs the old profile up first, and reads the result back.
//! The only network use is checking GitHub for a new version (once a day, or from the
//! tray), see `update.rs`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod backup;
mod device;
mod engine;
mod error;
mod hidpp;
mod input;
mod live;
mod macros;
#[cfg(test)]
mod mock;
mod profile;
mod session_end;
mod software;
mod update;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
mod software_tests;
#[cfg(test)]
mod tests;
mod worker;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

use device::{MouseInfo, WriteReport};
use error::Error;
use macros::Macro;
use profile::Settings;
use software::{Emit, Soft, Status, Store};
use worker::{Session, Worker};

struct App {
    worker: Worker,
    backups: PathBuf,
    /// The app's own settings file (software mode).
    store_path: PathBuf,
    emit: Emit,
    /// Mirrors whether software mode is on, for the window and tray handlers.
    software_on: Arc<AtomicBool>,
    /// `update.json`: when GitHub was last checked, and which version was offered.
    update_file: PathBuf,
    /// A newer version found on GitHub, until it's installed.
    update_ready: Mutex<Option<String>>,
    /// A check or install is running (the tray item ignores clicks meanwhile).
    update_busy: AtomicBool,
    /// The page agreed to the next window close (its edits are saved or it discarded them).
    close_ok: AtomicBool,
    /// A close or quit the page was asked about and hasn't answered yet: its number.
    close_asked: AtomicU64,
}

impl App {
    fn new_soft(&self, store: Store) -> Soft {
        Soft::new(self.store_path.clone(), soft_backups(&self.backups), store, input::platform_sink(), self.emit.clone())
    }

    /// The backups of the mode in use, which are the ones listed and restored.
    fn backup_dir(&self, session: u64) -> PathBuf {
        if session % 2 == 1 {
            soft_backups(&self.backups)
        } else {
            self.backups.join("onboard")
        }
    }
}

/// Software mode keeps its backups apart from the mouse's: its profiles and macro numbers
/// are the app's own, so restoring one into the other mode could point buttons at the
/// wrong macro. (Backups from before 2.4.1 are all in the main folder.)
fn soft_backups(root: &Path) -> PathBuf {
    root.join("software")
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

fn view(address: u16, image: profile::ProfileImage) -> ProfileView {
    ProfileView { address, settings: image.settings(), crc_ok: image.crc_ok(), raw: image.bytes().to_vec() }
}

#[tauri::command]
async fn mouse_info(app: State<'_, App>) -> Result<MouseInfo, String> {
    Ok(app
        .worker
        .run_with(|m, soft| {
            // Software mode in control: profiles and mode are the app's own, so only the
            // fixed facts come from the mouse (cached: no USB round trips).
            let mut info = match soft.as_deref() {
                Some(s) if s.armed && s.seeded() => m.fixed_info()?,
                _ => m.info()?,
            };
            if let Some(s) = soft {
                s.overlay(&mut info);
            }
            Ok(info)
        })
        .await?)
}

#[tauri::command]
async fn read_profile(app: State<'_, App>, address: u16, session: u64) -> Result<ProfileView, String> {
    let image = app
        .worker
        .soft_or_mouse_in(session, move |s, _| s.read_profile(address), move |m| m.read_profile(address))
        .await?;
    Ok(view(address, image))
}

#[tauri::command]
async fn save_profile(
    app: State<'_, App>,
    address: u16,
    base: Settings,
    settings: Settings,
    session: u64,
) -> Result<WriteReport, String> {
    let dir = app.backup_dir(session);
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            {
                let (base, settings) = (base.clone(), settings.clone());
                move |s, m| {
                    let report = s.save_profile(address, &base, &settings)?;
                    if let Some(m) = m {
                        s.apply_quietly(m);
                    }
                    Ok(report)
                }
            },
            move |m| m.save_settings(address, &base, &settings, |old| backup::save(&dir, address, old)),
        )
        .await?)
}

#[tauri::command]
async fn set_onboard_mode(app: State<'_, App>, onboard: bool, session: u64) -> Result<(), String> {
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            |_, _| Err(Error::Refused("Turn software mode off first".into())),
            move |m| m.set_mode(onboard),
        )
        .await?)
}

#[tauri::command]
async fn set_current_profile(app: State<'_, App>, address: u16, session: u64) -> Result<(), String> {
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            move |s, m| {
                s.set_active(address)?;
                if let Some(m) = m {
                    s.apply_quietly(m);
                }
                Ok(())
            },
            move |m| m.set_current_profile(address),
        )
        .await?)
}

/// Backs up every profile in use (onboard: from the mouse; software mode: the app's own).
/// Returns the backup files.
#[tauri::command]
async fn backup_all_profiles(app: State<'_, App>, session: u64) -> Result<Vec<String>, String> {
    let dir = app.backup_dir(session);
    Ok(app
        .worker
        .soft_or_mouse_in(session, |s, _| s.backup_all(), move |m| m.backup_all(|a, image| backup::save(&dir, a, image)))
        .await?)
}

/// Whether the app starts (hidden in the tray) when you sign in to Windows.
#[tauri::command]
fn autostart_status() -> bool {
    autostart::enabled()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    autostart::set(enabled)?;
    Ok(autostart::enabled())
}

/// Checks GitHub for a newer version (the tray item and the update prompt follow it).
#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(move || check_update(&app)).await.map_err(|e| e.to_string())?
}

/// Downloads the version found by the last check, checks its signature, hands the mouse
/// back and runs the installer, which restarts the app. Returns only if that failed.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let version = app.state::<App>().update_ready.lock().unwrap().clone();
        let version = version.ok_or("No update to install. Check for updates first.")?;
        install_update_now(&app, &version)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn list_backups(app: State<'_, App>, session: u64) -> Vec<backup::BackupEntry> {
    let mut entries = backup::list(&app.backup_dir(session));
    entries.extend(backup::list(&app.backups).into_iter().map(|mut entry| {
        entry.file = format!("legacy-{}", entry.file);
        entry
    }));
    entries
}

/// Onboard mode: writes the backup back to the mouse. Software mode: loads it into the
/// app's profile with the same number.
#[tauri::command]
async fn restore_backup(app: State<'_, App>, file: String, session: u64) -> Result<WriteReport, String> {
    let dir = app.backup_dir(session);
    let legacy = file.strip_prefix("legacy-");
    let (address, image) = match legacy {
        Some(name) => backup::load(&app.backups, name)?,
        None => backup::load(&dir, &file)?,
    };
    let import = legacy.is_some();
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            move |s, m| {
                let report = s.restore_profile(address, &image)?;
                if let Some(m) = m {
                    s.apply_quietly(m);
                }
                Ok(report)
            },
            move |m| {
                let save = |old: &profile::ProfileImage| backup::save(&dir, address, old);
                if import {
                    // Mixed-origin files may contain software-only bytes. Merge known settings.
                    let base = m.read_profile(address)?.settings();
                    let (wanted, kept) = profile::keep_macro_buttons(&base, &image.settings());
                    let mut report = m.save_settings(address, &base, &wanted, save)?;
                    report.kept_macro_buttons = kept;
                    Ok(report)
                } else {
                    m.restore_profile(address, &image, save)
                }
            },
        )
        .await?)
}

/// Macros (onboard: those this app saved on the mouse, `id` = sector; software mode: the
/// app's own). Bind a button to one with `{ kind: "macro", sector: id, offset }`.
#[tauri::command]
async fn list_macros(app: State<'_, App>, session: u64) -> Result<Vec<Macro>, String> {
    Ok(app
        .worker
        .soft_or_mouse_in(session, |s, _| Ok(s.list_macros()), |m| m.list_macros())
        .await?)
}

/// Saves `macroDef` (`id: null` for a new one) and returns it as stored, with its `id`.
#[tauri::command]
async fn save_macro(app: State<'_, App>, macro_def: Macro, session: u64) -> Result<Macro, String> {
    let dir = app.backup_dir(session);
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            {
                let def = macro_def.clone();
                move |s, _| s.save_macro(&def)
            },
            move |m| m.save_macro(&macro_def, |sector, old| backup::save_macro_sector(&dir, sector, old)),
        )
        .await?)
}

/// Erases the macro `id` and returns the backup file of what was erased (for Undo).
/// Refused while a button still runs it.
#[tauri::command]
async fn delete_macro(app: State<'_, App>, id: u16, session: u64) -> Result<Option<String>, String> {
    let dir = app.backup_dir(session);
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            move |s, _| s.delete_macro(id),
            move |m| m.delete_macro(id, |sector, old| backup::save_macro_sector(&dir, sector, old)),
        )
        .await?)
}

#[tauri::command]
fn list_macro_backups(app: State<'_, App>, session: u64) -> Vec<backup::MacroBackupEntry> {
    let mut entries = backup::list_macros(&app.backup_dir(session));
    entries.extend(backup::list_macros(&app.backups).into_iter().map(|mut entry| {
        entry.file = format!("legacy-{}", entry.file);
        entry
    }));
    entries
}

/// Puts a macro backup back (onboard: into its sector, whose current bytes are backed up first).
#[tauri::command]
async fn restore_macro_backup(app: State<'_, App>, file: String, session: u64) -> Result<(), String> {
    let dir = app.backup_dir(session);
    let (sector, bytes) = match file.strip_prefix("legacy-") {
        Some(name) => backup::load_macro(&app.backups, name)?,
        None => backup::load_macro(&dir, &file)?,
    };
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            {
                let bytes = bytes.clone();
                move |s, _| s.restore_macro(sector, &bytes)
            },
            move |m| m.restore_macro(sector, &bytes, |s, old| backup::save_macro_sector(&dir, s, old)),
        )
        .await?)
}

/// Whether software mode is on, controlling the mouse right now, and its last problem.
#[tauri::command]
async fn software_status(app: State<'_, App>) -> Result<Status, String> {
    Ok(app.worker.session(|s| Ok(status_of(s))).await?)
}

fn status_of(s: &Session) -> Status {
    s.soft.as_ref().map(|x| x.status()).unwrap_or(Status {
        enabled: false,
        armed: false,
        last_error: s.note.clone(),
        supported: cfg!(windows),
        session: s.token(),
    })
}

/// Turns software mode on or off (off gives the mouse back to its onboard profiles).
#[tauri::command]
async fn set_software_mode(app: State<'_, App>, handle: AppHandle, enabled: bool, session: u64) -> Result<Status, String> {
    let soft = match enabled.then(|| Store::load(&app.store_path)).transpose() {
        Ok(store) => store.map(|s| app.new_soft(s)),
        Err(e) => return Err(e.to_string()),
    };
    let status = match app.worker.session(move |s| {
        s.check_session(session)?;
        switch_software(s, soft)
    }).await {
        Ok(st) => st,
        Err(e) => {
            // Software mode may have ended anyway (say, the mouse couldn't be handed back):
            // keep the tray and page in step with what really happened, then report it.
            if let Ok(real) = app.worker.session(|s| Ok(status_of(s))).await {
                app.software_on.store(real.enabled, Ordering::SeqCst);
                (app.emit)("software-status", serde_json::json!(real));
                let _ = soft_item_sync(&handle, real.enabled);
            }
            return Err(e.to_string());
        }
    };
    app.software_on.store(status.enabled, Ordering::SeqCst);
    (app.emit)("software-status", serde_json::json!(status));
    let _ = soft_item_sync(&handle, status.enabled);
    Ok(status)
}

/// Turns software mode on (`Some`) or off (`None`) inside the worker.
fn switch_software(s: &mut Session, soft: Option<Soft>) -> Result<Status, Error> {
    s.note = None;
    match soft {
        Some(mut new) => {
            if !cfg!(windows) {
                return Err(Error::Refused("software mode only works on Windows for now".into()));
            }
            if s.soft.is_none() {
                new.save_enabled(true)?;
                s.soft = Some(new);
            }
        }
        None => {
            if let Some(soft) = s.soft.as_mut() {
                soft.save_enabled(false)?;
            }
            s.stop_software()?;
        }
    }
    Ok(status_of(s))
}

/// Software mode: how many of the app's profiles 1–5 are in use.
#[tauri::command]
async fn set_profile_count(app: State<'_, App>, count: u8, session: u64) -> Result<(), String> {
    Ok(app
        .worker
        .soft_or_mouse_in(
            session,
            move |s, m| {
                s.set_profile_count(count)?;
                if let Some(m) = m {
                    s.apply_quietly(m);
                }
                Ok(())
            },
            |_| Err(Error::Refused("changing the number of profiles needs software mode".into())),
        )
        .await?)
}

fn open_mouse() -> Result<Box<dyn hidpp::Transport>, Error> {
    hidpp::transport::open_g502()
}

/// How long the window stays hidden before its web page is closed to free memory
/// (the page holds ~400 MB; the app alone ~30 MB). Long enough for a last edit to save.
const FREE_WINDOW_AFTER: Duration = Duration::from_secs(10);

/// The main window, made from its config if it isn't open (it is closed while the app
/// sits in the tray, and not made at all on a hidden start).
fn main_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window("main") {
        return Some(w);
    }
    let mut config = app.config().app.windows.iter().find(|w| w.label == "main")?.clone();
    // Size and place it before it's built, so it never shows small first and then grows.
    if let Some((w, h, x, y)) = opening_rect(app, config.width, config.height) {
        (config.width, config.height, config.x, config.y, config.center) = (w, h, Some(x), Some(y), false);
    }
    tauri::WebviewWindowBuilder::from_config(app, &config).ok()?.build().ok()
}

/// Windows "Text size" (Settings > Accessibility), e.g. 1.15 for 115%. The page grows by
/// it, so the window has to as well or the right-hand cards get cut off.
#[cfg(windows)]
fn text_scale() -> f64 {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Software\Microsoft\Accessibility"), wide("TextScaleFactor"));
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: null-terminated strings and a DWORD-sized out buffer.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut value as *mut u32).cast(), &mut size)
    };
    if r == 0 && (100..=225).contains(&value) { value as f64 / 100.0 } else { 1.0 }
}
#[cfg(not(windows))]
fn text_scale() -> f64 {
    1.0
}

/// Window size and place (logical pixels): the page's size grown by Windows text size so
/// the whole page shows, shrunk to fit above the taskbar, centred on the main screen.
fn opening_rect(app: &AppHandle, width: f64, height: f64) -> Option<(f64, f64, f64, f64)> {
    let monitor = app.primary_monitor().ok()??;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (aw, ah) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
    let w = (width * text_scale()).min(aw - 24.0).max(720.0);
    let h = (height * text_scale()).min(ah - 24.0).max(560.0);
    let x = area.position.x as f64 / scale + (aw - w) / 2.0;
    let y = area.position.y as f64 / scale + (ah - h) / 2.0;
    Some((w, h, x, y))
}

fn show_window(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Counts hides, so a timer from an earlier hide can't close the window after it was
/// shown again and hidden once more (the newer hide gets its own full wait).
static HIDES: AtomicU64 = AtomicU64::new(0);

/// Close or quit, after the page saved its edits. The page gets `close-requested`
/// `{ quit }` and answers with `close_ack` at once, then `allow_close` (or nothing, if it
/// kept the window open to ask). A silent page may have unsaved work.
fn ask_page_to_close(app: &AppHandle, quit: bool) {
    let state = app.state::<App>();
    if app.get_webview_window("main").is_none() {
        return close_now(app, quit);
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let ask = NEXT.fetch_add(1, Ordering::SeqCst);
    state.close_asked.store(ask, Ordering::SeqCst);
    let _ = app.emit("close-requested", serde_json::json!({ "quit": quit }));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let state = app.state::<App>();
        if state.close_asked.compare_exchange(ask, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                show_window(&handle);
                let _ = handle.emit("app-error", serde_json::json!({
                    "message": "Couldn't confirm your changes were saved. Try closing again."
                }));
            });
        }
    });
}

fn close_now(app: &AppHandle, quit: bool) {
    if quit {
        app.exit(0);
    } else if let Some(w) = app.get_webview_window("main") {
        app.state::<App>().close_ok.store(true, Ordering::SeqCst);
        let _ = w.close();
    }
}

/// The page got `close-requested` and is dealing with it (no closing without it now).
#[tauri::command]
fn close_ack(app: State<'_, App>) {
    app.close_asked.store(0, Ordering::SeqCst);
}

/// The page's edits are saved (or it discarded them): close the window, or quit.
#[tauri::command]
fn allow_close(handle: AppHandle, quit: bool) {
    handle.state::<App>().close_asked.store(0, Ordering::SeqCst);
    let app = handle.clone();
    let _ = handle.run_on_main_thread(move || close_now(&app, quit));
}

/// Hides the window now and closes it a little later if it's still hidden.
fn hide_to_tray(window: &tauri::Window) {
    let _ = window.hide();
    let hide = HIDES.fetch_add(1, Ordering::SeqCst) + 1;
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(FREE_WINDOW_AFTER);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if HIDES.load(Ordering::SeqCst) != hide {
                return;
            }
            let Some(w) = handle.get_webview_window("main") else { return };
            if !w.is_visible().unwrap_or(true) && handle.state::<App>().software_on.load(Ordering::SeqCst) {
                let _ = w.destroy();
            }
        });
    });
}

/// The tray menu. The update item reads "Install update 2.3.1" once one is found.
fn tray_menu<M: Manager<tauri::Wry>>(m: &M, software_on: bool) -> tauri::Result<Menu<tauri::Wry>> {
    let ready = m.state::<App>().update_ready.lock().unwrap().clone();
    let update_label = match ready {
        Some(v) => format!("Install update {v}"),
        None => "Check for updates".to_string(),
    };
    let open = MenuItem::with_id(m, "open", "Open Mouse Settings", true, None::<&str>)?;
    let soft = CheckMenuItem::with_id(m, "software", "Software mode", cfg!(windows), software_on, None::<&str>)?;
    let update = MenuItem::with_id(m, "update", update_label, cfg!(windows), None::<&str>)?;
    let quit = MenuItem::with_id(m, "quit", "Quit (mouse goes back to its own profiles)", true, None::<&str>)?;
    Menu::with_items(m, &[&open, &soft, &update, &quit])
}

fn build_tray(app: &tauri::App, software_on: bool) -> tauri::Result<()> {
    let menu = tray_menu(app, software_on)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Mouse Settings")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "quit" => ask_page_to_close(app, true),
            "software" => {
                // Off the UI thread: switching can wait on the mouse for a while.
                let app = app.clone();
                std::thread::spawn(move || toggle_from_tray(&app));
            }
            "update" => {
                let app = app.clone();
                std::thread::spawn(move || update_from_tray(&app));
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// The tray's "Software mode" item. A problem opens the window and shows it there,
/// instead of the tick just flipping back.
fn toggle_from_tray(app: &AppHandle) {
    let state = app.state::<App>();
    let on = !state.software_on.load(Ordering::SeqCst);
    let mut problem: Option<String> = None;
    let mut soft = None;
    if on {
        match Store::load(&state.store_path) {
            Ok(store) => soft = Some(state.new_soft(store)),
            Err(e) => problem = Some(e.to_string()),
        }
    }
    if problem.is_none() {
        // The job itself updates the flag, page and tray, so a switch that finishes after
        // this stopped waiting still shows up correctly.
        let (on_flag, handle) = (state.software_on.clone(), app.clone());
        let reply = state.worker.session_blocking(Duration::from_secs(30), move |s| {
            let err = switch_software(s, soft).err().map(|e| e.to_string());
            let status = status_of(s);
            on_flag.store(status.enabled, Ordering::SeqCst);
            let _ = handle.emit("software-status", serde_json::json!(status));
            let (h, on) = (handle.clone(), status.enabled);
            let _ = handle.run_on_main_thread(move || {
                let _ = soft_item_sync(&h, on);
            });
            err
        });
        match reply {
            Some(err) => problem = err,
            None => problem = Some("The mouse didn't answer in time. Try again from Settings.".into()),
        }
    }
    let _ = soft_item_sync(app, state.software_on.load(Ordering::SeqCst));
    if let Some(message) = problem {
        show_window(app);
        let _ = app.emit("app-error", serde_json::json!({ "message": message }));
    }
}

/// Keeps the tray's tick in step after a toggle (the menu flips it itself on click, but a
/// refused change must flip it back).
fn soft_item_sync(app: &AppHandle, on: bool) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("main") {
        tray.set_menu(Some(tray_menu(app, on)?))?;
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    current: String,
    latest: String,
    available: bool,
}

/// Asks GitHub for the newest version and remembers the answer (tray item, page event).
fn check_update(app: &AppHandle) -> Result<UpdateInfo, String> {
    let state = app.state::<App>();
    let rel = update::check_latest()?;
    let available = update::is_newer(&rel.version, update::CURRENT);
    let mut memory = update::Memory::load(&state.update_file);
    memory.last_check = update::now_secs();
    memory.latest = rel.version.clone();
    memory.save(&state.update_file);
    *state.update_ready.lock().unwrap() = available.then(|| rel.version.clone());
    let _ = soft_item_sync(app, state.software_on.load(Ordering::SeqCst));
    if available {
        let _ = app.emit("update-available", serde_json::json!({ "version": rel.version }));
    }
    Ok(UpdateInfo { current: update::CURRENT.into(), latest: rel.version, available })
}

fn update_prompt(version: &str) -> String {
    format!(
        "Mouse Settings {version} is out (you have {}).\n\nInstall it now? The app closes, updates and opens \
         again by itself. The mouse uses its own profiles for those few seconds.",
        update::CURRENT
    )
}

/// The tray's update item: installs a version found earlier, or checks and says what it found.
fn update_from_tray(app: &AppHandle) {
    let state = app.state::<App>();
    if state.update_busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let ready = state.update_ready.lock().unwrap().clone();
    match ready {
        Some(version) => install_and_report(app, &version),
        None => match check_update(app) {
            Ok(info) if info.available => {
                if update::message(&update_prompt(&info.latest), true) {
                    install_and_report(app, &info.latest);
                }
            }
            Ok(info) => {
                update::message(&format!("You have the latest version ({}).", info.current), false);
            }
            Err(e) => {
                update::message(&e, false);
            }
        },
    }
    state.update_busy.store(false, Ordering::SeqCst);
}

/// At start: shows a version found earlier in the tray, and checks GitHub if the last
/// check was a day or more ago. Each new version is offered in a prompt once.
fn auto_check_update(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<App>();
        let memory = update::Memory::load(&state.update_file);
        if update::is_newer(&memory.latest, update::CURRENT) {
            *state.update_ready.lock().unwrap() = Some(memory.latest.clone());
            let _ = soft_item_sync(&app, state.software_on.load(Ordering::SeqCst));
        }
        update::clean_up();
        if !cfg!(windows) || !memory.due(update::now_secs()) {
            return;
        }
        // Let the app take the mouse first; a check is never urgent.
        std::thread::sleep(Duration::from_secs(20));
        if state.update_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(info) = check_update(&app) {
            let mut memory = update::Memory::load(&state.update_file);
            if info.available && memory.offered != info.latest {
                memory.offered = info.latest.clone();
                memory.save(&state.update_file);
                if update::message(&update_prompt(&info.latest), true) {
                    install_and_report(&app, &info.latest);
                }
            }
        }
        state.update_busy.store(false, Ordering::SeqCst);
    });
}

fn install_and_report(app: &AppHandle, version: &str) {
    if let Err(e) = install_update_now(app, version) {
        update::message(&format!("The update didn't install.\n\n{e}"), false);
    }
}

/// Downloads and checks the installer, hands the mouse back, runs the installer and quits
/// (the installer restarts the app). A copy that wasn't installed, or has no signing key,
/// opens the download page instead.
fn install_update_now(app: &AppHandle, version: &str) -> Result<(), String> {
    if !update::installed() || !update::has_signing_key() {
        return update::shell_open(update::PAGE, "");
    }
    let rel = update::Release { version: version.to_string() };
    let (path, sig) = update::fetch_installer(&rel)?;
    if !update::verify_file(&path, &sig) {
        return Err("The installer changed after it was checked, so it wasn't run.".into());
    }
    let state = app.state::<App>();
    // Give the mouse back before the installer closes the app, so it's never left diverted.
    // If that isn't confirmed, don't update: the app keeps running and keeps the mouse working.
    state.worker.install_after_handback(Duration::from_secs(3), move || update::run_installer(&path))?;
    app.exit(0);
    Ok(())
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)))
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let backups = data.join("backups");
            let store_path = data.join("software.json");
            let handle = app.handle().clone();
            let emit: Emit = Arc::new(move |name, payload| {
                let _ = handle.emit(name, payload);
            });
            // A settings file that can't be read leaves software mode off (with the reason as
            // its status) rather than starting empty and saving over it.
            let (store, note) = match Store::load(&store_path) {
                Ok(s) => (Some(s), None),
                Err(e) => (None, Some(e.to_string())),
            };
            let on = cfg!(windows) && store.as_ref().is_some_and(|s| s.software_mode);
            let soft = store.filter(|_| on).map(|store| {
                Soft::new(store_path.clone(), soft_backups(&backups), store, input::platform_sink(), emit.clone())
            });
            let state = App {
                worker: Worker::spawn(open_mouse, soft, note, Some(emit.clone())),
                backups,
                store_path,
                emit,
                software_on: Arc::new(AtomicBool::new(on)),
                update_file: data.join("update.json"),
                update_ready: Mutex::new(None),
                update_busy: AtomicBool::new(false),
                close_ok: AtomicBool::new(false),
                close_asked: AtomicU64::new(0),
            };
            app.manage(state);
            // Signing out or shutting down skips the normal exit: hand the mouse back then too.
            let ending = app.handle().clone();
            session_end::on_session_end(move || {
                let state = ending.state::<App>();
                let _ = state.worker.session_blocking(Duration::from_secs(3), |s| s.stop_software());
            });
            build_tray(app, on)?;
            auto_check_update(app.handle().clone());
            // Started by "Start with Windows": stay in the tray without making the window
            // (software mode keeps running). Otherwise open it.
            if !(on && autostart::started_hidden()) {
                show_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<App>();
                // Alt+F4 and the like: the page saves (or asks) first, then closes itself.
                if !state.close_ok.swap(false, Ordering::SeqCst) {
                    api.prevent_close();
                    ask_page_to_close(window.app_handle(), false);
                    return;
                }
                // In software mode the app must keep running: closing the window hides it.
                if state.software_on.load(Ordering::SeqCst) {
                    api.prevent_close();
                    hide_to_tray(window);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            mouse_info,
            read_profile,
            save_profile,
            set_onboard_mode,
            set_current_profile,
            list_backups,
            backup_all_profiles,
            restore_backup,
            list_macros,
            save_macro,
            delete_macro,
            list_macro_backups,
            restore_macro_backup,
            software_status,
            set_software_mode,
            set_profile_count,
            autostart_status,
            set_autostart,
            check_for_update,
            install_update,
            close_ack,
            allow_close,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Mouse Settings");

    app.run(|app, event| {
        // The window was closed to free memory: in software mode the app keeps running in
        // the tray (Quit asks with an exit code, which is let through).
        if let RunEvent::ExitRequested { api, code: None, .. } = &event {
            if app.state::<App>().software_on.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        if let RunEvent::Exit = event {
            // Give the mouse back to its onboard profiles before the process ends.
            let state = app.state::<App>();
            let _ = state.worker.session_blocking(Duration::from_secs(3), |s| s.stop_software());
        }
    });
}
