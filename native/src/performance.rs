use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

static REBUILD: AtomicU64 = AtomicU64::new(0);
static COUNT: AtomicU64 = AtomicU64::new(0);
static RSS: AtomicU64 = AtomicU64::new(0);
static CPU: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicU64 = AtomicU64::new(0);
static MODEL_REBUILDS: AtomicU64 = AtomicU64::new(0);
static VISUAL_REBUILDS: AtomicU64 = AtomicU64::new(0);
static VISUAL_US: AtomicU64 = AtomicU64::new(0);
static SNAPSHOTS: AtomicU64 = AtomicU64::new(0);
static CAPTURE_US: AtomicU64 = AtomicU64::new(0);
static WORKER_US: AtomicU64 = AtomicU64::new(0);
static WORKER_COUNT: AtomicU64 = AtomicU64::new(0);
static CAPTURE_PRUNE_US: AtomicU64 = AtomicU64::new(0);
static CAPTURE_DATA_US: AtomicU64 = AtomicU64::new(0);
static CAPTURE_DISPATCH_US: AtomicU64 = AtomicU64::new(0);
static WORKSPACE_US: AtomicU64 = AtomicU64::new(0);
static MAP_US: AtomicU64 = AtomicU64::new(0);
static DISTRICT_US: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_US: AtomicU64 = AtomicU64::new(0);
static PROJECTION_US: AtomicU64 = AtomicU64::new(0);
static VISIBILITY_US: AtomicU64 = AtomicU64::new(0);
static TERRAIN_US: AtomicU64 = AtomicU64::new(0);
static PLANNING_PREVIEW_US: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_TOTAL: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_CHUNKS: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_VISIBLE_CHUNKS: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_SUBMITTED: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_REBUILT: AtomicU64 = AtomicU64::new(0);
static BOUNDARY_PLAN_SKIPPED: AtomicU64 = AtomicU64::new(0);
pub(crate) fn boundary_stats(
    total: usize,
    chunks: usize,
    visible: usize,
    submitted: usize,
    rebuilt: bool,
    plan_skipped: bool,
) {
    BOUNDARY_TOTAL.store(total as u64, Relaxed);
    BOUNDARY_CHUNKS.store(chunks as u64, Relaxed);
    BOUNDARY_VISIBLE_CHUNKS.store(visible as u64, Relaxed);
    BOUNDARY_SUBMITTED.store(submitted as u64, Relaxed);
    BOUNDARY_REBUILT.store(rebuilt as u64, Relaxed);
    BOUNDARY_PLAN_SKIPPED.store(plan_skipped as u64, Relaxed);
}

static LAST_FRAME_CPU: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
pub(crate) fn snapshot_breakdown(
    prune: std::time::Duration,
    data: std::time::Duration,
    dispatch: std::time::Duration,
) {
    CAPTURE_PRUNE_US.store(prune.as_micros() as u64, Relaxed);
    CAPTURE_DATA_US.store(data.as_micros() as u64, Relaxed);
    CAPTURE_DISPATCH_US.store(dispatch.as_micros() as u64, Relaxed);
}
/// Scope wall-clock timings on the interactive thread. They do not claim
/// independent CPU time or measure egui's later tessellation/GPU rendering.
pub(crate) struct UiTimer {
    start: Instant,
    counter: &'static AtomicU64,
}
impl Drop for UiTimer {
    fn drop(&mut self) {
        self.counter
            .fetch_add(self.start.elapsed().as_micros() as u64, Relaxed);
    }
}
fn timer(counter: &'static AtomicU64) -> UiTimer {
    UiTimer {
        start: Instant::now(),
        counter,
    }
}
pub(crate) fn workspace_timer() -> UiTimer {
    timer(&WORKSPACE_US)
}
pub(crate) fn map_timer() -> UiTimer {
    timer(&MAP_US)
}
pub(crate) fn district_timer() -> UiTimer {
    timer(&DISTRICT_US)
}
pub(crate) fn boundary_timer() -> UiTimer {
    timer(&BOUNDARY_US)
}
pub(crate) fn projection_timer() -> UiTimer {
    timer(&PROJECTION_US)
}
pub(crate) fn visibility_timer() -> UiTimer {
    timer(&VISIBILITY_US)
}
pub(crate) fn terrain_timer() -> UiTimer {
    timer(&TERRAIN_US)
}
pub(crate) fn planning_preview_timer() -> UiTimer {
    timer(&PLANNING_PREVIEW_US)
}

