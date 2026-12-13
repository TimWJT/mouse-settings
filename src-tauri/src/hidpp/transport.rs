//! Raw 20-byte HID++ "long" reports in and out of the mouse.

use crate::error::Error;

pub const REPORT_LEN: usize = 20;
pub const REPORT_LEN_SHORT: usize = 7;
pub type Report = [u8; REPORT_LEN];

pub const LOGITECH_VID: u16 = 0x046D;
/// Wired G502 HERO (also sold as G502 SE HERO).
pub const G502_HERO_PID: u16 = 0xC08B;

/// Called from another thread whenever input from the mouse is ready to read.
pub type Waker = Box<dyn Fn() + Send>;

pub trait Transport: Send {
    fn write(&mut self, report: &Report) -> Result<(), Error>;
    /// Waits up to `timeout_ms` for one input report. `Ok(None)` means nothing arrived.
    fn read(&mut self, timeout_ms: i32) -> Result<Option<Report>, Error>;
    /// Asks to be told (by calling `waker`) when input arrives. Returns false if this
    /// transport can't, and must be polled with `read` instead.
    fn set_waker(&mut self, _waker: Waker) -> bool {
        false
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn write(&mut self, report: &Report) -> Result<(), Error> {
        (**self).write(report)
    }
    fn read(&mut self, timeout_ms: i32) -> Result<Option<Report>, Error> {
        (**self).read(timeout_ms)
    }
    fn set_waker(&mut self, waker: Waker) -> bool {
        (**self).set_waker(waker)
    }
}

/// What to try when the mouse is found but can't be opened.
#[cfg(target_os = "linux")]
const OPEN_HINT: &str = "Your user needs access to /dev/hidraw* (see the README's udev rule).";
#[cfg(not(target_os = "linux"))]
const OPEN_HINT: &str = "Close Logitech G Hub and try again.";

/// Opens the mouse's HID++ long-report interface (vendor usage page `0xFF00`, usage `0x0002`).
pub fn open_g502() -> Result<Box<dyn Transport>, Error> {
    use hidapi::HidApi;

    // Listing every USB device costs ~40 ms and software mode retries every 2 s while the
    // mouse is unplugged; a list of device names alone is far cheaper.
    if g502_plugged_in() == Some(false) {
        return Err(Error::NotFound("Plug in the mouse with its USB cable, then press Refresh.".into()));
    }

    let mut hid = HID.lock().unwrap_or_else(|e| e.into_inner());
    // Reconnecting (replug, wake from sleep, Refresh after an error): open the interface
    // found last time directly, skipping the ~40-80 ms list of every USB device.
    if let Some((api, Some(path))) = hid.as_ref() {
        if let Ok(t) = open_path(api, path) {
            return Ok(t);
        }
    }
    match hid.as_mut() {
        Some((api, _)) => api.refresh_devices(),
        None => HidApi::new().map(|api| *hid = Some((api, None))),
    }
    .map_err(|e| Error::NotFound(format!("USB HID is unavailable: {e}")))?;
    let (api, last) = hid.as_mut().expect("set above");
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == LOGITECH_VID
                && d.product_id() == G502_HERO_PID
                && d.usage_page() == 0xFF00
                && d.usage() == 0x0002
        })
        .ok_or_else(|| {
            #[cfg(target_os = "linux")]
            if api.device_list().any(|d| d.vendor_id() == LOGITECH_VID && d.product_id() == G502_HERO_PID) {
                return Error::NotFound(format!(
                    "Found the mouse but couldn't read its HID++ interface. {OPEN_HINT}"
                ));
            }
            Error::NotFound("Plug in the mouse with its USB cable, then press Refresh.".into())
        })?;
    let path = info.path().to_owned();
    let t = open_path(api, &path)
        .map_err(|e| Error::NotFound(format!("Found the mouse but couldn't open it ({e}). {OPEN_HINT}")))?;
    *last = Some(path);
    Ok(t)
}

/// One HID library handle for the app's life (it can only be set up once without a device
/// list), and the mouse's interface path from the last full search.
static HID: std::sync::Mutex<Option<(hidapi::HidApi, Option<std::ffi::CString>)>> = std::sync::Mutex::new(None);

/// Opens an interface path directly (no device list).
fn open_path(api: &hidapi::HidApi, path: &std::ffi::CStr) -> Result<Box<dyn Transport>, hidapi::HidError> {
    let device = api.open_path(path)?;
    // Windows: a second handle to the same interface gets its own copy of every input
    // report. A thread reads it and hands reports over the moment they arrive, so the
    // USB worker can sleep until there's something to do instead of polling.
    #[cfg(windows)]
    if let Ok(reader) = api.open_path(path) {
        return Ok(Box::new(ThreadedTransport::new(device, reader)));
    }
    Ok(Box::new(HidapiTransport { device }))
}

