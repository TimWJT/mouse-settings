//! Checking GitHub for a newer release, and installing it when asked (Windows).
//!
//! Ported from Screen Recorder's `update.rs`. Uses the plain `/releases/latest` redirect
//! rather than GitHub's JSON API (rate-limited to 60 requests/hour per IP). Installers are
//! only run if their ECDSA P-256 signature (`<installer>.sig`, made by the release workflow
//! with `tools/sign-release.ps1`) matches the public key built in from `assets/update-key.pub`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Public half of the release signing key (P-256 X||Y hex), made by `tools/make-signing-key.ps1`.
const SIGNING_KEY: &str = include_str!("../../assets/update-key.pub");

/// Redirects to the newest published release, `.../releases/tag/v1.2.3`.
pub const PAGE: &str = "https://github.com/TimWJT/mouse-settings/releases/latest";

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// How often the app checks by itself.
pub const AUTO_CHECK_EVERY_SECS: u64 = 24 * 3600;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// e.g. `"2.3.1"`
    pub version: String,
}

impl Release {
    pub fn setup_url(&self) -> String {
        let v = &self.version;
        format!("https://github.com/TimWJT/mouse-settings/releases/download/v{v}/Mouse.Settings_{v}_x64-setup.exe")
    }
}

/// What the app remembers between runs (`update.json` in its data folder).
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Memory {
    /// Unix seconds of the last check that reached GitHub.
    pub last_check: u64,
    /// The newest version GitHub had at the last check (shown in the tray until installed).
    pub latest: String,
    /// The newest version already offered in a prompt, so each version is offered once.
    pub offered: String,
}

impl Memory {
    pub fn load(path: &Path) -> Memory {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn due(&self, now: u64) -> bool {
        now.saturating_sub(self.last_check) >= AUTO_CHECK_EVERY_SECS
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// True if a release signing key was built into this copy.
pub fn has_signing_key() -> bool {
    from_hex::<64>(SIGNING_KEY).is_some()
}

/// Check GitHub for the latest published release.
pub fn check_latest() -> Result<Release, String> {
    get(PAGE, false).and_then(|r| match r.location.as_deref().and_then(release_from_url) {
        Some(rel) => Ok(rel),
        None if (300..400).contains(&r.status) => Err("There are no releases yet.".into()),
        None => Err(format!("GitHub gave an unexpected answer (HTTP {}). Check your connection.", r.status)),
    })
}

/// Download `rel`'s installer to `%TEMP%` and verify its signature.
pub fn fetch_installer(rel: &Release) -> Result<(PathBuf, Vec<u8>), String> {
    if !has_signing_key() {
        return Err("This copy has no update signing key; download the new version from GitHub.".into());
    }
    let r = get(&rel.setup_url(), true)?;
    if r.status != 200 {
        return Err(format!("GitHub has no installer for {} (HTTP {}).", rel.version, r.status));
    }
    let sig = get(&format!("{}.sig", rel.setup_url()), true)?;
    if sig.status != 200 {
        return Err(format!(
            "GitHub has no signature for the {} installer (HTTP {}), so it can't be checked.",
            rel.version, sig.status
        ));
    }
    if !signed(SIGNING_KEY, &r.body, &sig.body) {
        return Err("The downloaded installer failed its signature check, so it wasn't run.".into());
    }
    let path = std::env::temp_dir().join(format!("MouseSettings_{}_x64-setup.exe", rel.version));
    std::fs::write(&path, r.body).map_err(|e| format!("Could not save the installer: {e}"))?;
    Ok((path, sig.body))
}

/// Re-check an installer file on disk right before running it.
pub fn verify_file(path: &Path, sig: &[u8]) -> bool {
    std::fs::read(path).ok().is_some_and(|data| signed(SIGNING_KEY, &data, sig))
}

/// Delete installers left behind by earlier updates.
pub fn clean_up() {
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("MouseSettings_") && name.ends_with("_x64-setup.exe") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Is `latest` ("2.3.1") newer than `current`?
pub fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        let mut parts: Vec<u64> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        while parts.last() == Some(&0) {
            parts.pop();
        }
        parts
    };
    parse(latest) > parse(current)
}

/// Installed by the NSIS installer (rather than a dev build or a loose exe)?
pub fn installed() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join("uninstall.exe")))
        .is_some_and(|p| p.exists())
}

/// Starts the installer with a progress bar only (`/P`), as an update (`/UPDATE`), and
/// starting the app again when done (`/R`), the flags Tauri's own updater uses.
#[cfg(windows)]
pub fn run_installer(path: &Path) -> Result<(), String> {
    shell_open(&path.to_string_lossy(), "/P /UPDATE /R")
}