pub(crate) fn take_frame_cpu() -> [f64; 8] {
    let values = [
        &WORKSPACE_US,
        &MAP_US,
        &DISTRICT_US,
        &BOUNDARY_US,
        &PROJECTION_US,
        &VISIBILITY_US,
        &TERRAIN_US,
        &PLANNING_PREVIEW_US,
    ]
    .map(|c| c.swap(0, Relaxed));
    for (slot, value) in LAST_FRAME_CPU.iter().zip(values) {
        slot.store(value, Relaxed);
    }
    values.map(|v| v as f64 / 1000.)
}

fn last_frame_cpu() -> [f64; 8] {
    LAST_FRAME_CPU
        .each_ref()
        .map(|v| v.load(Relaxed) as f64 / 1000.)
}
pub fn snapshot_capture(start: Instant) {
    SNAPSHOTS.fetch_add(1, Relaxed);
    CAPTURE_US.store(start.elapsed().as_micros() as u64, Relaxed);
}
pub fn snapshot_worker(start: Instant) {
    WORKER_COUNT.fetch_add(1, Relaxed);
    WORKER_US.store(start.elapsed().as_micros() as u64, Relaxed);
}
pub fn visual_rebuilt(start: Instant) {
    VISUAL_REBUILDS.fetch_add(1, Relaxed);
    VISUAL_US.store(start.elapsed().as_micros() as u64, Relaxed);
}
pub(crate) fn counts() -> [u64; 4] {
    [
        MODEL_REBUILDS.load(Relaxed),
        VISUAL_REBUILDS.load(Relaxed),
        SNAPSHOTS.load(Relaxed),
        WORKER_COUNT.load(Relaxed),
    ]
}
pub(crate) fn counters() -> serde_json::Value {
    serde_json::json!({"model_rebuilds":MODEL_REBUILDS.load(Relaxed),"visual_rebuilds":VISUAL_REBUILDS.load(Relaxed),"history_captures":SNAPSHOTS.load(Relaxed),"history_workers_completed":WORKER_COUNT.load(Relaxed),"last_plan_ms":REBUILD.load(Relaxed) as f64/1000.,"last_visual_ms":VISUAL_US.load(Relaxed) as f64/1000.,"last_history_clone_ms":CAPTURE_US.load(Relaxed) as f64/1000.,"last_history_live_prune_ms":CAPTURE_PRUNE_US.load(Relaxed) as f64/1000.,"last_history_capture_data_ms":CAPTURE_DATA_US.load(Relaxed) as f64/1000.,"last_history_dispatch_ms":CAPTURE_DISPATCH_US.load(Relaxed) as f64/1000.,"last_history_worker_ms":WORKER_US.load(Relaxed) as f64/1000.,"buildings":COUNT.load(Relaxed),"tile_queue":QUEUE.load(Relaxed),"process_cpu_single_core_percent":CPU.load(Relaxed) as f64/10.,"rss_mib":RSS.load(Relaxed) as f64/1024.,"boundary_preview":{"cached_segments":BOUNDARY_TOTAL.load(Relaxed),"cached_chunks":BOUNDARY_CHUNKS.load(Relaxed),"visible_chunks":BOUNDARY_VISIBLE_CHUNKS.load(Relaxed),"submitted_segments":BOUNDARY_SUBMITTED.load(Relaxed),"cache_rebuilt":BOUNDARY_REBUILT.load(Relaxed)!=0,"plan_skipped":BOUNDARY_PLAN_SKIPPED.load(Relaxed)!=0}})
}
pub(crate) fn percentiles(samples: &[f64]) -> serde_json::Value {
    if samples.is_empty() {
        return serde_json::Value::Null;
    }
    let mut v = samples.to_vec();
    v.sort_by(f64::total_cmp);
    let q = |p: usize| {
        v[((v.len() * p).div_ceil(100))
            .saturating_sub(1)
            .min(v.len() - 1)]
    };
    serde_json::json!({"samples":v.len(),"p50_ms":q(50),"p95_ms":q(95),"p99_ms":q(99),"mean_ms":v.iter().sum::<f64>()/v.len() as f64,"max_ms":v[v.len()-1]})
}

