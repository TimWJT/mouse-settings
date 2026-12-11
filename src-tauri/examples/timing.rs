//! Read-only speed check on the real mouse: how long one HID++ round trip takes, and
//! whether the mouse answers several read requests sent back to back (pipelining).
//! Uses its own software id (0x0D), so it's safe while the app runs.
//!
//! Run: `cargo run --release --example timing` from `src-tauri/`. Only reads are sent.

#![allow(dead_code)]

#[path = "../src/error.rs"]
mod error;
#[path = "../src/hidpp/mod.rs"]
mod hidpp;

use hidpp::transport::{Report, Transport};
use std::time::{Duration, Instant};

const SW: u8 = 0x0D;

fn request(index: u8, function: u8, params: &[u8], sw: u8) -> Report {
    let mut req: Report = [0; 20];
    req[0] = 0x11;
    req[1] = 0xFF;
    req[2] = index;
    req[3] = (function << 4) | sw;
    req[4..4 + params.len()].copy_from_slice(params);
    req
}

/// Waits for the reply to `req`; `Err(code)` for a HID++ error.
fn reply(t: &mut dyn Transport, req: &Report) -> Option<Result<[u8; 16], u8>> {
    let end = Instant::now() + Duration::from_millis(1000);
    while Instant::now() < end {
        if let Ok(Some(r)) = t.read(50) {
            if r[2] == req[2] && r[3] == req[3] {
                let mut out = [0u8; 16];
                out.copy_from_slice(&r[4..]);
                return Some(Ok(out));
            }
            if (r[2] == 0xFF || r[2] == 0x8F) && r[3] == req[2] && r[4] == req[3] {
                return Some(Err(r[5]));
            }
        }
    }
    None
}

fn call(t: &mut dyn Transport, index: u8, function: u8, params: &[u8]) -> Option<[u8; 16]> {
    let req = request(index, function, params, SW);
    t.write(&req).ok()?;
    reply(t, &req)?.ok()
}

fn main() {
    let mut t = hidpp::transport::open_g502().expect("open mouse");
    let t: &mut dyn Transport = &mut *t;
    let onboard = call(t, 0, 0, &0x8100u16.to_be_bytes()).expect("onboard feature")[0];

    // One at a time, as the app does now.
    let n = 64;
    let start = Instant::now();
    for i in 0..n {
        call(t, onboard, 5, &[0, 0, 0, ((i % 16) * 16) as u8]).expect("read");
    }
    let each = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
    println!("one round trip: {each:.2} ms (a whole 256-byte sector: {:.1} ms)", each * 16.0);

    let mut sequential = Vec::new();
    for i in 0..16u8 {
        sequential.extend_from_slice(&call(t, onboard, 5, &[0, 1, 0, i * 16]).expect("read profile 1"));
    }

    // Pipelined: several requests in flight, told apart by software id (1..=15 minus ours
    // and the app's).
    for depth in [2usize, 4, 8] {
        let ids: Vec<u8> = (1..=15u8).filter(|&s| s != 0x0E).take(depth).collect();
        let start = Instant::now();
        let mut got = vec![[0u8; 16]; 16];
        let mut failed = None;
        let mut next = 0usize;
        while next < 16 && failed.is_none() {
            let batch: Vec<(usize, Report)> = (next..(next + depth).min(16))
                .zip(&ids)
                .map(|(chunk, &sw)| (chunk, request(onboard, 5, &[0, 1, 0, (chunk * 16) as u8], sw)))
                .collect();
            for (_, req) in &batch {
                t.write(req).expect("write");
            }
            for (chunk, req) in &batch {
                match reply(t, req) {
                    Some(Ok(r)) => got[*chunk] = r,
                    Some(Err(code)) => failed = Some(format!("error {code:#04X}")),
                    None => failed = Some("no reply".into()),
                }
            }
            next += batch.len();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let same = got.concat() == sequential;
        match failed {
            None => println!("{depth} at once: whole sector in {ms:.1} ms, same bytes as one-at-a-time: {same}"),
            Some(why) => println!("{depth} at once: refused ({why})"),
        }
        // Let late replies to a failed batch arrive and be thrown away.
        while let Ok(Some(_)) = t.read(100) {}
    }
}