/// Opens a web page (or file) the way double-clicking it would.
#[cfg(windows)]
pub fn shell_open(target: &str, params: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (op, file, args) = (wide("open"), wide(target), wide(params));
    // SAFETY: all strings are NUL-terminated and outlive the call.
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), args.as_ptr(), std::ptr::null(), SW_SHOWNORMAL)
    };
    if r as isize > 32 {
        Ok(())
    } else {
        Err(format!("Windows couldn't open it (error {}).", r as isize))
    }
}

#[cfg(not(windows))]
pub fn run_installer(_path: &Path) -> Result<(), String> {
    Err("Updates install by themselves on Windows only.".into())
}

#[cfg(not(windows))]
pub fn shell_open(_target: &str, _params: &str) -> Result<(), String> {
    Err("Open the releases page in your browser.".into())
}

/// A plain Windows message box. `yes_no` asks a question; returns true for Yes (or OK).
#[cfg(windows)]
pub fn message(text: &str, yes_no: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDOK, IDYES, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };
    let (text, title) = (wide(text), wide("Mouse Settings"));
    let style = MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST | if yes_no { MB_YESNO } else { MB_OK };
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let r = unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), style) };
    r == IDYES || r == IDOK
}

#[cfg(not(windows))]
pub fn message(_text: &str, _yes_no: bool) -> bool {
    false
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
fn signed(key: &str, data: &[u8], sig: &[u8]) -> bool {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptDestroyKey, BCryptHash, BCryptImportKeyPair, BCryptVerifySignature, BCRYPT_ECCPUBLIC_BLOB,
        BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
    };
    let (Some(key), Some(sig)) = (from_hex::<64>(key), from_hex::<64>(&String::from_utf8_lossy(sig))) else {
        return false;
    };
    let mut hash = [0u8; 32];
    // SAFETY: every buffer is passed with its own length; the key handle is destroyed after use.
    unsafe {
        if BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, hash.as_mut_ptr(), 32) < 0 {
            return false;
        }
        let blob: Vec<u8> = [BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes(), 32u32.to_le_bytes()]
            .concat()
            .into_iter()
            .chain(key)
            .collect();
        let mut handle: BCRYPT_KEY_HANDLE = std::ptr::null_mut();
        if BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            std::ptr::null_mut(),
            BCRYPT_ECCPUBLIC_BLOB,
            &mut handle,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        ) < 0
        {
            return false;
        }
        let ok = BCryptVerifySignature(handle, std::ptr::null(), hash.as_ptr(), 32, sig.as_ptr(), 64, 0) >= 0;
        BCryptDestroyKey(handle);
        ok
    }
}

#[cfg(not(windows))]
fn signed(_key: &str, _data: &[u8], _sig: &[u8]) -> bool {
    false
}

fn from_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim().as_bytes();
    if s.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (o, pair) in out.iter_mut().zip(s.chunks(2)) {
        *o = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn release_from_url(url: &str) -> Option<Release> {
    let (_, tag) = url.rsplit_once("/releases/tag/")?;
    let version = tag.strip_prefix('v')?;
    let ok = !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.');
    ok.then(|| Release { version: version.to_string() })
}

struct Response {
    status: u32,
    location: Option<String>,
    body: Vec<u8>,
}

#[cfg(windows)]
struct Handle(*mut std::ffi::c_void);

#[cfg(windows)]
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP gave us, closed once.
        unsafe {
            windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
        }
    }
}

const MAX_BODY: usize = 64 << 20;

#[cfg(windows)]
fn get(url: &str, follow_redirects: bool) -> Result<Response, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let fail = |what: &str| format!("Could not reach GitHub ({what}). Check your internet connection.");
    let rest = url.strip_prefix("https://").ok_or_else(|| fail("bad address"))?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let agent = wide(&format!("MouseSettings/{CURRENT}"));
    let (host, path, verb) = (wide(host), wide(path), wide("GET"));
    // SAFETY: plain WinHTTP calls; every string is NUL-terminated and outlives the handles,
    // every buffer is passed with its length, and handles are closed by `Handle`.
    unsafe {
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(fail("no session"));
        }
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let conn = Handle(WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if conn.0.is_null() {
            return Err(fail("no connection"));
        }
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(fail("no request"));
        }
        if !follow_redirects {
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            WinHttpSetOption(req.0, WINHTTP_OPTION_REDIRECT_POLICY, never.as_ptr().cast(), 4);
        }
        if WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0 {
            return Err(fail("send failed"));
        }
        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0 {
            return Err(fail("no response"));
        }
        let mut status = 0u32;
        let mut len = 4u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut len,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(fail("no status"));
        }
        let mut loc = [0u16; 1024];
        let mut len = (loc.len() * 2) as u32;
        let location = (WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            loc.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
        ) != 0)
            .then(|| {
                let slice = &loc[..len as usize / 2];
                let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                String::from_utf16_lossy(&slice[..end])
            });
        if status >= 400 && status != 404 {
            return Err(fail(&format!("HTTP {status}")));
        }
        let mut body = Vec::new();
        if follow_redirects {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut n = 0u32;
                if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                    return Err(fail("download cut off"));
                }
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..n as usize]);
                if body.len() > MAX_BODY {
                    return Err("The download is far bigger than an installer should be, so it was stopped.".into());
                }
            }
        }
        Ok(Response { status, location, body })
    }
}

