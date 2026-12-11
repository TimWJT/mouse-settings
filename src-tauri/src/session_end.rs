//! Windows: gives the mouse back when the user signs out or shuts down. Windows ends the
//! process right after `WM_ENDSESSION` without Tauri's normal exit, which would otherwise
//! leave the mouse in host mode with its buttons diverted until the next start or a replug.
//!
//! Only top-level windows get the end-of-session broadcast, so a hidden one is made on its
//! own thread.

#[cfg(windows)]
pub fn on_session_end(f: impl Fn() + Send + Sync + 'static) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, TranslateMessage, MSG,
        WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
    };

    static HANDLER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    if HANDLER.set(Box::new(f)).is_err() {
        return;
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_QUERYENDSESSION => 1,
            // wparam != 0: the session really is ending (not cancelled).
            WM_ENDSESSION if wparam != 0 => {
                if let Some(f) = HANDLER.get() {
                    f();
                }
                0
            }
            // SAFETY: default handling for every other message.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    let _ = std::thread::Builder::new().name("session-end".into()).spawn(|| {
        let class: Vec<u16> = "MouseSettingsSessionEnd\0".encode_utf16().collect();
        // SAFETY: plain Win32 window setup; `class` outlives the calls that read it, and the
        // window lives (hidden) for the rest of the process on this thread.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&wc) == 0 {
                return;
            }
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn on_session_end(_f: impl Fn() + Send + Sync + 'static) {}
