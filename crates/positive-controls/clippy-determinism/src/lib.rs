// Planted determinism violations — this file deliberately uses every forbidden
// class the Pattern-0 deny-set must reject (std::time, std::fs, std::net,
// serde_json), plus f64 (enforced by the xtask grep fallback, since clippy
// cannot reliably deny the f64 primitive on 1.96). If clippy passes, the
// determinism guard is broken. The repo-root clippy.toml applies because xtask
// invokes clippy from the workspace root.

#![allow(dead_code)]

use std::time::Instant;

pub fn planted_time() -> std::time::Duration {
    let start = Instant::now();
    start.elapsed()
}

pub fn planted_fs() -> std::io::Result<Vec<u8>> {
    std::fs::read("ignored")
}

pub fn planted_net() -> std::io::Result<()> {
    let _listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(())
}

pub fn planted_serde_json() -> serde_json::Value {
    serde_json::Value::Null
}

// f64 — enforced by the xtask grep fallback, not clippy.
pub fn planted_f64() -> f64 {
    let x: f64 = 1.0;
    x
}
