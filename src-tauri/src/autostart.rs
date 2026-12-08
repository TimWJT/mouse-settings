//! "Start with Windows": a value under the current user's `Run` key that starts the app
//! hidden in the tray (`--hidden`). Per-user, no admin needed. Other systems: not offered.

use crate::error::Error;

/// Command-line flag the `Run` entry passes, so the app starts without showing its window.
pub const HIDDEN_FLAG: &str = "--hidden";

#[cfg(windows)]
mod imp {
    use super::HIDDEN_FLAG;
    use crate::error::Error;
    use windows_sys::Win32::System::Registry::*;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "Mouse Settings";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn open(write: bool) -> Result<HKEY, Error> {
        let mut key: HKEY = std::ptr::null_mut();
        let access = if write { KEY_SET_VALUE | KEY_QUERY_VALUE } else { KEY_QUERY_VALUE };
        // SAFETY: valid null-terminated path and out pointer.
        let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, access, &mut key) };
        if r != 0 {
            return Err(Error::Refused(format!("couldn't open the Windows startup list (error {r})")));
        }
        Ok(key)
    }

    /// What the entry should hold: this exe, quoted, plus the hidden flag.
    fn command() -> Result<String, Error> {
        let exe = std::env::current_exe().map_err(|e| Error::Refused(format!("couldn't find the app's own file ({e})")))?;
        Ok(format!("\"{}\" {HIDDEN_FLAG}", exe.display()))
    }

    fn read(key: HKEY) -> Option<String> {
        let name = wide(VALUE);
        let mut len: u32 = 0;
        // SAFETY: size query with null buffer.
        let r = unsafe { RegQueryValueExW(key, name.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), &mut len) };
        if r != 0 || len == 0 {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        // SAFETY: buffer is `len` bytes.
        let r = unsafe {
            RegQueryValueExW(key, name.as_ptr(), std::ptr::null(), std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
        };
        if r != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    pub fn enabled() -> bool {
        let Ok(key) = open(false) else { return false };
        let on = matches!((read(key), command()), (Some(v), Ok(c)) if v.eq_ignore_ascii_case(&c));
        // SAFETY: key was opened above.
        unsafe { RegCloseKey(key) };
        on
    }

    pub fn set(on: bool) -> Result<(), Error> {
        let key = open(true)?;
        let name = wide(VALUE);
        let r = if on {
            let data = wide(&command()?);
            // SAFETY: data is a null-terminated UTF-16 string of the length given in bytes.
            unsafe { RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) }
        } else {
            // SAFETY: valid key and name. A missing value counts as done.
            match unsafe { RegDeleteValueW(key, name.as_ptr()) } {
                2 => 0, // ERROR_FILE_NOT_FOUND
                r => r,
            }
        };
        // SAFETY: key was opened above.
        unsafe { RegCloseKey(key) };
        if r != 0 {
            return Err(Error::Refused(format!("couldn't change the Windows startup list (error {r})")));
        }
        Ok(())
    }
}

/// Whether the app starts with Windows (pointing at this copy of the app).
pub fn enabled() -> bool {
    #[cfg(windows)]
    return imp::enabled();
    #[cfg(not(windows))]
    return false;
}

pub fn set(on: bool) -> Result<(), Error> {
    #[cfg(windows)]
    return imp::set(on);
    #[cfg(not(windows))]
    {
        let _ = on;
        Err(Error::Refused("starting with the computer only works on Windows for now".into()))
    }
}

/// True when this run was started by the startup entry.
pub fn started_hidden() -> bool {
    std::env::args().any(|a| a == HIDDEN_FLAG)
}
