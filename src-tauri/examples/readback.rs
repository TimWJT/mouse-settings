//! Read-only check of what the mouse is doing right now: current DPI, report rate and the
//! effect + colour each lighting zone is showing. Safe to run while the app is open: it uses
//! its own HID++ software id (0x0D), which the app ignores.
//!
//! Run: `cargo run --example readback` from `src-tauri/`. Only "get" functions are sent.

#![allow(dead_code)]

#[path = "../src/error.rs"]
mod error;
#[path = "../src/hidpp/mod.rs"]
mod hidpp;

use hidpp::transport::{Report, Transport};
use std::time::{Duration, Instant};

const SW: u8 = 0x0D;

fn call(t: &mut dyn Transport, index: u8, function: u8, params: &[u8]) -> Option<[u8; 16]> {
    let mut req: Report = [0; 20];
    req[0] = 0x11;
    req[1] = 0xFF;
    req[2] = index;
    req[3] = (function << 4) | SW;
    req[4..4 + params.len()].copy_from_slice(params);
    t.write(&req).ok()?;
    let end = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < end {
        if let Ok(Some(r)) = t.read(200) {
            if r[2] == index && r[3] == req[3] {
                let mut out = [0u8; 16];
                out.copy_from_slice(&r[4..]);
                return Some(out);
            }
            if r[2] == 0xFF && r[3] == index && r[4] == req[3] {
                println!("  (error {:#04X} from index {index} fn {function})", r[5]);
                return None;
            }
        }
    }
    println!("  (timeout on index {index} fn {function})");
    None
}

fn index(t: &mut dyn Transport, feature: u16) -> Option<u8> {
    let r = call(t, 0, 0, &feature.to_be_bytes())?;
    (r[0] != 0).then_some(r[0])
}

fn main() {
    let mut t = hidpp::transport::open_g502().expect("open mouse");
    let t: &mut dyn Transport = &mut *t;
    if let Some(i) = index(t, 0x2201) {
        if let Some(r) = call(t, i, 2, &[0]) {
            println!("DPI now: {}", u16::from_be_bytes([r[1], r[2]]));
        }
    }
    if let Some(i) = index(t, 0x8060) {
        if let Some(r) = call(t, i, 1, &[]) {
            println!("Report interval: {} ms", r[0]);
        }
    }
    if let Some(i) = index(t, 0x8070) {
        for zone in 0..2u8 {
            // fn 4 getZoneEffect [zone] -> [zone, effect_index, params x 10] (RAM state)
            match call(t, i, 4, &[zone]) {
                Some(r) => println!(
                    "Zone {}: effect index {} params {}",
                    zone + 1,
                    r[1],
                    r[2..12].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
                ),
                None => println!("Zone {}: unreadable", zone + 1),
            }
        }
        if let Some(r) = call(t, i, 7, &[]) {
            println!("LED control: {}", if r[0] == 1 { "software (app)" } else { "firmware" });
        }
    }
    if let Some(i) = index(t, 0x8110) {
        if let Some(r) = call(t, i, 3, &[]) {
            println!("Button map: {}", r[..11].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
        }
    }
}