#[cfg(not(windows))]
fn get(_url: &str, _follow_redirects: bool) -> Result<Response, String> {
    let _ = MAX_BODY;
    Err("Checking for updates works on Windows only for now.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("2.3.1", "2.3.0"));
        assert!(is_newer("2.10.0", "2.9.9"));
        assert!(!is_newer("2.3.0", "2.3.0"));
        assert!(!is_newer("2.3", "2.3.0"));
        assert!(!is_newer("2.2.9", "2.3.0"));
    }

    #[cfg(windows)]
    #[test]
    fn checks_signatures() {
        // Test vector from Screen Recorder (any P-256 key works the same).
        let key = "8dd650ebbd6abe6e8d7bf463f075cb43e19ddc4485a1626bd476e05c050819d7835b0ce4c29f08e213588333480c8d0029266d71c407ea610619c04176dad8de";
        let sig = "3aba341eab8169e757d193290af36a60c5832af0c440e3a270cbacad43728457f579042761dfa4228cf9e2783203f72d282d5e4f1673107cad560503a5457aef";
        assert!(signed(key, b"abc", sig.as_bytes()));
        assert!(signed(key, b"abc", format!("{}\n", sig.to_uppercase()).as_bytes()));
        assert!(!signed(key, b"abd", sig.as_bytes()));
        assert!(!signed(key, b"abc", b""));
    }

    #[test]
    fn built_in_key_is_valid() {
        assert!(has_signing_key(), "assets/update-key.pub is missing or malformed");
    }

    #[test]
    fn reads_release_redirect() {
        let r = release_from_url("https://github.com/TimWJT/mouse-settings/releases/tag/v2.3.1").unwrap();
        assert_eq!(r.version, "2.3.1");
        assert_eq!(
            r.setup_url(),
            "https://github.com/TimWJT/mouse-settings/releases/download/v2.3.1/Mouse.Settings_2.3.1_x64-setup.exe"
        );
        assert_eq!(release_from_url("https://github.com/TimWJT/mouse-settings/releases"), None);
        assert_eq!(release_from_url("https://github.com/TimWJT/mouse-settings/releases/tag/v2.3/../x"), None);
    }

    /// Reaches the real GitHub: `cargo test real_github -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_github_latest_release() {
        let rel = check_latest().unwrap();
        assert!(!is_newer(&rel.version, "2.3.0") || rel.version.starts_with('2'), "{}", rel.version);
        eprintln!("latest on GitHub: {}", rel.version);
    }

    /// Checks an installer signed by `tools/sign-release.ps1` with the real key:
    /// `UPDATE_TEST_FILE=<installer> cargo test real_signed_file -- --ignored`.
    #[test]
    #[ignore]
    fn real_signed_file() {
        let file = PathBuf::from(std::env::var("UPDATE_TEST_FILE").expect("set UPDATE_TEST_FILE"));
        let sig_name = format!("{}.sig", file.file_name().unwrap().to_string_lossy().replace(' ', "."));
        let sig = std::fs::read(file.with_file_name(sig_name)).unwrap();
        assert!(verify_file(&file, &sig));
        let mut tampered = std::fs::read(&file).unwrap();
        tampered[1000] ^= 1;
        assert!(!signed(SIGNING_KEY, &tampered, &sig));
    }

    #[test]
    fn checks_once_a_day() {
        let m = Memory { last_check: 1_000_000, ..Memory::default() };
        assert!(!m.due(1_000_000 + 3600));
        assert!(m.due(1_000_000 + AUTO_CHECK_EVERY_SECS));
        assert!(Memory::default().due(now_secs()));
    }
}
