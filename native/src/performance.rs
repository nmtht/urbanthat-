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
    ui.monospace(format!("Pending tiles {}", QUEUE.load(Relaxed)));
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

static QUEUE: AtomicU64 = AtomicU64::new(0);
pub fn queue(n:usize){QUEUE.store(n as u64,Relaxed);}

use super::*;
#[derive(Resource)]
pub struct Run(pub Instant);

pub fn smoke(start:Res<Run>,mut atlas:ResMut<Atlas>,mut stage:Local<u32>,
             mut samples:Local<Vec<f64>>,mut last:Local<Option<Instant>>,
             mut orbit:ResMut<Orbit>,mut exit:EventWriter<AppExit>,mass:Query<Entity,With<Massing>>) {
    let now=Instant::now();
    if COUNT.load(Relaxed)!=10000{return}
    match *stage {
        0 if atlas.map() => {
            println!("ENGINE plan_update_ms={:.1}",start.0.elapsed().as_secs_f64()*1000.);
            atlas.locked=Some(Scale::District);
            *stage=1;
        }
        1 if atlas.scale==Scale::District && QUEUE.load(Relaxed)==0 && !mass.is_empty()=>{
            println!("ENGINE district_ready_ms={:.1} mass_entities={}",start.0.elapsed().as_secs_f64()*1000.,mass.iter().count());
            *last=Some(now);
            *stage=2;
        }
        2=>{
            orbit.target.x+=1.;
            samples.push(now.duration_since(last.replace(now).unwrap()).as_secs_f64()*1000.);
            if samples.len()==60 {
                samples.sort_by(f64::total_cmp);
                println!("ENGINE navigation_p95_ms={:.2}",samples[56]);
                *stage=3;
                exit.send(AppExit::Success);
            }
        }
        _=>{}
    }
}
