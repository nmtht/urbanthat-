//! JSON headless runner: independent of Bevy and the source project.
use serde::Deserialize;
use std::{fs::File, io::Read};
use urbanthat_sim::{Baseline, Engine, Scenario};
#[derive(Deserialize)]
struct Request {
    baseline: Baseline,
    a: Scenario,
    b: Scenario,
}
fn run() -> Result<(), String> {
    let p = std::env::args_os()
        .nth(1)
        .ok_or("usage: urbanthat-sim <study.json>")?;
    let mut data = Vec::new();
    File::open(p)
        .and_then(|f| f.take(128 * 1024 * 1024 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > 128 * 1024 * 1024 {
        return Err("input limit".into());
    }
    let req: Request = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let comparison = Engine::new(req.baseline)?.compare(&req.a, &req.b)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&comparison).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
