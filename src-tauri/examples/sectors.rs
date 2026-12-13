//! Read-only: what the onboard memory holds, to see where macros can go.
//! `cargo run --example sectors` from `src-tauri/`. Nothing is written.

#![allow(dead_code)]

#[path = "../src/error.rs"]
mod error;
#[path = "../src/hidpp/mod.rs"]
mod hidpp;

use hidpp::Hidpp;

const ONBOARD: u16 = 0x8100;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let mut h = Hidpp::new(hidpp::transport::open_g502().expect("mouse"));
    let _ = h.drain();
    let d = h.call(ONBOARD, 0, &[]).expect("description");
    println!("description: {}", hex(&d));
    println!("  memory type {}, profile format {}, macro format {:#04X}, profiles {}, profiles(oob) {}, buttons {}, sectors {}, sector size {}",
        d[0], d[1], d[2], d[3], d[4], d[5], d[6], u16::from_be_bytes([d[7], d[8]]));
    for s in 0u16..(d[6] as u16 + 2) {
        let [a, b] = s.to_be_bytes();
        match h.call(ONBOARD, 5, &[a, b, 0, 0]) {
            Ok(c) => println!("sector {s:3}: {}", hex(&c)),
            Err(e) => println!("sector {s:3}: error {e}"),
        }
    }
    for s in 6u16..(d[6] as u16) {
        let [a, b] = s.to_be_bytes();
        let mut all = Vec::new();
        for off in (0u16..256).step_by(16) {
            let [o1, o2] = off.min(240).to_be_bytes();
            all.extend(h.call(ONBOARD, 5, &[a, b, o1, o2]).expect("read"));
        }
        let nonzero = all.iter().filter(|&&x| x != 0).count();
        println!("sector {s} whole: {} bytes, {nonzero} not zero", all.len());
    }
    for s in [0x0100u16, 0x0101, 0x0102] {
        let [a, b] = s.to_be_bytes();
        match h.call(ONBOARD, 5, &[a, b, 0, 0]) {
            Ok(c) => println!("rom {s:#06X}: {}", hex(&c)),
            Err(e) => println!("rom {s:#06X}: error {e}"),
        }
    }
}