/// Whether Windows lists a G502 HID interface right now (`None`: couldn't ask).
#[cfg(windows)]
pub fn g502_plugged_in() -> Option<bool> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        CR_BUFFER_SMALL, CR_SUCCESS,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;

    // The list can grow between the two calls; try again then.
    for _ in 0..3 {
        let mut len = 0u32;
        // SAFETY: plain out-parameter call with a static GUID.
        let r = unsafe {
            CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVINTERFACE_HID, std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT)
        };
        if r != CR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        // SAFETY: `buf` holds `len` UTF-16 units, as the call is told.
        let r = unsafe {
            CM_Get_Device_Interface_ListW(&GUID_DEVINTERFACE_HID, std::ptr::null(), buf.as_mut_ptr(), len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT)
        };
        if r == CR_BUFFER_SMALL {
            continue;
        }
        if r != CR_SUCCESS {
            return None;
        }
        let names = String::from_utf16_lossy(&buf).to_ascii_lowercase();
        return Some(names.contains(&format!("vid_{LOGITECH_VID:04x}&pid_{G502_HERO_PID:04x}")));
    }
    None
}

#[cfg(not(windows))]
pub fn g502_plugged_in() -> Option<bool> {
    None
}

struct HidapiTransport {
    device: hidapi::HidDevice,
}

fn write_report(device: &hidapi::HidDevice, report: &Report) -> Result<(), Error> {
    let written = device.write(report).map_err(|e| Error::Connection(format!("write failed: {e}")))?;
    if written < REPORT_LEN {
        return Err(Error::Connection(format!("short write ({written} of {REPORT_LEN} bytes)")));
    }
    Ok(())
}

fn read_report(device: &hidapi::HidDevice, timeout_ms: i32) -> Result<Option<Report>, Error> {
    let mut buf = [0u8; REPORT_LEN];
    let n = device
        .read_timeout(&mut buf, timeout_ms)
        .map_err(|e| Error::Connection(format!("read failed: {e}")))?;
    Ok((n == REPORT_LEN || n == REPORT_LEN_SHORT).then_some(buf))
}

/// Writes on one handle; a reader thread owns a second handle and passes input on.
#[cfg(windows)]
struct ThreadedTransport {
    device: hidapi::HidDevice,
    reports: std::sync::mpsc::Receiver<Result<Report, Error>>,
    waker: std::sync::Arc<std::sync::Mutex<Option<Waker>>>,
}

#[cfg(windows)]
impl ThreadedTransport {
    /// How often the reader thread checks it's still wanted while nothing arrives.
    const CHECK_MS: i32 = 250;

    fn new(device: hidapi::HidDevice, reader: hidapi::HidDevice) -> Self {
        use std::sync::{mpsc, Arc, Mutex};
        let (tx, reports) = mpsc::channel::<Result<Report, Error>>();
        let waker: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
        let wake = waker.clone();
        let _ = std::thread::Builder::new().name("g502-read".into()).spawn(move || {
            let notify = || {
                if let Some(w) = wake.lock().ok().as_deref().and_then(Option::as_ref) {
                    w();
                }
            };
            loop {
                match read_report(&reader, Self::CHECK_MS) {
                    Ok(Some(r)) => {
                        if tx.send(Ok(r)).is_err() {
                            return;
                        }
                        notify();
                    }
                    // Nothing yet: stop once the connection was dropped (the receiver is gone).
                    Ok(None) => {
                        if Arc::strong_count(&wake) == 1 {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        notify();
                        return;
                    }
                }
            }
        });
        ThreadedTransport { device, reports, waker }
    }
}

#[cfg(windows)]
impl Transport for ThreadedTransport {
    fn write(&mut self, report: &Report) -> Result<(), Error> {
        write_report(&self.device, report)
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Option<Report>, Error> {
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
        let gone = || Error::Connection("the mouse's read thread stopped".into());
        let got = if timeout_ms <= 0 {
            match self.reports.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return Err(gone()),
            }
        } else {
            match self.reports.recv_timeout(std::time::Duration::from_millis(timeout_ms as u64)) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Err(gone()),
            }
        };
        got.transpose()
    }

    fn set_waker(&mut self, waker: Waker) -> bool {
        if let Ok(mut w) = self.waker.lock() {
            *w = Some(waker);
        }
        true
    }
}

impl Transport for HidapiTransport {
    fn write(&mut self, report: &Report) -> Result<(), Error> {
        write_report(&self.device, report)
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Option<Report>, Error> {
        read_report(&self.device, timeout_ms)
    }
}
