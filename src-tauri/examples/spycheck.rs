//! Checks the button spy can run in onboard mode without leaving it. Starts the spy,
//! reads mode, listens 2 s, stops the spy. Writes nothing to memory.

#![allow(dead_code)]
#[path = "../src/error.rs"]
mod error;
#[path = "../src/hidpp/mod.rs"]
mod hidpp;
use hidpp::Hidpp;

fn main() {
    let mut h = Hidpp::new(hidpp::transport::open_g502().expect("mouse"));
    let _ = h.drain();
    println!("mode before: {:?}", h.call(0x8100, 2, &[]).map(|r| r[0]));
    println!("start spy: {:?}", h.call(0x8110, 1, &[]).map(|_| "ok"));
    println!("mode with spy on: {:?}", h.call(0x8100, 2, &[]).map(|r| r[0]));
    let t = std::time::Instant::now();
    let mut n = 0;
    while t.elapsed().as_secs() < 2 {
        if let Ok(Some(r)) = h.next_event(50) { n += 1; println!("event {:02X?}", &r[..8]); }
    }
    println!("events in 2 s with no presses: {n}");
    println!("stop spy: {:?}", h.call(0x8110, 2, &[]).map(|_| "ok"));
    println!("mode after: {:?}", h.call(0x8100, 2, &[]).map(|r| r[0]));
}
