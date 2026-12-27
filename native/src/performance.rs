use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static REBUILD: AtomicU64 = AtomicU64::new(0);
static COUNT: AtomicU64 = AtomicU64::new(0);
static RSS: AtomicU64 = AtomicU64::new(0);
static CPU: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicU64 = AtomicU64::new(0);

pub fn rebuilt(start: Instant, count: usize) {
    REBUILD.store(start.elapsed().as_micros() as u64, Relaxed);
    COUNT.store(count as u64, Relaxed);
}

pub fn panel(ui: &mut bevy_egui::egui::Ui, frames: &std::collections::VecDeque<f32>) {
    let mut sorted: Vec<_> = frames.iter().copied().collect();
    sorted.sort_by(f32::total_cmp);
    ui.monospace(format!("p95 {:.1} ms · {} buildings", sorted[(sorted.len()*95-1)/100], COUNT.load(Relaxed)));
    ui.monospace(format!("Planning CPU path {:.2} ms", REBUILD.load(Relaxed) as f64/1000.));
    let rss = RSS.load(Relaxed);
    if rss > 0 {
        ui.monospace(format!("Process {:.1}% CPU · {} MiB RSS", CPU.load(Relaxed) as f64/10., rss/1024));
    }
    static START: std::sync::Once = std::sync::Once::new();
    OPEN.store(2, Relaxed);
    START.call_once(|| {
        std::thread::spawn(|| loop {
            if OPEN.fetch_update(Relaxed, Relaxed, |x| x.checked_sub(1)).is_ok() {
                if let Some((cpu, rss)) = sample() {
                    CPU.store((cpu*10.) as u64, Relaxed);
                    RSS.store(rss, Relaxed);
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        });
    });
}

fn sample() -> Option<(f64, u64)> {
    let pid = std::process::id().to_string();
    #[cfg(unix)]
    let out = std::process::Command::new("ps")
        .args(["-p", &pid, "-o", "%cpu=", "-o", "rss="])
        .env("LC_ALL", "C").output().ok()?;
    #[cfg(windows)]
    let out = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile","-NonInteractive","-Command",&format!(
                "$p=Get-Process -Id {pid}; $c=$p.CPU; $t=[Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Milliseconds 400; $p.Refresh(); [int](100*($p.CPU-$c)/$t.Elapsed.TotalSeconds); [long]($p.WorkingSet64/1024)")])
            .output().ok()?
    };
    let text = std::str::from_utf8(&out.stdout).ok()?;
    let mut fields = text.split_whitespace();
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}