pub fn rebuilt(start: Instant, count: usize) {
    MODEL_REBUILDS.fetch_add(1, Relaxed);
    REBUILD.store(start.elapsed().as_micros() as u64, Relaxed);
    COUNT.store(count as u64, Relaxed);
}

pub fn panel(ui: &mut bevy_egui::egui::Ui, frames: &std::collections::VecDeque<f32>) {
    let mut sorted: Vec<_> = frames.iter().copied().collect();
    sorted.sort_by(f32::total_cmp);
    if sorted.is_empty() {
        return;
    }
    ui.monospace(format!(
        "p50 {:.1} · p95 {:.1} · p99 {:.1} мс",
        sorted[(sorted.len() * 50).div_ceil(100).saturating_sub(1)],
        sorted[(sorted.len() * 95).div_ceil(100).saturating_sub(1)],
        sorted[(sorted.len() * 99).div_ceil(100).saturating_sub(1)]
    ));
    ui.monospace(format!("Зданий {}", COUNT.load(Relaxed)));
    ui.monospace(format!(
        "Последний расчёт плана {:.2} мс",
        REBUILD.load(Relaxed) as f64 / 1000.
    ));
    ui.monospace(format!(
        "Перестройки: модель {} / визуал {}",
        MODEL_REBUILDS.load(Relaxed),
        VISUAL_REBUILDS.load(Relaxed)
    ));
    ui.monospace(format!(
        "Снимков истории {} · UI {:.1} мс / фон {:.1} мс",
        SNAPSHOTS.load(Relaxed),
        CAPTURE_US.load(Relaxed) as f64 / 1000.,
        WORKER_US.load(Relaxed) as f64 / 1000.
    ));
    ui.monospace(format!("Тайлов в очереди {}", QUEUE.load(Relaxed)));
    let rss = RSS.load(Relaxed);
    if rss > 0 {
        ui.monospace(format!(
            "Процесс {:.1} % ЦП · {} МиБ памяти",
            CPU.load(Relaxed) as f64 / 10.,
            rss / 1024
        ));
    }
    static START: std::sync::Once = std::sync::Once::new();
    OPEN.store(2, Relaxed);
    START.call_once(|| {
        std::thread::spawn(|| loop {
            if OPEN
                .fetch_update(Relaxed, Relaxed, |x| x.checked_sub(1))
                .is_ok()
            {
                if let Some((cpu, rss)) = sample() {
                    CPU.store((cpu * 10.) as u64, Relaxed);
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
        .env("LC_ALL", "C")
        .output()
        .ok()?;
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
pub fn queue(n: usize) {
    QUEUE.store(n as u64, Relaxed);
}

use super::*;
#[derive(Resource)]
pub struct Run(pub Instant);

pub fn smoke(
    start: Res<Run>,
    mut atlas: ResMut<Atlas>,
    mut stage: Local<u32>,
    mut samples: Local<Vec<f64>>,
    mut last: Local<Option<Instant>>,
    mut orbit: ResMut<Orbit>,
    mut exit: EventWriter<AppExit>,
    mass: Query<Entity, With<Massing>>,
) {
    let now = Instant::now();
    if COUNT.load(Relaxed) != 10000 {
        return;
    }
    match *stage {
        0 if atlas.map() => {
            println!(
                "ENGINE plan_update_ms={:.1}",
                start.0.elapsed().as_secs_f64() * 1000.
            );
            atlas.locked = Some(Scale::District);
            *stage = 1;
        }
        1 if atlas.scale == Scale::District && QUEUE.load(Relaxed) == 0 && !mass.is_empty() => {
            println!(
                "ENGINE district_ready_ms={:.1} mass_entities={}",
                start.0.elapsed().as_secs_f64() * 1000.,
                mass.iter().count()
            );
            *last = Some(now);
            *stage = 2;
        }
        2 => {
            orbit.target.x += 1.;
            samples.push(now.duration_since(last.replace(now).unwrap()).as_secs_f64() * 1000.);
            if samples.len() == 60 {
                samples.sort_by(f64::total_cmp);
                println!("ENGINE navigation_p95_ms={:.2}", samples[56]);
                *stage = 3;
                exit.send(AppExit::Success);
            }
        }
        _ => {}
    }
}

/// Scripted live native app benchmark. Each case warms up and measures 120 frame intervals.
/// File output is a new local JSON only; no project saves, no claimed hardware GPU timing.
#[derive(Resource)]
pub(crate) struct UiRun {
    output: std::path::PathBuf,
    source: Option<(std::path::PathBuf, md5::Digest)>,
    stage: usize,
    frame: usize,
    last: Option<Instant>,
    samples: Vec<f64>,
    scopes: [Vec<f64>; 9],
    baseline: [u64; 4],
    results: Vec<serde_json::Value>,
    home: Option<(Vec3, f32)>,
    wiki_before: Option<String>,
    edit_started: Option<Instant>,
    undo_started: Option<Instant>,
    edit_ready_ms: Option<f64>,
    undo_ready_ms: Option<f64>,
}
impl UiRun {
    pub(crate) fn new(
        output: std::path::PathBuf,
        source: Option<std::path::PathBuf>,
    ) -> Result<Self, String> {
        if output.exists() {
            return Err("Benchmark output must be new".into());
        }
        let source = source
            .map(|p| std::fs::read(&p).map(|bytes| (p, md5::compute(bytes))))
            .transpose()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            output,
            source,
            stage: 0,
            frame: 0,
            last: None,
            samples: vec![],
            scopes: std::array::from_fn(|_| Vec::with_capacity(120)),
            baseline: counts(),
            results: vec![],
            home: None,
            wiki_before: None,
            edit_started: None,
            undo_started: None,
            edit_ready_ms: None,
            undo_ready_ms: None,
        })
    }
}
pub(crate) fn ui_benchmark(
    mut run: ResMut<UiRun>,
    mut atlas: ResMut<Atlas>,
    mut orbit: ResMut<Orbit>,
    mut plan: ResMut<Planning>,
    mut streets: ResMut<StreetEditor>,
    mut project: ResMut<ProjectSession>,
    mut exit: EventWriter<AppExit>,
) {
    const WARM: usize = 35;
    const N: usize = 120;
    let now = Instant::now();
    let stage = run.stage;
    if stage >= 6 {
        return;
    }
    if run.home.is_none() {
        run.home = Some((orbit.target, orbit.distance));
    }
    let (home, distance) = run.home.unwrap();
    if run.frame == 0 {
        let scale = if stage == 3 || stage == 4 {
            Scale::District
        } else {
            Scale::Plan
        };
        atlas.locked = Some(scale);
        atlas.scale = scale;
        atlas.desk = Desk::Territory;
        orbit.target = home;
        orbit.distance = if scale == Scale::District {
            distance.min(700.)
        } else {
            distance
        };
        orbit.top = scale == Scale::Plan;
        plan.wiki_ui.open = false;
        run.samples.clear();
        for v in &mut run.scopes {
            v.clear();
        }
        run.last = None;
        if stage == 5 {
            if let Some(b) = plan.wiki.clone() {
                plan.wiki_ui.smoke(&b);
            }
        }
    }
    if stage == 1 || stage == 4 {
        orbit.target.x += 1.0;
    }
    if stage == 2 {
        orbit.distance = distance * (1. + 0.08 * (run.frame as f32 * 0.09).sin());
    }
    if run.frame == WARM {
        run.baseline = counts();
        run.last = Some(now);
    }
    if run.frame > WARM {
        if let Some(last) = run.last.replace(now) {
            let wall = now.duration_since(last).as_secs_f64() * 1000.;
            let [workspace, map, district, boundary, projection, visibility, terrain, preview] =
                last_frame_cpu();
            run.samples.push(wall);
            for (samples, value) in run.scopes.iter_mut().zip([
                workspace,
                map,
                district,
                (wall - workspace).max(0.),
                boundary,
                projection,
                visibility,
                terrain,
                preview,
            ]) {
                samples.push(value);
            }
        }
    }
    if stage == 5 && run.frame == WARM + 1 {
        if let Some(mut b) = plan.wiki.clone() {
            if let Some(n) = b.notes.first_mut() {
                run.wiki_before = Some(n.body.clone());
                n.body.push_str("\nQA UI measurement edit");
                let live = plan.phase_objects(&streets).iter().map(|o| o.id).collect();
                let mut panel = std::mem::take(&mut plan.wiki_ui);
                if panel.commit(&mut plan.wiki, b, &live) {
                    plan.model_revision = new_id();
                    project.model_event();
                    run.edit_started = Some(now);
                }
                plan.wiki_ui = panel;
            }
        }
    }
    if stage == 5
        && run.edit_started.is_some()
        && run.edit_ready_ms.is_none()
        && counts()[3] > run.baseline[3]
    {
        run.edit_ready_ms =
            Some(now.duration_since(run.edit_started.unwrap()).as_secs_f64() * 1000.);
        project.request = Some(ProjectAction::Undo);
        run.undo_started = Some(now);
    }
    if stage == 5
        && run.undo_started.is_some()
        && run.undo_ready_ms.is_none()
        && plan
            .wiki
            .as_ref()
            .and_then(|b| b.notes.first())
            .map(|n| n.body.as_str())
            == run.wiki_before.as_deref()
    {
        run.undo_ready_ms =
            Some(now.duration_since(run.undo_started.unwrap()).as_secs_f64() * 1000.);
    }
    run.frame += 1;
    if run.samples.len() < N {
        return;
    }
    // Wait beyond the sampling window for the asynchronous history/undo completion, if required.
    if stage == 5
        && run.wiki_before.is_some()
        && run.undo_ready_ms.is_none()
        && run.frame < WARM + N + 600
    {
        return;
    }
    let current = counts();
    let names = [
        "plan_idle",
        "plan_pan",
        "plan_zoom",
        "district_3d_idle",
        "district_3d_pan",
        "wiki_note_edit_undo",
    ];
    let result = serde_json::json!({"mode":names[stage],"frame_wall":percentiles(&run.samples[..N]),"scope_wall_ms":{"workspace":percentiles(&run.scopes[0][..N]),"map_painter":percentiles(&run.scopes[1][..N]),"district_painter":percentiles(&run.scopes[2][..N]),"outside_workspace":percentiles(&run.scopes[3][..N]),"boundary_preview":percentiles(&run.scopes[4][..N]),"terrain_projection":percentiles(&run.scopes[5][..N]),"visibility":percentiles(&run.scopes[6][..N]),"terrain_mesh":percentiles(&run.scopes[7][..N]),"planning_preview":percentiles(&run.scopes[8][..N])},"model_rebuild_delta":current[0].saturating_sub(run.baseline[0]),"visual_rebuild_delta":current[1].saturating_sub(run.baseline[1]),"snapshot_delta":current[2].saturating_sub(run.baseline[2]),"worker_completed_delta":current[3].saturating_sub(run.baseline[3]),"district_draw":atlas.district_cache.stats,"district_draw_current":atlas.district_draw_current&&atlas.map(),"tile_queue":QUEUE.load(Relaxed)});
    run.results.push(result);
    run.stage += 1;
    run.frame = 0;
    if run.stage == 6 {
        let unchanged = run
            .source
            .as_ref()
            .is_none_or(|(p, sha)| std::fs::read(p).ok().map(md5::compute).as_ref() == Some(sha));
        let report = serde_json::json!({"schema":"urbanthat-ui-performance/2","source_revision":option_env!("UT_SOURCE_REVISION").unwrap_or("local"),"profile":if cfg!(debug_assertions){"dev-unoptimized"}else{"optimized"},"source_unchanged":unchanged,"resolution":[1440,900],"quality":streets.quality,"roads":streets.streets.len(),"district_features":plan.districts.len(),"cases":run.results,"wiki_history_ready_ms":run.edit_ready_ms,"wiki_undo_model_ready_ms":run.undo_ready_ms,"counters":counters(),"gpu_timing":null,"note":"Native actual application frame wall intervals, GPU-only time unavailable; CI may use software Vulkan. Edit/undo latencies stop when model/history is ready, not physical display."});
        let result = (|| {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&run.output)?;
            f.write_all(serde_json::to_string_pretty(&report).unwrap().as_bytes())
        })();
        if result.is_err() || !unchanged || run.wiki_before.is_some() && run.undo_ready_ms.is_none()
        {
            eprintln!("UI benchmark failed: {:?}", result);
            exit.send(AppExit::error());
        } else {
            exit.send(AppExit::Success);
        }
    }
}
