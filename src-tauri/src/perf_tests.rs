//! Speed checks: how many USB round trips (HID++ requests) each common job costs. On the
//! real G502 one round trip takes about 2 ms, so these counts are the app's wait times.
//! `cargo test perf_ -- --nocapture` prints them.

use crate::device::Mouse;
use crate::error::Error;
use crate::hidpp::{Report, Transport};
use crate::macros::Macro;
use crate::mock::MockMouse;
use crate::profile::PROFILE_LEN;

/// Counts requests sent to the simulated mouse.
struct Counted {
    inner: MockMouse,
    writes: usize,
}

impl Transport for Counted {
    fn write(&mut self, r: &Report) -> Result<(), Error> {
        self.writes += 1;
        self.inner.write(r)
    }
    fn read(&mut self, t: i32) -> Result<Option<Report>, Error> {
        self.inner.read(t)
    }
}

/// Like the real G502: every macro sector above the profiles can be read, and is empty.
fn real_like() -> Mouse<Counted> {
    let mut sim = MockMouse::new();
    for s in 6..16 {
        sim.sectors.insert(s, vec![0xFF; PROFILE_LEN]);
    }
    Mouse::new(Counted { inner: sim, writes: 0 })
}

fn trips(m: &mut Mouse<Counted>) -> usize {
    std::mem::take(&mut m.hidpp.transport_mut().writes)
}

fn sample_macro() -> Macro {
    crate::macros::tests::ctrl_c()
}

/// Round trips for the page's first load in onboard mode: info, macros, then the profile.
pub fn page_load_trips() -> usize {
    let mut m = real_like();
    let info = m.info().unwrap();
    m.list_macros().unwrap();
    m.read_profile(info.current_profile).unwrap();
    trips(&mut m)
}

#[test]
fn perf_report() {
    let mut m = real_like();
    m.info().unwrap();
    let info = trips(&mut m);
    m.info().unwrap();
    let refresh = trips(&mut m);
    m.list_macros().unwrap();
    let list = trips(&mut m);
    m.read_profile(1).unwrap();
    let read = trips(&mut m);
    let base = m.read_profile(1).unwrap().settings();
    trips(&mut m);
    let mut wanted = base.clone();
    wanted.dpi_stages[0] = if wanted.dpi_stages[0] == 800 { 1600 } else { 800 };
    m.save_settings(1, &base, &wanted, |_| Ok("b".into())).unwrap();
    let save = trips(&mut m);
    m.save_macro(&sample_macro(), |_, _| Ok("b".into())).unwrap();
    let save_macro = trips(&mut m);
    eprintln!(
        "round trips: info {info}, refresh {refresh}, list_macros {list}, read_profile {read}, save_profile {save}, save_macro {save_macro}, page load {}",
        page_load_trips()
    );
    // Before 2026-12-11: page load 221, info 27, list_macros 178.
    assert!(page_load_trips() <= 40, "page load got slower");
    assert!(refresh <= 4, "Refresh got slower");
    assert!(list <= 12, "listing macros got slower");
}

/// The short directory read gives the same slots as the full one when the list runs past
/// the first 16 bytes (the real G502 has 5 profiles plus factory ones).
#[test]
fn quick_directory_matches_full_read() {
    use crate::device::parse_directory;
    use crate::profile::crc16;
    let mut m = real_like();
    let mut dir = vec![0xFF; PROFILE_LEN];
    let entries: [[u8; 4]; 7] =
        [[0, 1, 1, 0], [0, 2, 1, 0], [0, 3, 0, 0], [0, 4, 1, 0], [0, 5, 0, 0], [1, 1, 1, 0], [1, 2, 1, 0]];
    for (i, e) in entries.iter().enumerate() {
        dir[i * 4..i * 4 + 4].copy_from_slice(e);
    }
    let crc = crc16(&dir[..PROFILE_LEN - 2]);
    dir[PROFILE_LEN - 2..].copy_from_slice(&crc.to_be_bytes());
    m.hidpp.transport_mut().inner.sectors.insert(0, dir.clone());
    let info = m.info().unwrap();
    assert_eq!(info.slots, parse_directory(&dir));
    assert_eq!(info.slots.len(), 7);
}

#[test]
#[ignore]
fn perf_settings_file_save() {
    let dir = std::env::temp_dir().join("ms-perf");
    let path = dir.join("software.json");
    let store: crate::software::Store = serde_json::from_value(serde_json::json!({
        "softwareMode": true, "profileCount": 5, "active": 1,
        "profiles": { "1": "00".repeat(256), "2": "00".repeat(256), "3": "00".repeat(256), "4": "00".repeat(256), "5": "00".repeat(256) },
        "macros": []
    })).unwrap();
    store.save(&path).unwrap();
    let t = std::time::Instant::now();
    for _ in 0..50 { store.save(&path).unwrap(); }
    eprintln!("settings file save: {:.2} ms each, {} bytes", t.elapsed().as_secs_f64() * 1000.0 / 50.0, std::fs::metadata(&path).unwrap().len());
}

#[test]
#[ignore]
fn perf_find_mouse() {
    use std::time::Instant;
    let t = Instant::now();
    let _ = crate::hidpp::transport::open_g502();
    let open = t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    for _ in 0..10 {
        let _ = crate::hidpp::transport::g502_plugged_in();
    }
    let quick = t.elapsed().as_secs_f64() * 100.0;
    // The path is known now: a reconnect skips the device list.
    let t = Instant::now();
    let again = crate::hidpp::transport::open_g502().is_ok();
    let reopen = t.elapsed().as_secs_f64() * 1000.0;
    eprintln!("reconnect (known path) {reopen:.1} ms, opened: {again}");
    eprintln!("plugged-in check {quick:.2} ms (says {:?}); full open {open:.1} ms", crate::hidpp::transport::g502_plugged_in());
}

