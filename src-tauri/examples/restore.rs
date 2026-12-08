#![allow(dead_code)]
//! Gives the mouse back to its onboard profiles if software mode was cut off without
//! cleaning up (crash, killed process): stops button spy, resets the button map to
//! 1..=N, hands the LEDs back to the firmware and switches to onboard mode. Replugging the
//! mouse does the same.
//!
//! Run (with the app closed): `cargo run --example restore` from `src-tauri/`.
//! Writes nothing to the mouse's memory; these are all live (RAM) settings.

#[path = "../src/error.rs"]
mod error;
#[path = "../src/hidpp/mod.rs"]
mod hidpp;

use hidpp::Hidpp;

fn main() {
    let transport = match hidpp::transport::open_g502() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let mut h = Hidpp::new(transport);
    let _ = h.drain();
    let report = |what: &str, r: Result<hidpp::Params, error::Error>| match r {
        Ok(_) => println!("ok    {what}"),
        Err(e) => println!("fail  {what}: {e}"),
    };
    report("stop button spy", h.call(0x8110, 2, &[]));
    let count = h.call(0x8110, 0, &[]).map(|r| r[0].min(16)).unwrap_or(11);
    let map: Vec<u8> = (1..=count).collect();
    report("reset button map", h.call(0x8110, 4, &map));
    report("LEDs back to the mouse", h.call(0x8070, 8, &[0, 0, 0]));
    report("onboard mode", h.call(0x8100, 1, &[1]));
}
