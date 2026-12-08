//! Read-only probe: lists what the plugged-in G502 HERO supports, to plan software mode
//! (settings and macros run by the app while it is open, like G Hub).
//!
//! Run (close G Hub first): `cargo run --example probe` from `src-tauri/`.
//!
//! **Only "get" functions are called. Nothing is written, no mode is changed, no button is
//! diverted.** Not part of the app: the app's code is reused, the app itself is untouched.

#![allow(dead_code)]

#[path = "../src/error.rs"]
mod error;
#[path = "../src/hidpp/mod.rs"]
mod hidpp;

use error::Error;
use hidpp::{Hidpp, Transport};

const FEATURE_SET: u16 = 0x0001;
const REPROG_V4: u16 = 0x1B04;
const ADJUSTABLE_DPI: u16 = 0x2201;
const REPORT_RATE: u16 = 0x8060;
const ONBOARD: u16 = 0x8100;
const BUTTON_SPY: u16 = 0x8110;

fn name(id: u16) -> &'static str {
    match id {
        0x0000 => "Root",
        0x0001 => "Feature set",
        0x0002 => "Feature info",
        0x0003 => "Firmware info",
        0x0005 => "Device name",
        0x0020 => "Config change",
        0x0021 => "Unique random id",
        0x00C2 => "Firmware update control",
        0x00D0 => "Firmware update",
        0x1000 => "Battery status",
        0x1300 => "LED control",
        0x1802 => "Device reset (internal)",
        0x1803 => "GPIO access (internal)",
        0x1B00 => "Reprogrammable controls (v1)",
        0x1B04 => "Reprogrammable controls v4 (button divert)",
        0x1E00 => "Hidden features enable",
        0x2201 => "Adjustable DPI",
        0x2202 => "Extended adjustable DPI",
        0x2121 => "Hi-res wheel",
        0x2205 => "Pointer speed",
        0x8060 => "Report rate",
        0x8061 => "Extended report rate",
        0x8070 => "Color LED effects (live lighting)",
        0x8071 => "RGB effects (live lighting)",
        0x8090 => "Mode status",
        0x8100 => "Onboard profiles",
        0x8110 => "Mouse button spy (button events in host mode)",
        _ => "",
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

fn run<T: Transport>(h: &mut Hidpp<T>) -> Result<(), Error> {
    // Every feature the mouse has, in index order.
    let count = h.call(FEATURE_SET, 0, &[])?[0];
    println!("== Features ({} besides Root) ==", count);
    let mut ids = Vec::new();
    for i in 1..=count {
        let r = h.call(FEATURE_SET, 1, &[i])?;
        let id = u16::from_be_bytes([r[0], r[1]]);
        let kind = r[2];
        let tags = [(0x80, "obsolete"), (0x40, "hidden"), (0x20, "engineering")]
            .iter()
            .filter(|(bit, _)| kind & bit != 0)
            .map(|(_, t)| *t)
            .collect::<Vec<_>>()
            .join(",");
        println!("  [{i:2}] {id:#06X} {} {}", name(id), if tags.is_empty() { String::new() } else { format!("({tags})") });
        ids.push(id);
    }

    println!("\n== What software mode needs ==");
    for (id, why) in [
        (REPROG_V4, "send button presses to the app (divert)"),
        (BUTTON_SPY, "button presses in host mode (G-series way)"),
        (ADJUSTABLE_DPI, "set DPI live"),
        (REPORT_RATE, "set report rate live"),
        (0x8070, "set lighting live"),
        (0x8071, "set lighting live"),
    ] {
        println!("  {:<4} {id:#06X} {why}", if ids.contains(&id) { "YES" } else { "no" });
    }

    if ids.contains(&ONBOARD) {
        let mode = h.call(ONBOARD, 2, &[])?[0];
        println!("\nOnboard mode now: {} ({mode})", match mode { 1 => "onboard", 2 => "host", _ => "unknown" });
    }

    if ids.contains(&REPROG_V4) {
        // getCount, getCidInfo(i): cid(2) tid(2) flags pos group gmask flags2
        let n = h.call(REPROG_V4, 0, &[])?[0];
        println!("\n== Reprogrammable controls (0x1B04): {n} ==");
        for i in 0..n {
            let r = h.call(REPROG_V4, 1, &[i])?;
            let cid = u16::from_be_bytes([r[0], r[1]]);
            let tid = u16::from_be_bytes([r[2], r[3]]);
            let f = r[4];
            let flags = [(0x01, "mouse"), (0x10, "reprogrammable"), (0x20, "DIVERTABLE"), (0x40, "persist-divertable"), (0x80, "virtual")]
                .iter()
                .filter(|(bit, _)| f & bit != 0)
                .map(|(_, t)| *t)
                .collect::<Vec<_>>()
                .join(",");
            println!("  cid {cid:#06X} task {tid:#06X} flags {f:#04X} [{flags}] raw {}", hex(&r[..9]));
        }
    }

    if ids.contains(&BUTTON_SPY) {
        // getNbButtons and getButtonMap only. startSpy / setButtonMap are never called.
        let r = h.call(BUTTON_SPY, 0, &[])?;
        println!("\n== Mouse button spy (0x8110): buttons = {} (raw {}) ==", r[0], hex(&r[..4]));
        let map = h.call(BUTTON_SPY, 3, &[])?;
        println!("  button map (HID button each slot sends in host mode): {}", hex(&map[..r[0].min(16) as usize]));
    }

    if ids.contains(&0x8070) {
        // getInfo, getZoneInfo, getZoneEffectInfo, getSwControl: reads only.
        let zones = h.call(0x8070, 0, &[])?[0];
        println!("\n== Colour LED effects (0x8070): {zones} zones ==");
        for z in 0..zones {
            let info = h.call(0x8070, 1, &[z])?;
            let mut effects = Vec::new();
            for i in 0..info[3] {
                let e = h.call(0x8070, 2, &[z, i])?;
                effects.push(format!("{i}:{:#06X}", u16::from_be_bytes([e[2], e[3]])));
            }
            println!(
                "  zone {z}: location {:#06X}, effects [{}] (raw {})",
                u16::from_be_bytes([info[1], info[2]]),
                effects.join(" "),
                hex(&info[..5])
            );
        }
        match h.call(0x8070, 7, &[]) {
            Ok(r) => println!("  getSwControl: {} (0 firmware, 1 software)", r[0]),
            Err(e) => println!("  getSwControl: {e}"),
        }
    }

    if ids.contains(&ADJUSTABLE_DPI) {
        let sensors = h.call(ADJUSTABLE_DPI, 0, &[])?[0];
        let list = h.call(ADJUSTABLE_DPI, 1, &[0])?;
        let now = h.call(ADJUSTABLE_DPI, 2, &[0])?;
        println!("\n== Adjustable DPI (0x2201): sensors {sensors} ==");
        println!("  DPI list raw: {}", hex(&list));
        println!("  current DPI: {} (raw {})", u16::from_be_bytes([now[1], now[2]]), hex(&now[..5]));
    }

    if ids.contains(&REPORT_RATE) {
        let list = h.call(REPORT_RATE, 0, &[])?[0];
        let now = h.call(REPORT_RATE, 1, &[])?[0];
        let rates: Vec<String> = (0..8).filter(|b| list & (1 << b) != 0).map(|b| format!("{}ms", b + 1)).collect();
        println!("\n== Report rate (0x8060): supported {} ; current {now} ms ==", rates.join(" "));
    }
    Ok(())
}

fn main() {
    println!("Mouse Settings read-only probe. Nothing is written to the mouse.\n");
    let transport = match hidpp::transport::open_g502() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let mut h = Hidpp::new(transport);
    let _ = h.drain();
    if let Err(e) = run(&mut h) {
        eprintln!("\nStopped: {e}");
        std::process::exit(1);
    }
}