/// Real mouse, software mode armed: how long page commands wait for the USB worker, with
/// the reader thread waking it (now) and with polling (before). Close the app first.
/// `cargo test perf_real_worker -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_real_worker() {
    use crate::hidpp::Waker;
    use crate::worker::Worker;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    struct Polled(Box<dyn Transport>);
    impl Transport for Polled {
        fn write(&mut self, r: &Report) -> Result<(), Error> {
            self.0.write(r)
        }
        fn read(&mut self, t: i32) -> Result<Option<Report>, Error> {
            self.0.read(t)
        }
        fn set_waker(&mut self, _: Waker) -> bool {
            false
        }
    }
    fn woken() -> Result<Box<dyn Transport>, Error> {
        crate::hidpp::transport::open_g502()
    }
    fn polled() -> Result<Box<dyn Transport>, Error> {
        Ok(Box::new(Polled(crate::hidpp::transport::open_g502()?)))
    }

    for (name, open) in [("polling (before)", polled as crate::worker::Opener), ("woken (now)", woken)] {
        let dir = std::env::temp_dir().join(format!("ms-perf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let soft = crate::software::Soft::new(
            dir.join("software.json"),
            dir.join("backups"),
            crate::software::Store::default(),
            Arc::new(crate::input::NoInput),
            Arc::new(|_: &str, _| {}),
        );
        let worker = Worker::spawn(open, Some(soft), None, None);
        let mut waits = Vec::new();
        tauri::async_runtime::block_on(async {
            assert!(worker.session(|s| Ok(s.soft.as_ref().unwrap().armed)).await.unwrap(), "software mode armed");
            for i in 0..40u64 {
                std::thread::sleep(Duration::from_millis(23 + i % 7));
                let t = Instant::now();
                worker.session(|_| Ok(())).await.unwrap();
                waits.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            worker.session(|s| s.stop_software()).await.unwrap();
        });
        drop(worker);
        let avg = waits.iter().sum::<f64>() / waits.len() as f64;
        let max = waits.iter().cloned().fold(0.0, f64::max);
        eprintln!("{name}: a page command waits {avg:.2} ms on average, {max:.2} ms at most");
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Software mode in control: what opening the page costs (info, macros, profile).
#[test]
fn perf_software_page_load() {
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!("ms-perf-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut soft = crate::software::Soft::new(
        dir.join("software.json"),
        dir.join("backups"),
        crate::software::Store::default(),
        Arc::new(crate::input::NoInput),
        Arc::new(|_: &str, _| {}),
    );
    let mut m = real_like();
    soft.arm(&mut m).unwrap();
    m.fixed_info().unwrap(); // the worker does this right after arming
    trips(&mut m);
    let mut info = m.fixed_info().unwrap();
    soft.overlay(&mut info);
    soft.list_macros();
    soft.read_profile(info.current_profile).unwrap();
    let page = trips(&mut m);
    eprintln!("round trips: software-mode page load {page} (was 5 before 2026-12-13)");
    assert_eq!(page, 0, "opening the page in software mode should need no USB");
    assert!(!info.slots.is_empty() && info.current_profile != 0, "software mode fills in profiles");
}

#[test]
fn perf_arm() {
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!("ms-perf-arm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut soft = crate::software::Soft::new(
        dir.join("software.json"),
        dir.join("backups"),
        crate::software::Store::default(),
        Arc::new(crate::input::NoInput),
        Arc::new(|_: &str, _| {}),
    );
    let mut m = real_like();
    soft.arm(&mut m).unwrap();
    let first = trips(&mut m);
    soft.disarm(&mut m).unwrap();
    let disarm = trips(&mut m);
    soft.arm(&mut m).unwrap();
    let again = trips(&mut m);
    eprintln!("round trips: first arm (copies the mouse) {first}, give back {disarm}, re-arm {again}");
}

/// Real mouse, software mode in control: what the page's info request costs now (fixed
/// facts only) and before (the full info). Close the app first.
/// `cargo test perf_real_page_info -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_real_page_info() {
    use std::sync::Arc;
    use std::time::Instant;
    let dir = std::env::temp_dir().join(format!("ms-perf-info-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut soft = crate::software::Soft::new(
        dir.join("software.json"),
        dir.join("backups"),
        crate::software::Store::default(),
        Arc::new(crate::input::NoInput),
        Arc::new(|_: &str, _| {}),
    );
    let mut m = Mouse::new(crate::hidpp::transport::open_g502().unwrap());
    soft.arm(&mut m).unwrap();
    m.fixed_info().unwrap();
    let time = |m: &mut Mouse<Box<dyn Transport>>, full: bool| {
        let t = Instant::now();
        for _ in 0..20 {
            let mut info = if full { m.info().unwrap() } else { m.fixed_info().unwrap() };
            soft.overlay(&mut info);
            soft.list_macros();
            soft.read_profile(info.current_profile).unwrap();
        }
        t.elapsed().as_secs_f64() * 1000.0 / 20.0
    };
    let before = time(&mut m, true);
    let now = time(&mut m, false);
    soft.disarm(&mut m).unwrap();
    eprintln!("page open in software mode: before {before:.2} ms, now {now:.3} ms ({:.0}x)", before / now);
}
