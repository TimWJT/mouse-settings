// The desktop app's API: one function per Rust command in src-tauri/src/main.rs.
// Argument names are the Rust names in camelCase (Tauri's rule), e.g. `macro_def` -> `macroDef`.
// Errors are never swallowed: the page must show the backend's refusals.
// tests/api-contract.test.mjs checks every call here against main.rs.

export function makeLiveApi(invoke) {
  return {
    mouseInfo: () => invoke('mouse_info'),
    readProfile: (address, session) => invoke('read_profile', { address, session }),
    // Use the session that loaded the draft, even after a tray switch.
    saveProfile: (address, base, settings, session) => invoke('save_profile', { address, base, settings, session: session ?? null }),
    setOnboardMode: (onboard, session) => invoke('set_onboard_mode', { onboard, session }),
    setCurrentProfile: (address, session) => invoke('set_current_profile', { address, session }),
    listBackups: session => invoke('list_backups', { session }),
    restoreBackup: (file, session) => invoke('restore_backup', { file, session: session ?? null }),
    listMacros: session => invoke('list_macros', { session }),
    /** `macro.id` is null for a new macro; returns the macro as stored, with its id (its sector). */
    saveMacro: (macro, session) => invoke('save_macro', { macroDef: macro, session: session ?? null }),
    deleteMacro: (id, session) => invoke('delete_macro', { id, session: session ?? null }),
    listMacroBackups: session => invoke('list_macro_backups', { session }),
    restoreMacroBackup: (file, session) => invoke('restore_macro_backup', { file, session: session ?? null }),
    /** Software mode: `{ enabled, armed, lastError, supported, session }`. */
    softwareStatus: () => invoke('software_status'),
    /** Turns software mode on/off (off = the mouse runs its onboard profiles). Returns the status. */
    setSoftwareMode: (enabled, session) => invoke('set_software_mode', { enabled, session }),
    /** Software mode: how many of profiles 1–5 are in use. */
    setProfileCount: (count, session) => invoke('set_profile_count', { count, session }),
    /** Backs up every profile in use in one go; returns the backup file names. */
    backupAllProfiles: session => invoke('backup_all_profiles', { session }),
    /** Windows: whether the app starts (hidden in the tray) at sign-in. */
    autostartStatus: () => invoke('autostart_status'),
    /** Turns "Start with Windows" on/off; returns the new state. */
    setAutostart: enabled => invoke('set_autostart', { enabled }),
    /** Windows: asks GitHub for a newer version. `{ current, latest, available }`. */
    checkForUpdate: () => invoke('check_for_update'),
    /** Installs the version the last check found (the app closes and reopens). Rejects with the reason if it can't. */
    installUpdate: () => invoke('install_update'),
    /** Answers the app's `close-requested` at once (it then waits for `allowClose`). */
    closeAck: () => invoke('close_ack'),
    /** Edits saved (or discarded): closes the window, or quits the app if `quit`. */
    allowClose: quit => invoke('allow_close', { quit: Boolean(quit) }),
  };
}
