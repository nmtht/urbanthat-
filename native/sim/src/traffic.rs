//! S4 deterministic fixed-step link queues. Modal unit = car vehicle or walk/cycle person.
//! Directed paths follow S1 turn restrictions; no microscopic vehicle trajectories.
use super::residents::Trip;
use super::*;
use std::collections::VecDeque;
pub mod transit;
pub const VERSION: &str = "s4/2";
pub const REPLAY_SEGMENT_LIMIT: usize = 500_000;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub step_seconds: u32,
    pub assignment_passes: u32,
    pub horizon_minutes: u32,
    pub connector_m: u32,
    pub car_occupancy: u32,
    pub car_capacity_per_hour: u32,
    pub walk_capacity_per_hour: u32,
    pub cycle_capacity_per_hour: u32,
    pub storage_car_per_km: u32,
    pub storage_walk_per_km: u32,
    pub storage_cycle_per_km: u32,
    pub sample_every_minutes: u32,
    pub max_samples: u32,
    pub replay_units: u32,
    pub provenance: Vec<Provenance>,
}
impl Default for Config {
    fn default() -> Self {
        Self{step_seconds:5,assignment_passes:1,horizon_minutes:1560,connector_m:1500,car_occupancy:2,
    car_capacity_per_hour:600,walk_capacity_per_hour:1200,cycle_capacity_per_hour:900,
    storage_car_per_km:100,storage_walk_per_km:1000,storage_cycle_per_km:300,
    sample_every_minutes:15,max_samples:2000,replay_units:1200,provenance:vec![Provenance{source:"S4 hypothetical link capacities".into(),vintage:"scenario, not measured".into(),basis:"Per-directed-link modal throughput/storage, identical OD and departure passenger pooling, no calibrated traffic capacities or real occupancy.".into(),conditional:true}]}
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), String> {
        check(
            [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30, 60].contains(&self.step_seconds)
                && (1..=2880).contains(&self.horizon_minutes)
                && (1..=2).contains(&self.assignment_passes)
                && (1..=5000).contains(&self.connector_m)
                && (1..=8).contains(&self.car_occupancy)
                && (1..=1440).contains(&self.sample_every_minutes)
                && self.max_samples <= 100_000
                && self.replay_units <= 10_000,
            "invalid S4 config",
        )?;
        check(
            [
                self.car_capacity_per_hour,
                self.walk_capacity_per_hour,
                self.cycle_capacity_per_hour,
                self.storage_car_per_km,
                self.storage_walk_per_km,
                self.storage_cycle_per_km,
            ]
            .iter()
            .all(|&v| v <= 100_000)
                && !self.provenance.is_empty()
                && self.provenance.len() <= 100
                && self.provenance.iter().all(Provenance::valid),
            "invalid capacity or provenance",
        )
    }
    fn capacity(&self, m: Mode) -> u32 {
        match m {
            Mode::Car => self.car_capacity_per_hour,
            Mode::Walk => self.walk_capacity_per_hour,
            Mode::Cycle => self.cycle_capacity_per_hour,
            Mode::Rail => 0,
        }
    }
    fn density(&self, m: Mode) -> u32 {
        match m {
            Mode::Car => self.storage_car_per_km,
            Mode::Walk => self.storage_walk_per_km,
            Mode::Cycle => self.storage_cycle_per_km,
            Mode::Rail => 0,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkOverride {
    pub edge_id: u64,
    pub mode: Mode,
    pub capacity_per_hour: Option<u32>,
    pub storage_units: Option<u32>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metrics {
    pub attempted_people: u64,
    pub completed_people: u64,
    pub queued_people: u64,
    pub in_path_people: u64,
    pub unreachable_people: u64,
    pub cancelled_people: u64,
    pub attempted_units: u64,
    pub completed_units: u64,
    pub queued_units: u64,
    pub in_path_units: u64,
    pub unreachable_units: u64,
    pub cancelled_units: u64,
    pub mean_travel_seconds: Option<u64>,
    pub mean_delay_seconds: Option<u64>,
    pub p90_travel_seconds: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkSummary {
    pub edge_id: u64,
    pub mode: Mode,
    pub from: usize,
    pub to: usize,
    pub capacity_per_hour: u32,
    pub storage_units: u32,
    pub entered_units: u64,
    pub exited_units: u64,
    pub peak_units: u32,
    pub blocked_ticks: u64,
    pub final_units: u32,
    pub wait_ticks_sum: u64,
    pub source_queue_units: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timeline {
    pub minute: u32,
    pub queued_people: u64,
    pub in_path_people: u64,
    pub completed_people: u64,
    pub queued_units: u64,
    pub in_path_units: u64,
    pub completed_units: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub minute: u32,
    pub id: u64,
    pub mode: Mode,
    pub edge_id: u64,
    pub progress_permille: u32,
    pub people: u32,
    pub queued: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkTime {
    pub minute: u32,
    pub edge_id: u64,
    pub mode: Mode,
    pub units: u32,
    pub queue_units: u32,
    pub source_queue_units: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HourSummary {
    pub hour: u32,
    pub mode: Mode,
    pub departed_people: u64,
    pub completed_people: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignmentSummary {
    pub totals: Metrics,
    pub links: Vec<LinkSummary>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub version: String,
    pub input_fingerprint: String,
    pub config: Config,
    pub limitations: Vec<String>,
    pub totals: Metrics,
    pub by_mode: [Metrics; 4],
    pub colocated_people: u64,
    pub links: Vec<LinkSummary>,
    pub timeline: Vec<Timeline>,
    pub samples: Vec<Sample>,
    pub hourly: Vec<HourSummary>,
    pub link_times: Vec<LinkTime>,
    pub link_times_truncated: bool,
    pub prior_assignment: Option<AssignmentSummary>,
    #[serde(default)]
    pub replay: ReplayTrace,
}
/// Replay is a visualization of actual mesoscopic events, not microscopic trajectories.
/// Every recorded unit retains its ID/mode for the entire simulated day.
/// Connector states are abstract: the road model does not locate a real path there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayState {
    Approach,
    SourceWaiting,
    Link,
    Egress,
    Completed,
    Unreachable,
    Cancelled,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaySpan {
    pub start_tick: u32,
    pub end_tick: u32,
    pub state: ReplayState,
    pub edge_id: Option<u64>,
    pub ready_tick: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayUnit {
    pub id: u64,
    pub mode: Mode,
    pub people: u32,
    pub from_place: u64,
    pub to_place: u64,
    pub depart_tick: u32,
    pub spans: Vec<ReplaySpan>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayMarker {
    pub id: u64,
    pub mode: Mode,
    pub people: u32,
    pub from_place: u64,
    pub to_place: u64,
    pub state: ReplayState,
    pub edge_id: Option<u64>,
    pub progress_permille: u32,
    pub queued: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayTrace {
    pub step_seconds: u32,
    pub horizon_tick: u32,
    pub eligible_units: u32,
    pub selected_units: u32,
    pub omitted_units: u32,
    pub segment_limit: usize,
    pub segments_total: usize,
    pub units: Vec<ReplayUnit>,
}
impl ReplayTrace {
    /// Fractional tick selects actual occupied link, with progress only up to
    /// its recorded ready tick. Queued markers stay at the true directed exit.
    /// No marker exists before a sampled unit's actual requested departure.
    pub fn at(&self, tick: f64) -> Vec<ReplayMarker> {
        if !tick.is_finite() {
            return vec![];
        }
        let t = tick.clamp(0., f64::from(self.horizon_tick));
        self.units
            .iter()
            .filter_map(|u| {
                let i = u.spans.partition_point(|s| f64::from(s.end_tick) <= t);
                let s = u.spans.get(i)?;
                if t < f64::from(s.start_tick) {
                    return None;
                }
                let (progress_permille, queued) = match s.state {
                    ReplayState::Link => {
                        let ready = s.ready_tick?;
                        let phase = ((t - f64::from(s.start_tick))
                            / f64::from(ready.saturating_sub(s.start_tick).max(1)))
                        .clamp(0., 1.);
                        ((phase * 1000.).floor() as u32, t >= f64::from(ready))
                    }
                    ReplayState::SourceWaiting => (0, true),
                    _ => (0, false),
                };
                Some(ReplayMarker {
                    id: u.id,
                    mode: u.mode,
                    people: u.people,
                    from_place: u.from_place,
                    to_place: u.to_place,
                    state: s.state,
                    edge_id: s.edge_id,
                    progress_permille,
                    queued,
                })
            })
            .collect()
    }
}
impl ReplayTrace {
    fn validate(
        &self,
        config: &Config,
        totals: &Metrics,
        links: &[LinkSummary],
    ) -> Result<(), String> {
        check(
            self.step_seconds == config.step_seconds
                && self.horizon_tick == config.horizon_minutes * 60 / config.step_seconds
                && self.segment_limit == REPLAY_SEGMENT_LIMIT
                && self.segments_total <= self.segment_limit
                && self.eligible_units as u64 <= totals.attempted_units
                && self.selected_units <= config.replay_units
                && self.selected_units as usize == self.units.len()
                && self.selected_units.checked_add(self.omitted_units) == Some(self.eligible_units)
                && self.units.windows(2).all(|w| w[0].id < w[1].id),
            "invalid replay LOD bounds",
        )?;
        let map = links
            .iter()
            .map(|l| ((l.edge_id, l.mode), l))
            .collect::<BTreeMap<_, _>>();
        let mut observed = BTreeMap::<(u64, Mode), (u64, u64)>::new();
        let mut count = 0usize;
        let mut final_people = [0u64; 5];
        let mut final_units = [0u64; 5];
        for u in &self.units {
            check(
                u.id > 0
                    && u.id <= totals.attempted_units
                    && u.people > 0
                    && u.people
                        <= if u.mode == Mode::Car {
                            config.car_occupancy
                        } else {
                            1
                        }
                    && u.from_place > 0
                    && u.to_place > 0
                    && u.depart_tick <= self.horizon_tick
                    && u.spans
                        .first()
                        .is_some_and(|s| s.start_tick == u.depart_tick)
                    && u.spans
                        .last()
                        .is_some_and(|s| s.end_tick == self.horizon_tick + 1),
                "invalid replay unit",
            )?;
            for (i, s) in u.spans.iter().enumerate() {
                count = count.checked_add(1).ok_or("replay span overflow")?;
                check(
                    count <= REPLAY_SEGMENT_LIMIT
                        && s.start_tick < s.end_tick
                        && s.end_tick <= self.horizon_tick + 1,
                    "invalid replay span time",
                )?;
                let link = if let Some(id) = s.edge_id {
                    Some(*map.get(&(id, u.mode)).ok_or("unknown replay link")?)
                } else {
                    None
                };
                let terminal = matches!(
                    s.state,
                    ReplayState::Completed | ReplayState::Unreachable | ReplayState::Cancelled
                );
                check(
                    if s.state == ReplayState::Link {
                        link.is_some()
                            && s.ready_tick.is_some_and(|r| {
                                r > s.start_tick
                                    && (s.end_tick == self.horizon_tick + 1 || r <= s.end_tick)
                            })
                    } else if s.state == ReplayState::SourceWaiting {
                        link.is_some() && s.ready_tick.is_none()
                    } else {
                        link.is_none() && s.ready_tick.is_none()
                    },
                    "invalid replay link/state",
                )?;
                if s.state == ReplayState::Link {
                    let entry = observed.entry((s.edge_id.unwrap(), u.mode)).or_default();
                    entry.0 += 1;
                    if s.end_tick <= self.horizon_tick {
                        entry.1 += 1;
                    }
                }
                if let Some(next) = u.spans.get(i + 1) {
                    check(
                        !terminal && s.end_tick == next.start_tick,
                        "replay span discontinuity",
                    )?;
                    let allowed = match s.state {
                        ReplayState::Approach => matches!(
                            next.state,
                            ReplayState::SourceWaiting
                                | ReplayState::Link
                                | ReplayState::Egress
                                | ReplayState::Completed
                        ),
                        ReplayState::SourceWaiting => {
                            next.state == ReplayState::Link && s.edge_id == next.edge_id
                        }
                        ReplayState::Link => match next.state {
                            ReplayState::Link => link
                                .zip(next.edge_id.and_then(|id| map.get(&(id, u.mode)).copied()))
                                .is_some_and(|(a, b)| a.to == b.from),
                            ReplayState::Egress | ReplayState::Completed => true,
                            _ => false,
                        },
                        ReplayState::Egress => next.state == ReplayState::Completed,
                        _ => false,
                    };
                    check(allowed, "invalid replay state transition")?;
                }
            }
            let s = u.spans.last().unwrap();
            let cat = match s.state {
                ReplayState::Completed => 0,
                ReplayState::SourceWaiting => 1,
                ReplayState::Link if s.ready_tick.unwrap() <= self.horizon_tick => 1,
                ReplayState::Approach | ReplayState::Egress | ReplayState::Link => 2,
                ReplayState::Unreachable => 3,
                ReplayState::Cancelled => 4,
            };
            final_people[cat] += u64::from(u.people);
            final_units[cat] += 1;
        }
        check(
            count == self.segments_total
                && observed.iter().all(|(key, (entry, exit))| {
                    map.get(key)
                        .is_some_and(|l| *entry <= l.entered_units && *exit <= l.exited_units)
                }),
            "replay link conservation",
        )?;
        check(
            final_people
                .into_iter()
                .zip([
                    totals.completed_people,
                    totals.queued_people,
                    totals.in_path_people,
                    totals.unreachable_people,
                    totals.cancelled_people,
                ])
                .all(|(n, max)| n <= max)
                && final_units
                    .into_iter()
                    .zip([
                        totals.completed_units,
                        totals.queued_units,
                        totals.in_path_units,
                        totals.unreachable_units,
                        totals.cancelled_units,
                    ])
                    .all(|(n, max)| n <= max),
            "replay horizon conservation",
        )
    }
}
struct Recorder {
    trace: ReplayTrace,
    slots: Vec<Option<usize>>,
    open: Vec<Option<ReplaySpan>>,
}
fn replay_hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
impl Recorder {
    fn new(
        units: &[Unit],
        places: &[(u64, u64)],
        step_seconds: u32,
        horizon_tick: u32,
        limit: u32,
    ) -> Self {
        let mut eligible = units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.depart <= horizon_tick)
            .map(|(i, u)| (replay_hash(u.id), i))
            .collect::<Vec<_>>();
        let eligible_units = eligible.len() as u32;
        eligible.sort_unstable();
        let mut trace = ReplayTrace {
            step_seconds,
            horizon_tick,
            eligible_units,
            selected_units: 0,
            omitted_units: eligible_units,
            segment_limit: REPLAY_SEGMENT_LIMIT,
            segments_total: 0,
            units: vec![],
        };
        let mut total_budget = 0usize;
        let mut slots = vec![None; units.len()];
        // Reserve an upper bound for each whole trace before recording (one
        // span per actual route edge plus approach/source/egress/terminal).
        // Never cut a trace mid-journey or manufacture missing positions.
        for (_, i) in eligible {
            if trace.units.len() >= limit as usize {
                break;
            }
            let u = &units[i];
            let budget = u
                .route
                .as_ref()
                .map_or(1, |r| r.edges.len().saturating_add(4));
            if total_budget.saturating_add(budget) > REPLAY_SEGMENT_LIMIT {
                continue;
            }
            total_budget += budget;
            slots[i] = Some(trace.units.len());
            trace.units.push(ReplayUnit {
                id: u.id,
                mode: u.mode,
                people: u.people,
                from_place: places[i].0,
                to_place: places[i].1,
                depart_tick: u.depart,
                spans: vec![],
            });
        }
        trace.selected_units = trace.units.len() as u32;
        trace.omitted_units = eligible_units - trace.selected_units;
        let open = vec![None; trace.units.len()];
        let mut r = Self { trace, slots, open };
        for (i, u) in units.iter().enumerate() {
            if r.slots[i].is_none() {
                continue;
            }
            let state = match u.state {
                State::Before => ReplayState::Approach,
                State::Unreachable => ReplayState::Unreachable,
                State::Cancelled => ReplayState::Cancelled,
                _ => unreachable!(),
            };
            r.transition(i, u.depart, state, None, None);
        }
        r
    }
    fn transition(
        &mut self,
        idx: usize,
        t: u32,
        state: ReplayState,
        edge_id: Option<u64>,
        ready_tick: Option<u32>,
    ) {
        let Some(slot) = self.slots[idx] else {
            return;
        };
        if let Some(mut old) = self.open[slot].take() {
            old.end_tick = t;
            if old.end_tick > old.start_tick {
                self.trace.units[slot].spans.push(old);
                self.trace.segments_total += 1;
            }
        }
        self.open[slot] = Some(ReplaySpan {
            start_tick: t,
            end_tick: t,
            state,
            edge_id,
            ready_tick,
        });
    }
    fn finish(mut self) -> ReplayTrace {
        let end = self.trace.horizon_tick + 1;
        for (slot, open) in self.open.into_iter().enumerate() {
            if let Some(mut span) = open {
                span.end_tick = end;
                if span.end_tick > span.start_tick {
                    self.trace.units[slot].spans.push(span);
                    self.trace.segments_total += 1;
                }
            }
        }
        self.trace.units.sort_by_key(|u| u.id);
        self.trace
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unreachable,
    Cancelled,
    Before,
    Waiting,
    Moving,
    After,
    Done,
}
#[derive(Debug)]
struct Path {
    edges: Vec<usize>,
    approach: u32,
    egress: u32,
    free_ticks: u32,
}
#[derive(Debug)]
struct Unit {
    id: u64,
    mode: Mode,
    people: u32,
    depart: u32,
    route: Option<Arc<Path>>,
    state: State,
    next: usize,
    entered: u32,
    ready: u32,
    done: u32,
}
struct Link {
    summary: LinkSummary,
    queue: VecDeque<usize>,
    travel_ticks: u32,
    credit: u64,
}
fn ticks(ms: u64, step: u32) -> u32 {
    ms.div_ceil(u64::from(step) * 1000).min(u64::from(u32::MAX)) as u32
}
fn key(edge: usize, mode: Mode) -> usize {
    edge * 4 + mode.index()
}
fn connector_ticks(mm: u64, step: u32) -> u32 {
    ticks(mm.saturating_mul(3600) / 4000, step)
}
// Same inbound-edge-state Dijkstra as S1, retaining a predecessor for path reconstruction.
fn tree(
    router: &Router,
    start: usize,
    mode: Mode,
    closed: &BTreeSet<u64>,
) -> (Vec<Option<usize>>, Vec<usize>) {
    let g = &router.graph;
    let mut nodes = vec![None; g.nodes.len()];
    let mut seen = vec![false; g.nodes.len()];
    let mut best = vec![u64::MAX; g.edges.len()];
    let mut prev = vec![usize::MAX; g.edges.len()];
    let mut q = BinaryHeap::from([Reverse((0u64, start, usize::MAX))]);
    while let Some(Reverse((cost, node, last))) = q.pop() {
        if last != usize::MAX && best[last] != cost {
            continue;
        }
        if !seen[node] {
            seen[node] = true;
            nodes[node] = Some(last);
        }
        for &index in &router.outgoing[node] {
            let e = &g.edges[index];
            if closed.contains(&e.corridor) {
                continue;
            }
            let Some(ms) = e.cost_ms[mode.index()] else {
                continue;
            };
            if mode == Mode::Car
                && last != usize::MAX
                && g.motor_turn_bans.contains(&(g.edges[last].id, e.id))
            {
                continue;
            }
            let v = cost.saturating_add(ms);
            if v < best[index] {
                best[index] = v;
                prev[index] = last;
                q.push(Reverse((v, e.to, index)));
            }
        }
    }
    (nodes, prev)
}
fn route(
    router: &mut Router,
    from: &Place,
    to: &Place,
    mode: Mode,
    c: &Config,
    closed: &BTreeSet<u64>,
    cache: &mut Option<(usize, Mode, Vec<Option<usize>>, Vec<usize>)>,
) -> Option<Path> {
    if mode == Mode::Rail {
        return None;
    } // no actual timetable; separate explicit transit pilot
    if from.x_mm == to.x_mm && from.y_mm == to.y_mm {
        return Some(Path {
            edges: vec![],
            approach: 0,
            egress: 0,
            free_ticks: 0,
        });
    }
    let (start, da) = router.anchor(from, mode, c.connector_m)?;
    let (end, db) = router.anchor(to, mode, c.connector_m)?;
    if cache
        .as_ref()
        .is_none_or(|(s, m, _, _)| *s != start || *m != mode)
    {
        let (nodes, prev) = tree(router, start, mode, closed);
        *cache = Some((start, mode, nodes, prev));
    }
    let (_, _, nodes, prev) = cache.as_ref()?;
    let mut last = nodes[end]?;
    let mut edges = vec![];
    while last != usize::MAX {
        edges.push(last);
        last = prev[last];
        if edges.len() > router.graph.edges.len() {
            return None;
        }
    }
    edges.reverse();
    let approach = connector_ticks(da, c.step_seconds);
    let egress = connector_ticks(db, c.step_seconds);
    let free_ticks = edges
        .iter()
        .fold(approach.saturating_add(egress), |sum, &i| {
            sum.saturating_add(ticks(
                router.graph.edges[i].cost_ms[mode.index()].unwrap(),
                c.step_seconds,
            ))
        });
    Some(Path {
        edges,
        approach,
        egress,
        free_ticks,
    })
}
fn enter(
    units: &mut [Unit],
    links: &mut [Option<Link>],
    active: &mut BTreeSet<usize>,
    idx: usize,
    link_id: usize,
    t: u32,
) {
    let l = links[link_id].as_mut().unwrap();
    l.queue.push_back(idx);
    l.summary.entered_units += 1;
    l.summary.peak_units = l.summary.peak_units.max(l.queue.len() as u32);
    let u = &mut units[idx];
    u.state = State::Moving;
    u.entered = t;
    u.ready = t.saturating_add(l.travel_ticks);
    // At least one step per directed arc; no same-tick teleport.
    active.insert(link_id);
}
fn complete(units: &mut [Unit], idx: usize, t: u32) {
    let u = &mut units[idx];
    u.state = State::Done;
    u.done = t;
}
fn classify(u: &Unit, t: u32) -> State {
    match u.state {
        State::Moving if u.ready <= t => State::Waiting,
        s => s,
    }
}
fn aggregate(units: &[Unit], t: u32, step: u32, mode: Option<Mode>) -> Metrics {
    let mut m = Metrics::default();
    let mut sum = 0u64;
    let mut delay = 0u64;
    let mut durations = vec![];
    for u in units.iter().filter(|u| mode.is_none_or(|x| u.mode == x)) {
        let p = u64::from(u.people);
        m.attempted_people += p;
        m.attempted_units += 1;
        match classify(u, t) {
            State::Done => {
                m.completed_people += p;
                m.completed_units += 1;
                let sec = u64::from(u.done - u.depart) * u64::from(step);
                sum += sec * p;
                delay += u64::from(
                    (u.done - u.depart).saturating_sub(u.route.as_ref().unwrap().free_ticks),
                ) * u64::from(step)
                    * p;
                durations.push((sec, p));
            }
            State::Unreachable => {
                m.unreachable_people += p;
                m.unreachable_units += 1;
            }
            State::Cancelled => {
                m.cancelled_people += p;
                m.cancelled_units += 1;
            }
            State::Waiting => {
                m.queued_people += p;
                m.queued_units += 1;
            }
            State::Before | State::Moving | State::After => {
                m.in_path_people += p;
                m.in_path_units += 1;
            }
        }
    }
    if m.completed_people > 0 {
        m.mean_travel_seconds = Some(sum / m.completed_people);
        m.mean_delay_seconds = Some(delay / m.completed_people);
        durations.sort_unstable();
        let target = (m.completed_people * 9).div_ceil(10);
        let mut cum = 0;
        for (sec, p) in durations {
            cum += p;
            if cum >= target {
                m.p90_travel_seconds = Some(sec);
                break;
            }
        }
    }
    m
}
pub fn run(
    graph: &Graph,
    places: &[Place],
    legs: &[Trip],
    config: &Config,
    closed: &BTreeSet<u64>,
    overrides: &[LinkOverride],
) -> Result<Report, String> {
    let first = run_pass(
        graph,
        places,
        legs,
        config,
        closed,
        overrides,
        &BTreeMap::new(),
        config.assignment_passes == 1,
    )?;
    if config.assignment_passes == 1 {
        return Ok(first);
    }
    let penalties = first
        .links
        .iter()
        .filter_map(|l| {
            let n = l.entered_units + u64::from(l.source_queue_units);
            let ms = l
                .wait_ticks_sum
                .saturating_mul(u64::from(config.step_seconds) * 1000)
                / n.max(1);
            (ms > 0).then_some(((l.edge_id, l.mode), ms.min(7_200_000)))
        })
        .collect::<BTreeMap<_, _>>();
    let mut report = run_pass(
        graph, places, legs, config, closed, overrides, &penalties, true,
    )?;
    report.prior_assignment = Some(AssignmentSummary {
        totals: first.totals,
        links: first.links,
    });
    report.validate()?;
    Ok(report)
}
fn run_pass(
    graph: &Graph,
    places: &[Place],
    legs: &[Trip],
    config: &Config,
    closed: &BTreeSet<u64>,
    overrides: &[LinkOverride],
    penalties: &BTreeMap<(u64, Mode), u64>,
    record_replay: bool,
) -> Result<Report, String> {
    graph.validate()?;
    config.validate()?;
    check(
        legs.len() <= 600_000 && places.len() <= 10_000 && graph.edges.len() <= 500_000,
        "S4 input limit",
    )?;
    let place_map = places.iter().map(|p| (p.id, p)).collect::<BTreeMap<_, _>>();
    check(
        place_map.len() == places.len() && places.iter().all(|p| p.id != 0 && p.provenance.valid()),
        "invalid or duplicate places",
    )?;
    let edge_map = graph
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id, i))
        .collect::<BTreeMap<_, _>>();
    let corridors = graph
        .edges
        .iter()
        .map(|e| e.corridor)
        .collect::<BTreeSet<_>>();
    check(
        closed.is_subset(&corridors)
            && unique(overrides.iter().map(|o| (o.edge_id, o.mode)))
            && overrides.len() <= graph.edges.len() * 4,
        "invalid closures/overrides",
    )?;
    for o in overrides {
        check(
            o.mode != Mode::Rail
                && edge_map
                    .get(&o.edge_id)
                    .is_some_and(|&i| graph.edges[i].cost_ms[o.mode.index()].is_some())
                && o.capacity_per_hour.is_none_or(|v| v <= 100_000)
                && o.storage_units.is_none_or(|v| v <= 100_000),
            "invalid modal link override",
        )?;
    }
    let o_map = overrides
        .iter()
        .map(|o| ((o.edge_id, o.mode), o))
        .collect::<BTreeMap<_, _>>();
    let mut links: Vec<Option<Link>> = std::iter::repeat_with(|| None)
        .take(graph.edges.len() * 4)
        .collect();
    for (i, e) in graph.edges.iter().enumerate() {
        for mode in Mode::ALL {
            let Some(ms) = e.cost_ms[mode.index()] else {
                continue;
            };
            if mode == Mode::Rail {
                continue;
            }
            let o = o_map.get(&(e.id, mode));
            let default_storage = (u64::from(config.density(mode))
                .saturating_mul(e.length_mm)
                .div_ceil(1_000_000))
            .min(100_000) as u32;
            let capacity = o
                .and_then(|o| o.capacity_per_hour)
                .unwrap_or(config.capacity(mode));
            let storage = o.and_then(|o| o.storage_units).unwrap_or(default_storage);
            links[key(i, mode)] = Some(Link {
                summary: LinkSummary {
                    edge_id: e.id,
                    mode,
                    from: e.from,
                    to: e.to,
                    capacity_per_hour: capacity,
                    storage_units: storage,
                    entered_units: 0,
                    exited_units: 0,
                    peak_units: 0,
                    blocked_ticks: 0,
                    final_units: 0,
                    wait_ticks_sum: 0,
                    source_queue_units: 0,
                },
                queue: VecDeque::new(),
                travel_ticks: ticks(ms, config.step_seconds).max(1),
                credit: 0,
            });
        }
    }
    let mut grouped = BTreeMap::<(Mode, u64, u64, u32), u32>::new();
    let mut colocated = 0u64;
    let mut home_ids = BTreeSet::new();
    for leg in legs {
        check(
            leg.person > 0
                && leg.departure_min < 1440
                && leg.arrival_min >= leg.departure_min
                && place_map.contains_key(&leg.from)
                && place_map.contains_key(&leg.to),
            "invalid S3 leg",
        )?;
        home_ids.insert(if leg.purpose == crate::residents::Purpose::Home {
            leg.to
        } else {
            leg.from
        });
        if let Some(mode) = leg.mode {
            *grouped
                .entry((mode, leg.from, leg.to, leg.departure_min))
                .or_default() += 1;
        } else {
            let a = place_map[&leg.from];
            let b = place_map[&leg.to];
            check(
                a.x_mm == b.x_mm && a.y_mm == b.y_mm && leg.travel_ms == 0,
                "invalid co-located leg",
            )?;
            colocated += 1;
        }
    }
    let horizon = config.horizon_minutes * 60 / config.step_seconds;
    let mut units = Vec::new();
    let mut unit_places = Vec::new();
    let mut weighted = graph.clone();
    for e in &mut weighted.edges {
        for mode in Mode::ALL {
            if let Some(cost) = e.cost_ms[mode.index()].as_mut() {
                *cost = cost.saturating_add(*penalties.get(&(e.id, mode)).unwrap_or(&0));
            }
        }
    }
    let mut router = Router::new(Arc::new(weighted.clone()));
    // S3 tours are home based. Search returns backwards from home on a
    // reversed directed graph; edges retain IDs and mode costs, prohibited
    // turn pairs reverse. Reversing the edge sequence recovers a valid
    // original path, with a deterministic tie policy. Avoid per-POI trees.
    let mut reversed_graph = weighted;
    for e in &mut reversed_graph.edges {
        std::mem::swap(&mut e.from, &mut e.to);
    }
    reversed_graph.motor_turn_bans = graph.motor_turn_bans.iter().map(|&(a, b)| (b, a)).collect();
    let mut reverse = Router::new(Arc::new(reversed_graph));
    let mut cache = None;
    let mut reverse_cache = None;
    let mut route_requests = grouped
        .keys()
        .map(|&(mode, from, to, _)| {
            let back = !home_ids.contains(&from) && home_ids.contains(&to);
            let (root, other) = if back { (to, from) } else { (from, to) };
            (mode, back, root, other)
        })
        .collect::<BTreeSet<_>>();
    let mut paths = BTreeMap::new();
    let mut path_references = 0usize;
    for (mode, back, root, other) in std::mem::take(&mut route_requests) {
        let path = if back {
            route(
                &mut reverse,
                place_map[&root],
                place_map[&other],
                mode,
                config,
                closed,
                &mut reverse_cache,
            )
            .map(|mut p| {
                p.edges.reverse();
                std::mem::swap(&mut p.approach, &mut p.egress);
                p
            })
        } else {
            route(
                &mut router,
                place_map[&root],
                place_map[&other],
                mode,
                config,
                closed,
                &mut cache,
            )
        }
        .map(|mut path| {
            // Choice penalties never alter the physical simulation's free-flow time.
            path.free_ticks =
                path.edges
                    .iter()
                    .fold(path.approach.saturating_add(path.egress), |sum, &i| {
                        sum.saturating_add(ticks(
                            graph.edges[i].cost_ms[mode.index()].unwrap(),
                            config.step_seconds,
                        ))
                    });
            Arc::new(path)
        });
        path_references =
            path_references.saturating_add(path.as_ref().map_or(0, |p| p.edges.len()));
        check(path_references <= 20_000_000, "S4 route memory limit")?;
        let (from, to) = if back { (other, root) } else { (root, other) };
        paths.insert((mode, from, to), path);
    }
    drop(reverse);
    drop(reverse_cache);
    let mut release = BTreeMap::<u32, Vec<usize>>::new();
    let mut finish = BTreeMap::<u32, Vec<usize>>::new();
    for ((mode, from, to, minute), people) in grouped {
        let depart = minute * 60 / config.step_seconds;
        let current_route = &paths[&(mode, from, to)];
        let occ = if mode == Mode::Car {
            config.car_occupancy
        } else {
            1
        };
        let mut left = people;
        while left > 0 {
            let riders = left.min(occ);
            left -= riders;
            let idx = units.len();
            let state = if depart >= horizon {
                State::Cancelled
            } else if current_route.is_none() {
                State::Unreachable
            } else {
                State::Before
            };
            let u = Unit {
                id: idx as u64 + 1,
                mode,
                people: riders,
                depart,
                route: current_route.clone(),
                state,
                next: 0,
                entered: 0,
                ready: 0,
                done: 0,
            };
            if state == State::Before {
                let at = depart.saturating_add(u.route.as_ref().unwrap().approach);
                release.entry(at).or_default().push(idx);
            }
            units.push(u);
            unit_places.push((from, to));
        }
    }
    drop(router);
    drop(cache);
    drop(paths);
    let mut recorder = Recorder::new(
        &units,
        &unit_places,
        config.step_seconds,
        horizon,
        if record_replay {
            config.replay_units
        } else {
            0
        },
    );
    drop(unit_places);
    let mut active = BTreeSet::<usize>::new();
    let mut waiting = BTreeMap::<usize, VecDeque<usize>>::new();
    let mut timeline = vec![];
    let mut samples = vec![];
    let mut link_times = vec![];
    let mut truncated = false;
    let period = config.sample_every_minutes * 60 / config.step_seconds;
    let mut hourly = BTreeMap::<(u32, Mode), (u64, u64)>::new();
    for u in &units {
        if u.state != State::Cancelled {
            hourly
                .entry((u.depart * config.step_seconds / 3600, u.mode))
                .or_default()
                .0 += u64::from(u.people);
        }
    }
    for t in 0..=horizon {
        if let Some(done) = finish.remove(&t) {
            for idx in done {
                complete(&mut units, idx, t);
                recorder.transition(idx, t, ReplayState::Completed, None, None);
            }
        }
        // Only occupied links are visited. Fixed stable link order and strict FIFO.
        if t > 0 {
            let list = active.iter().copied().collect::<Vec<_>>();
            for k in list {
                if links[k].as_ref().unwrap().queue.is_empty() {
                    active.remove(&k);
                    continue;
                }
                let increment = u64::from(links[k].as_ref().unwrap().summary.capacity_per_hour)
                    * u64::from(config.step_seconds);
                let l = links[k].as_mut().unwrap();
                // Fractional carry, capped idle/blocked burst (one token plus this tick).
                l.credit = l.credit.saturating_add(increment).min(3600 + increment);
                loop {
                    let l = links[k].as_ref().unwrap();
                    let Some(&idx) = l.queue.front() else { break };
                    if units[idx].ready > t {
                        break;
                    }
                    if l.credit < 3600 {
                        links[k].as_mut().unwrap().summary.blocked_ticks += 1;
                        break;
                    }
                    let u = &units[idx];
                    let path = u.route.as_ref().unwrap();
                    let next = path.edges.get(u.next + 1).map(|&i| key(i, u.mode));
                    if let Some(n) = next {
                        let dest = links[n].as_ref().unwrap();
                        if dest.queue.len() >= dest.summary.storage_units as usize {
                            links[k].as_mut().unwrap().summary.blocked_ticks += 1;
                            break;
                        }
                    }
                    let l = links[k].as_mut().unwrap();
                    l.queue.pop_front();
                    l.summary.wait_ticks_sum += u64::from(t.saturating_sub(units[idx].ready));
                    l.credit -= 3600;
                    l.summary.exited_units += 1;
                    if let Some(n) = next {
                        units[idx].next += 1;
                        enter(&mut units, &mut links, &mut active, idx, n, t);
                        recorder.transition(
                            idx,
                            t,
                            ReplayState::Link,
                            Some(links[n].as_ref().unwrap().summary.edge_id),
                            Some(units[idx].ready),
                        );
                    } else {
                        let egress = path.egress;
                        units[idx].state = State::After;
                        if egress == 0 {
                            complete(&mut units, idx, t);
                            recorder.transition(idx, t, ReplayState::Completed, None, None);
                        } else {
                            recorder.transition(idx, t, ReplayState::Egress, None, None);
                            finish
                                .entry(t.saturating_add(egress))
                                .or_default()
                                .push(idx);
                        }
                    }
                }
                if links[k].as_ref().unwrap().queue.is_empty() {
                    links[k].as_mut().unwrap().credit = 0;
                    active.remove(&k);
                }
            }
        }
        if let Some(arrivals) = release.remove(&t) {
            for idx in arrivals {
                let u = &mut units[idx];
                let p = u.route.as_ref().unwrap();
                if let Some(&e) = p.edges.first() {
                    u.state = State::Waiting;
                    u.ready = t;
                    waiting.entry(key(e, u.mode)).or_default().push_back(idx);
                    recorder.transition(
                        idx,
                        t,
                        ReplayState::SourceWaiting,
                        Some(graph.edges[e].id),
                        None,
                    );
                } else {
                    u.state = State::After;
                    if p.egress == 0 {
                        complete(&mut units, idx, t);
                        recorder.transition(idx, t, ReplayState::Completed, None, None);
                    } else {
                        recorder.transition(idx, t, ReplayState::Egress, None, None);
                        finish
                            .entry(t.saturating_add(p.egress))
                            .or_default()
                            .push(idx);
                    }
                }
            }
        }
        // Entry is storage-limited; unadmitted units remain at their source FIFO.
        waiting.retain(|&k, q| {
            let l = links[k].as_ref().unwrap();
            let slots = (l.summary.storage_units as usize).saturating_sub(l.queue.len());
            for _ in 0..slots.min(q.len()) {
                if let Some(idx) = q.pop_front() {
                    links[k].as_mut().unwrap().summary.wait_ticks_sum +=
                        u64::from(t.saturating_sub(units[idx].ready));
                    enter(&mut units, &mut links, &mut active, idx, k, t);
                    recorder.transition(
                        idx,
                        t,
                        ReplayState::Link,
                        Some(links[k].as_ref().unwrap().summary.edge_id),
                        Some(units[idx].ready),
                    );
                }
            }
            !q.is_empty()
        });
        if t % period == 0 || t == horizon {
            let minute = t * config.step_seconds / 60;
            let mut row = Timeline {
                minute,
                queued_people: 0,
                in_path_people: 0,
                completed_people: 0,
                queued_units: 0,
                in_path_units: 0,
                completed_units: 0,
            };
            for u in &units {
                if u.depart > t {
                    continue;
                }
                let p = u64::from(u.people);
                match classify(u, t) {
                    State::Done => {
                        row.completed_people += p;
                        row.completed_units += 1;
                    }
                    State::Waiting => {
                        row.queued_people += p;
                        row.queued_units += 1;
                    }
                    State::Before | State::Moving | State::After => {
                        row.in_path_people += p;
                        row.in_path_units += 1;
                    }
                    _ => {}
                }
            }
            timeline.push(row);
            // Even deterministic sampling budget across all snapshots rather than fill at peak 1.
            let snapshots = (horizon / period + 2).max(1);
            let per_snapshot = config.max_samples.div_ceil(snapshots) as usize;
            let occup = active
                .iter()
                .map(|&k| links[k].as_ref().unwrap().queue.len())
                .sum::<usize>();
            let stride = occup.div_ceil(per_snapshot.max(1)).max(1);
            let mut position = 0;
            let snapshot_links = active
                .iter()
                .copied()
                .chain(waiting.keys().copied())
                .collect::<BTreeSet<_>>();
            for k in snapshot_links {
                let l = links[k].as_ref().unwrap();
                let q = l.queue.iter().filter(|&&idx| units[idx].ready <= t).count() as u32;
                if link_times.len() < 500_000 {
                    link_times.push(LinkTime {
                        minute,
                        edge_id: l.summary.edge_id,
                        mode: l.summary.mode,
                        units: l.queue.len() as u32,
                        queue_units: q,
                        source_queue_units: waiting.get(&k).map_or(0, |q| q.len() as u32),
                    });
                } else {
                    truncated = true;
                }
                for &idx in &l.queue {
                    if per_snapshot > 0
                        && position % stride == 0
                        && samples.len() < config.max_samples as usize
                    {
                        let u = &units[idx];
                        let progress = ((t - u.entered).saturating_mul(1000)
                            / l.travel_ticks.max(1))
                        .min(1000);
                        samples.push(Sample {
                            minute,
                            id: u.id,
                            mode: u.mode,
                            edge_id: l.summary.edge_id,
                            progress_permille: progress,
                            people: u.people,
                            queued: u.ready <= t,
                        });
                    }
                    position += 1;
                }
            }
        }
    }
    for u in &units {
        if u.state == State::Done {
            hourly
                .entry((u.done * config.step_seconds / 3600, u.mode))
                .or_default()
                .1 += u64::from(u.people);
        }
    }
    // Include residual waiting at horizon; moving units still in free-flow transit
    // do not count as queue delay. Source queues attributed to their first link.
    for (&k, q) in &waiting {
        let l = links[k].as_mut().unwrap();
        l.summary.source_queue_units = q.len() as u32;
        for &idx in q {
            l.summary.wait_ticks_sum += u64::from(horizon.saturating_sub(units[idx].ready));
        }
    }
    for &k in &active {
        let l = links[k].as_mut().unwrap();
        for &idx in &l.queue {
            l.summary.wait_ticks_sum += u64::from(horizon.saturating_sub(units[idx].ready));
        }
    }
    let totals = aggregate(&units, horizon, config.step_seconds, None);
    let by_mode = Mode::ALL.map(|m| aggregate(&units, horizon, config.step_seconds, Some(m)));
    let mut output_links = links
        .into_iter()
        .flatten()
        .filter(|l| {
            l.summary.entered_units > 0
                || l.summary.source_queue_units > 0
                || o_map.contains_key(&(l.summary.edge_id, l.summary.mode))
        })
        .map(|mut l| {
            l.summary.final_units = l.queue.len() as u32;
            l.summary
        })
        .collect::<Vec<_>>();
    output_links.sort_by_key(|l| (l.edge_id, l.mode));
    let report=Report{version:VERSION.into(),input_fingerprint:super::fingerprint(&(VERSION,graph,places,legs,config,closed,overrides))?,config:config.clone(),limitations:vec![
        "Physical legs only; co-located S3 visits separately counted. Cars are hypothetical pooled passenger-equivalent vehicles at identical OD/departure; walks/cycles one person per unit. No verified transit timetable, no car ownership inference.".into(),
        "Preassigned directed paths (S1 free flow, or one optional second static pass with previous modeled mean link wait penalties capped at two hours), nearest ground anchor and 4 km/h connector; closure route search respects turn bans. No equilibrium guarantee, en-route rerouting, lane changes, microscopic trajectories, intersections/signals or cross-mode capacity interaction. Opposing directions are independent links, no shared one-lane passing conflict or inferred lane counts.".into(),
        "FIFO finite storage/throughput per directed modal link. Free flow rounded up per link to tick; delay relative to this discrete free flow, not observed congestion. Entries storage-limited, discharge uses fractional token credit; deterministic link order resolves same-tick ties.".into(),
        "The active day is open-loop: departures fixed from S3; late arrivals do not regenerate diaries. Queue/in-path at horizon retained, never silently teleported. Hourly departures are requested departures, including unreachable, not measured vehicles passing a counter. Link-time snapshots include active and source-waiting links; in-link occupancy and pending source units separate; missing rows idle unless truncated. Transit pilot separate and not congestion-coupled.".into(),
        "Replay is a fixed deterministic LOD sample of whole simulated units, not a traffic count. Only actual link entry/ready/exit events interpolate along directed graph arcs; queues stay at link exits; approach/egress connectors are abstract. No independently shuffled or invented trajectories.".into(),
    ],totals,by_mode,colocated_people:colocated,links:output_links,timeline,samples,hourly:hourly.into_iter().map(|((hour,mode),(departed_people,completed_people))|HourSummary{hour,mode,departed_people,completed_people}).collect(),link_times,link_times_truncated:truncated,prior_assignment:None,replay:recorder.finish()};
    report.validate_inner()?;
    Ok(report)
}
impl Metrics {
    fn validate(&self) -> bool {
        if [
            self.attempted_people,
            self.completed_people,
            self.queued_people,
            self.in_path_people,
            self.unreachable_people,
            self.cancelled_people,
            self.attempted_units,
            self.completed_units,
            self.queued_units,
            self.in_path_units,
            self.unreachable_units,
            self.cancelled_units,
        ]
        .iter()
        .any(|&x| x > 600_000)
        {
            return false;
        }
        self.attempted_people
            == self.completed_people
                + self.queued_people
                + self.in_path_people
                + self.unreachable_people
                + self.cancelled_people
            && self.attempted_units
                == self.completed_units
                    + self.queued_units
                    + self.in_path_units
                    + self.unreachable_units
                    + self.cancelled_units
            && self.attempted_people >= self.attempted_units
            && self.mean_travel_seconds.is_some() == (self.completed_people > 0)
            && self.mean_delay_seconds.is_some() == (self.completed_people > 0)
            && self.p90_travel_seconds.is_some() == (self.completed_people > 0)
    }
}
impl Report {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_inner()?;
        check(
            self.prior_assignment.is_some() == (self.config.assignment_passes == 2),
            "assignment pass mismatch",
        )?;
        if let Some(prior) = &self.prior_assignment {
            check(
                prior.totals.validate()
                    && prior.totals.attempted_people == self.totals.attempted_people
                    && prior.totals.attempted_units == self.totals.attempted_units
                    && unique(prior.links.iter().map(|l| (l.edge_id, l.mode)))
                    && prior.links.iter().all(|l| {
                        Some(l.entered_units)
                            == l.exited_units.checked_add(u64::from(l.final_units))
                            && l.peak_units <= l.storage_units
                            && l.final_units <= l.peak_units
                    }),
                "prior assignment conservation",
            )?;
        }
        Ok(())
    }
    fn validate_inner(&self) -> Result<(), String> {
        self.config.validate()?;
        self.replay
            .validate(&self.config, &self.totals, &self.links)?;
        check(
            self.version == VERSION
                && self.totals.validate()
                && self.by_mode.iter().all(Metrics::validate),
            "S4 conservation",
        )?;
        for f in [
            |m: &Metrics| m.attempted_people,
            |m: &Metrics| m.completed_people,
            |m: &Metrics| m.queued_people,
            |m: &Metrics| m.in_path_people,
            |m: &Metrics| m.unreachable_people,
            |m: &Metrics| m.cancelled_people,
            |m: &Metrics| m.attempted_units,
            |m: &Metrics| m.completed_units,
            |m: &Metrics| m.queued_units,
            |m: &Metrics| m.in_path_units,
            |m: &Metrics| m.unreachable_units,
            |m: &Metrics| m.cancelled_units,
        ] {
            check(
                self.by_mode.iter().map(f).sum::<u64>() == f(&self.totals),
                "mode conservation",
            )?;
        }
        check(
            unique(self.links.iter().map(|l| (l.edge_id, l.mode)))
                && self.links.iter().all(|l| {
                    Some(l.entered_units) == l.exited_units.checked_add(u64::from(l.final_units))
                        && l.peak_units <= l.storage_units
                        && l.final_units <= l.peak_units
                }),
            "link conservation/storage",
        )?;
        check(
            self.timeline.last().is_some_and(|r| {
                r.minute == self.config.horizon_minutes
                    && r.completed_people == self.totals.completed_people
                    && r.queued_people == self.totals.queued_people
                    && r.in_path_people == self.totals.in_path_people
                    && r.completed_units == self.totals.completed_units
                    && r.queued_units == self.totals.queued_units
                    && r.in_path_units == self.totals.in_path_units
            }),
            "final timeline conservation",
        )?;
        check(
            self.timeline.windows(2).all(|r| {
                r[0].minute < r[1].minute && r[0].completed_people <= r[1].completed_people
            }) && self.samples.len() <= self.config.max_samples as usize
                && self
                    .samples
                    .iter()
                    .all(|s| s.progress_permille <= 1000 && s.people > 0)
                && self.link_times.len() <= 500_000
                && self
                    .link_times
                    .iter()
                    .all(|r| r.queue_units <= r.units && r.source_queue_units <= 600_000),
            "invalid timeline/sample",
        )?;
        check(
            self.hourly.iter().all(|r| {
                r.departed_people <= 600_000 && r.completed_people <= 600_000 && r.hour <= 48
            }) && unique(self.hourly.iter().map(|r| (r.hour, r.mode))),
            "hourly count bounds",
        )?;
        check(
            self.hourly.iter().map(|r| r.departed_people).sum::<u64>()
                == self.totals.attempted_people - self.totals.cancelled_people
                && self.hourly.iter().map(|r| r.completed_people).sum::<u64>()
                    == self.totals.completed_people,
            "hourly conservation",
        )?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::residents::Purpose;
    fn p(id: u64, x: i64) -> Place {
        Place {
            id,
            label: format!("synthetic {id}"),
            x_mm: x,
            y_mm: 0,
            provenance: Provenance {
                source: "test".into(),
                vintage: "synthetic".into(),
                basis: "fixture".into(),
                conditional: true,
            },
        }
    }
    fn graph() -> Graph {
        Graph {
            nodes: vec![
                Node {
                    x_mm: 0,
                    y_mm: 0,
                    layer: 0,
                },
                Node {
                    x_mm: 100_000,
                    y_mm: 0,
                    layer: 0,
                },
                Node {
                    x_mm: 200_000,
                    y_mm: 0,
                    layer: 0,
                },
            ],
            edges: vec![
                Edge {
                    id: 1,
                    corridor: 1,
                    from: 0,
                    to: 1,
                    length_mm: 100_000,
                    cost_ms: [Some(1000), Some(1000), Some(1000), None],
                },
                Edge {
                    id: 2,
                    corridor: 2,
                    from: 1,
                    to: 2,
                    length_mm: 100_000,
                    cost_ms: [Some(1000), Some(1000), Some(1000), None],
                },
            ],
            motor_turn_bans: BTreeSet::new(),
        }
    }
    fn trip(person: u32, from: u64, to: u64, mode: Mode, departure_min: u32) -> Trip {
        Trip {
            person,
            from,
            to,
            purpose: Purpose::Work,
            mode: Some(mode),
            departure_min,
            arrival_min: departure_min + 1,
            travel_ms: 1000,
        }
    }
    fn config() -> Config {
        Config {
            step_seconds: 1,
            horizon_minutes: 60,
            car_occupancy: 1,
            storage_car_per_km: 10000,
            max_samples: 10000,
            sample_every_minutes: 1,
            ..Default::default()
        }
    }
    #[test]
    fn replay_whole_unit_budget_bound() {
        // Huge synthetic path only exercises reservation, not transport.
        // Two 250000-edge trajectories would exceed the 500000-span cap.
        let route = Arc::new(Path {
            edges: vec![0; 250_000],
            approach: 0,
            egress: 0,
            free_ticks: 250_000,
        });
        let units = (1..=3)
            .map(|id| Unit {
                id,
                mode: Mode::Walk,
                people: 1,
                depart: 0,
                route: Some(route.clone()),
                state: State::Before,
                next: 0,
                entered: 0,
                ready: 0,
                done: 0,
            })
            .collect::<Vec<_>>();
        let t = Recorder::new(&units, &[(1, 2); 3], 1, 600, 3).finish();
        assert_eq!(t.eligible_units, 3);
        assert_eq!(t.selected_units, 1);
        assert_eq!(t.omitted_units, 2);
        assert_eq!(t.units[0].spans.len(), 1);
        assert_eq!(t.units[0].spans[0].end_tick, 601);
        assert!(t.segments_total <= REPLAY_SEGMENT_LIMIT);
    }
    #[test]
    fn replay_actual_spans_progress_queue_and_conservation() {
        let g = graph();
        let places = vec![p(1, 0), p(2, 100_000), p(3, 200_000)];
        let legs = vec![
            trip(1, 1, 3, Mode::Car, 0),
            trip(2, 1, 2, Mode::Car, 1),
            trip(3, 1, 2, Mode::Walk, 0),
        ];
        let c = Config {
            horizon_minutes: 5,
            replay_units: 100,
            ..config()
        };
        let o = [
            LinkOverride {
                edge_id: 1,
                mode: Mode::Car,
                capacity_per_hour: Some(600),
                storage_units: Some(1),
            },
            LinkOverride {
                edge_id: 2,
                mode: Mode::Car,
                capacity_per_hour: Some(0),
                storage_units: Some(0),
            },
        ];
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &o).unwrap();
        assert_eq!(r.replay.selected_units, 3);
        assert_eq!(r.replay.omitted_units, 0);
        let car = r
            .replay
            .units
            .iter()
            .find(|u| u.mode == Mode::Car && u.to_place == 3)
            .unwrap();
        let first = r
            .replay
            .at(0.5)
            .into_iter()
            .find(|u| u.id == car.id)
            .unwrap();
        assert_eq!(
            (
                first.state,
                first.edge_id,
                first.progress_permille,
                first.queued
            ),
            (ReplayState::Link, Some(1), 500, false)
        );
        let stopped = r
            .replay
            .at(1.0)
            .into_iter()
            .find(|u| u.id == car.id)
            .unwrap();
        assert_eq!(
            (stopped.edge_id, stopped.progress_permille, stopped.queued),
            (Some(1), 1000, true)
        );
        let end = r.replay.at(300.);
        assert_eq!(end.iter().filter(|m| m.queued).count(), 2);
        assert!(end.iter().any(|m| m.state == ReplayState::SourceWaiting
            && m.edge_id == Some(1)
            && m.progress_permille == 0));
        assert_eq!(
            end.iter()
                .filter(|m| m.state == ReplayState::Completed)
                .count(),
            1
        );
        let no_trace = run(
            &g,
            &places,
            &legs,
            &Config {
                replay_units: 0,
                ..c.clone()
            },
            &BTreeSet::new(),
            &o,
        )
        .unwrap();
        assert_eq!(r.totals, no_trace.totals);
        assert_eq!(r.by_mode, no_trace.by_mode);
        assert_eq!(r.links, no_trace.links);
        assert_eq!(r.timeline, no_trace.timeline);
        assert_eq!(r.samples, no_trace.samples);
        assert_eq!(r.link_times, no_trace.link_times);
        assert_eq!(
            r.replay,
            run(&g, &places, &legs, &c, &BTreeSet::new(), &o)
                .unwrap()
                .replay
        );
        let subset = run(
            &g,
            &places,
            &legs,
            &Config {
                replay_units: 1,
                ..c.clone()
            },
            &BTreeSet::new(),
            &o,
        )
        .unwrap();
        assert_eq!(subset.replay.units.len(), 1);
        assert_eq!(subset.replay.omitted_units, 2);
        assert!(r.replay.units.contains(&subset.replay.units[0]));
        let mut corrupted = r;
        corrupted.replay.units[0].spans[0].edge_id = Some(999);
        assert!(corrupted.validate().is_err());
    }
    #[test]
    fn replay_completed_path_continuity_and_abstract_connectors() {
        let mut g = graph();
        g.nodes[0].x_mm = 5_000;
        g.nodes[2].x_mm = 195_000;
        let places = vec![p(1, 0), p(3, 200_000)];
        let legs = vec![trip(1, 1, 3, Mode::Car, 1)];
        let c = Config {
            car_capacity_per_hour: 3600,
            replay_units: 1,
            ..config()
        };
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap();
        let u = &r.replay.units[0];
        assert_eq!(
            u.spans.iter().map(|s| s.state).collect::<Vec<_>>(),
            vec![
                ReplayState::Approach,
                ReplayState::Link,
                ReplayState::Link,
                ReplayState::Egress,
                ReplayState::Completed
            ]
        );
        assert!(r.replay.at(59.).is_empty());
        let a = r.replay.at(60.);
        assert_eq!(a[0].state, ReplayState::Approach);
        assert_eq!(a[0].edge_id, None);
        let e = u
            .spans
            .iter()
            .find(|s| s.state == ReplayState::Egress)
            .unwrap();
        assert_eq!(r.replay.at(f64::from(e.start_tick))[0].edge_id, None);
        assert_eq!(
            r.replay.at(f64::from(r.replay.horizon_tick))[0].state,
            ReplayState::Completed
        );
        let json = serde_json::to_string(&r).unwrap();
        let loaded: Report = serde_json::from_str(&json).unwrap();
        assert_eq!(r, loaded);
        loaded.validate().unwrap();
    }
    #[test]
    fn six_hundred_per_hour_exact_throughput_and_horizon() {
        let graph = graph();
        let places = vec![p(1, 0), p(2, 100_000)];
        let legs = (1..=1000)
            .map(|i| trip(i, 1, 2, Mode::Car, 0))
            .collect::<Vec<_>>();
        let c = config();
        let r = run(&graph, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap();
        assert_eq!(r.totals.attempted_units, 1000);
        assert_eq!(r.totals.completed_units, 600);
        assert_eq!(r.totals.queued_units, 400);
        assert_eq!(r.totals.in_path_units, 0);
        assert_eq!(r.links[0].peak_units, 1000);
        assert_eq!(r.links[0].final_units, 400);
        assert_eq!(r.links[0].exited_units, 600);
        assert_eq!(
            r,
            run(&graph, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap()
        );
        println!(
            "bottleneck 600/h: completed {}, queued {}, mean delay {:?}",
            r.totals.completed_units, r.totals.queued_units, r.totals.mean_delay_seconds
        );
    }
    #[test]
    fn zero_capacity_spillback_and_fifo() {
        let g = graph();
        let places = vec![p(1, 0), p(2, 100_000), p(3, 200_000)];
        // Head to downstream link, second traveller to first link's exit. Both arrive
        // same minute; lexicographic grouped route ordering puts shorter OD first,
        // so depart the shorter trip one minute later to test FIFO spillback.
        let legs = vec![
            trip(1, 1, 3, Mode::Car, 0),
            trip(2, 1, 2, Mode::Car, 1),
            trip(3, 1, 2, Mode::Car, 1),
        ];
        let c = Config {
            horizon_minutes: 5,
            ..config()
        };
        let overrides = [
            LinkOverride {
                edge_id: 1,
                mode: Mode::Car,
                capacity_per_hour: Some(600),
                storage_units: Some(2),
            },
            LinkOverride {
                edge_id: 2,
                mode: Mode::Car,
                capacity_per_hour: Some(0),
                storage_units: Some(0),
            },
        ];
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &overrides).unwrap();
        assert_eq!(r.totals.completed_people, 0);
        assert_eq!(r.totals.queued_people, 3);
        let x = r.links.iter().find(|l| l.edge_id == 1).unwrap();
        assert_eq!(x.final_units, 2);
        assert_eq!(x.exited_units, 0);
        assert!(x.blocked_ticks > 0);
        let zero = run(
            &g,
            &places,
            &legs,
            &c,
            &BTreeSet::new(),
            &[LinkOverride {
                edge_id: 1,
                mode: Mode::Car,
                capacity_per_hour: Some(0),
                storage_units: Some(1),
            }],
        )
        .unwrap();
        assert_eq!(zero.totals.queued_people, 3);
        assert_eq!(zero.totals.completed_people, 0);
        assert_eq!(zero.links[0].final_units, 1);
        let source_only = run(
            &g,
            &places,
            &legs,
            &c,
            &BTreeSet::new(),
            &[LinkOverride {
                edge_id: 1,
                mode: Mode::Car,
                capacity_per_hour: Some(0),
                storage_units: Some(0),
            }],
        )
        .unwrap();
        let snapshot = source_only
            .link_times
            .iter()
            .find(|x| x.minute == 5 && x.edge_id == 1)
            .unwrap();
        assert_eq!(snapshot.units, 0);
        assert_eq!(snapshot.queue_units, 0);
        assert_eq!(snapshot.source_queue_units, 3);
    }
    #[test]
    fn route_closure_oneway_turn_modes_occupancy() {
        let mut g = graph();
        g.motor_turn_bans.insert((1, 2));
        let places = vec![p(1, 0), p(2, 100_000), p(3, 200_000)];
        let mut legs = (1..=5)
            .map(|i| trip(i, 1, 2, Mode::Car, 0))
            .collect::<Vec<_>>();
        legs.extend([
            trip(6, 1, 3, Mode::Car, 0),
            trip(7, 3, 1, Mode::Walk, 0),
            trip(8, 1, 3, Mode::Walk, 0),
            trip(9, 1, 3, Mode::Cycle, 0),
            trip(10, 1, 2, Mode::Rail, 0),
            trip(11, 1, 2, Mode::Car, 90),
        ]);
        let c = Config {
            car_occupancy: 2,
            ..config()
        };
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap();
        assert_eq!(r.totals.attempted_people, 11);
        assert_eq!(r.by_mode[Mode::Car.index()].attempted_units, 5);
        assert_eq!(r.by_mode[Mode::Car.index()].completed_units, 3);
        assert_eq!(r.by_mode[Mode::Car.index()].completed_people, 5);
        assert_eq!(r.totals.unreachable_people, 3);
        assert_eq!(r.totals.cancelled_people, 1);
        assert_eq!(r.totals.completed_people, 7);
        let closed = run(&g, &places, &legs, &c, &BTreeSet::from([1]), &[]).unwrap();
        assert_eq!(closed.totals.completed_people, 0);
        assert_eq!(closed.totals.unreachable_people, 10);
        // Turn ban applies only to motor mode.
        let walk = r
            .links
            .iter()
            .find(|l| l.edge_id == 2 && l.mode == Mode::Walk)
            .unwrap();
        assert_eq!(walk.exited_units, 1);
        let mut corrupt = r.clone();
        corrupt.totals.completed_people += 1;
        assert!(corrupt.validate().is_err());
    }
    #[test]
    fn bounded_static_reassignment_avoids_prior_queue() {
        let mut g = graph();
        // Fast one-link bottleneck versus slower two-link detour.
        g.edges.push(Edge {
            id: 3,
            corridor: 3,
            from: 0,
            to: 2,
            length_mm: 200_000,
            cost_ms: [None, Some(1000), None, None],
        });
        g.edges[0].cost_ms[Mode::Car.index()] = Some(30_000);
        g.edges[1].cost_ms[Mode::Car.index()] = Some(30_000);
        let places = vec![p(1, 0), p(3, 200_000)];
        let legs = (1..=1000)
            .map(|i| trip(i, 1, 3, Mode::Car, 0))
            .collect::<Vec<_>>();
        let cfg = Config {
            assignment_passes: 2,
            ..config()
        };
        let over = [
            LinkOverride {
                edge_id: 3,
                mode: Mode::Car,
                capacity_per_hour: Some(60),
                storage_units: Some(10),
            },
            LinkOverride {
                edge_id: 1,
                mode: Mode::Car,
                capacity_per_hour: Some(3600),
                storage_units: Some(1000),
            },
            LinkOverride {
                edge_id: 2,
                mode: Mode::Car,
                capacity_per_hour: Some(3600),
                storage_units: Some(1000),
            },
        ];
        let before = g.clone();
        let r = run(&g, &places, &legs, &cfg, &BTreeSet::new(), &over).unwrap();
        let prior = r.prior_assignment.as_ref().unwrap();
        assert_eq!(prior.totals.completed_people, 60);
        assert_eq!(r.totals.completed_people, 1000);
        assert_eq!(
            r.links
                .iter()
                .find(|l| l.edge_id == 3)
                .unwrap()
                .entered_units,
            0
        );
        assert!(
            prior
                .links
                .iter()
                .find(|l| l.edge_id == 3)
                .unwrap()
                .wait_ticks_sum
                > 0
        );
        assert_eq!(
            r.links
                .iter()
                .find(|l| l.edge_id == 1)
                .unwrap()
                .entered_units,
            1000
        );
        assert_eq!(g, before);
        assert_eq!(
            r,
            run(&g, &places, &legs, &cfg, &BTreeSet::new(), &over).unwrap()
        );
    }
    #[test]
    fn reversed_home_return_path_and_ban() {
        let mut g = graph();
        g.edges.extend([
            Edge {
                id: 3,
                corridor: 3,
                from: 2,
                to: 1,
                length_mm: 100_000,
                cost_ms: [Some(1000), Some(2000), Some(1000), None],
            },
            Edge {
                id: 4,
                corridor: 4,
                from: 1,
                to: 0,
                length_mm: 100_000,
                cost_ms: [Some(1000), Some(3000), Some(1000), None],
            },
        ]);
        let places = vec![p(1, 0), p(3, 200_000)];
        let legs = vec![
            trip(1, 1, 3, Mode::Car, 0),
            Trip {
                purpose: Purpose::Home,
                ..trip(1, 3, 1, Mode::Car, 1)
            },
        ];
        let c = Config {
            car_capacity_per_hour: 3600,
            ..config()
        };
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap();
        assert_eq!(r.totals.completed_people, 2);
        assert_eq!(r.totals.mean_travel_seconds, Some(3));
        assert_eq!(r.links.len(), 4);
        g.motor_turn_bans.insert((3, 4));
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap();
        assert_eq!(r.totals.completed_people, 1);
        assert_eq!(r.totals.unreachable_people, 1);
    }
    #[test]
    fn co_location_approach_and_unfinished_connector() {
        let mut g = graph();
        g.nodes[0].x_mm = 1000;
        let places = vec![p(1, 0), p(2, 100_000), p(3, 0)];
        let mut legs = vec![trip(1, 1, 2, Mode::Walk, 0)];
        legs.push(Trip {
            person: 2,
            from: 1,
            to: 3,
            purpose: Purpose::Service,
            mode: None,
            departure_min: 0,
            arrival_min: 0,
            travel_ms: 0,
        });
        let r = run(&g, &places, &legs, &config(), &BTreeSet::new(), &[]).unwrap();
        assert_eq!(r.colocated_people, 1);
        assert_eq!(r.totals.completed_people, 1);
        assert!(r.totals.mean_travel_seconds.unwrap() > 1);
        // Connector remains in-path after horizon, never vanishes.
        g.nodes[0].x_mm = 99_000;
        let c = Config {
            horizon_minutes: 1,
            ..config()
        };
        let r = run(&g, &places, &legs, &c, &BTreeSet::new(), &[]).unwrap();
        assert_eq!(r.totals.in_path_people, 1);
        assert_eq!(r.totals.completed_people, 0);
    }
}
