// The desktop app's API: one function per Rust command in src-tauri/src/main.rs.
// Argument names are the Rust names in camelCase (Tauri's rule), e.g. `macro_def` -> `macroDef`.
// Errors are never swallowed: the page must show the backend's refusals.
// tests/api-contract.test.mjs checks every call here against main.rs.

export function makeLiveApi(invoke) {
  return {
    mouseInfo: () => invoke('mouse_info'),
    readProfile: address => invoke('read_profile', { address }),
    // `session` on a change: the software-mode run the page loaded (`softwareStatus().session`,
    // 0 = off). The app refuses the change, writing nothing, if the mode was switched since.
    saveProfile: (address, base, settings, session) => invoke('save_profile', { address, base, settings, session: session ?? null }),
    setOnboardMode: onboard => invoke('set_onboard_mode', { onboard }),
    setCurrentProfile: address => invoke('set_current_profile', { address }),
    listBackups: () => invoke('list_backups'),
    restoreBackup: (file, session) => invoke('restore_backup', { file, session: session ?? null }),
    listMacros: () => invoke('list_macros'),
    /** `macro.id` is null for a new macro; returns the macro as stored, with its id (its sector). */
    saveMacro: (macro, session) => invoke('save_macro', { macroDef: macro, session: session ?? null }),
    deleteMacro: (id, session) => invoke('delete_macro', { id, session: session ?? null }),
    listMacroBackups: () => invoke('list_macro_backups'),
    restoreMacroBackup: (file, session) => invoke('restore_macro_backup', { file, session: session ?? null }),
    /** Software mode: `{ enabled, armed, lastError, supported, session }` (session 0 = off). */
    softwareStatus: () => invoke('software_status'),
    /** Turns software mode on/off (off = the mouse runs its onboard profiles). Returns the status. */
    setSoftwareMode: enabled => invoke('set_software_mode', { enabled }),
    /** Software mode: how many of profiles 1–5 are in use. */
    setProfileCount: count => invoke('set_profile_count', { count }),
    /** Backs up every profile in use in one go; returns the backup file names. */
    backupAllProfiles: () => invoke('backup_all_profiles'),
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
