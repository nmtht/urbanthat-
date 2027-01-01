//! Deterministic S0–S2 accessibility and incremental budget kernel. No renderer,
//! live network, personal data or stochastic resident agents.
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap},
    sync::Arc,
};
pub const VERSION: &str = "s0-s2/4";
pub mod residents;
pub mod traffic;
pub mod economy;
pub mod phases;
pub mod governance;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Mode {
    Walk,
    Car,
    Cycle,
    Rail,
}
impl Mode {
    pub const ALL: [Self; 4] = [Self::Walk, Self::Car, Self::Cycle, Self::Rail];
    pub fn index(self) -> usize {
        self as usize
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub x_mm: i64,
    pub y_mm: i64,
    pub layer: i32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub id: u64,
    pub corridor: u64,
    pub from: usize,
    pub to: usize,
    pub length_mm: u64,
    pub cost_ms: [Option<u64>; 4],
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub motor_turn_bans: BTreeSet<(u64, u64)>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub source: String,
    pub vintage: String,
    pub basis: String,
    pub conditional: bool,
}
impl Provenance {
    pub fn valid(&self) -> bool {
        !self.source.trim().is_empty()
            && !self.vintage.trim().is_empty()
            && !self.basis.trim().is_empty()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub id: u64,
    pub label: String,
    pub x_mm: i64,
    pub y_mm: i64,
    pub provenance: Provenance,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    CarAccess,
    NoCar,
    LimitedMobility,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub place: Place,
    pub residents: [u32; 3],
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    pub place: Place,
    pub annual_slots: u32,
    pub capacity_basis: Provenance,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shuttle {
    pub origin: u64,
    pub service: u64,
    pub annual_seats: u32,
    pub wait_minutes: u32,
    pub accessible: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assumptions {
    pub as_of: String,
    pub price_year: u32,
    pub horizon_days: u32,
    pub demand_per_1000: u32,
    pub max_connector_m: u32,
    pub max_trip_minutes: u32,
    pub budget_rub: u64,
    pub authority: String,
    pub population_basis: Provenance,
    pub budget_basis: Provenance,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Baseline {
    pub graph: Graph,
    pub origins: Vec<Origin>,
    pub services: Vec<Service>,
    pub assumptions: Assumptions,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    AddService(Service),
    AddShuttle(Shuttle),
    CloseCorridor(u64),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: u64,
    pub label: String,
    pub effective_day: u32,
    pub lead_days: u32,
    pub capex_rub: u64,
    pub annual_opex_rub: u64,
    pub authority: String,
    pub provenance: Provenance,
    pub change: Change,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub label: String,
    pub baseline_fingerprint: String,
    pub events: Vec<Event>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sensitivity {
    pub name: &'static str,
    pub travel_percent: u32,
    pub capacity_percent: u32,
}
pub const SENSITIVITIES: [Sensitivity; 3] = [
    Sensitivity {
        name: "central",
        travel_percent: 100,
        capacity_percent: 100,
    },
    Sensitivity {
        name: "favourable",
        travel_percent: 80,
        capacity_percent: 125,
    },
    Sensitivity {
        name: "adverse",
        travel_percent: 125,
        capacity_percent: 75,
    },
];
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metrics {
    pub demand: u64,
    pub served: u64,
    pub unreachable: u64,
    pub capacity_unserved: u64,
    pub within_15: u64,
    pub within_30: u64,
    pub within_60: u64,
    pub mean_seconds: Option<u64>,
    pub p50_seconds: Option<u64>,
    pub p90_seconds: Option<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginResult {
    pub id: u64,
    pub label: String,
    pub metrics: Metrics,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShuttleDiagnostic {
    pub origin: u64,
    pub service: u64,
    pub outbound_ms: Option<u64>,
    pub return_ms: Option<u64>,
    pub wait_ms: u64,
    pub feasible: bool,
    pub slots: u64,
    pub used: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub version: String,
    pub baseline_fingerprint: String,
    pub scenario_fingerprint: String,
    pub label: String,
    pub sensitivity: String,
    pub metrics: Metrics,
    pub groups: [Metrics; 3],
    pub origins: Vec<OriginResult>,
    pub capex_rub: u64,
    pub opex_rub: u64,
    pub balance_rub: u64,
    pub deferred_events: Vec<u64>,
    pub service_slots: u64,
    pub allocated_shuttle_seats: u64,
    pub shuttles: Vec<ShuttleDiagnostic>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    pub baseline: Vec<Report>,
    pub a: Vec<Report>,
    pub b: Vec<Report>,
}
/// Non-cryptographic, versioned content fingerprint of canonical JSON; not an auth token.
pub fn fingerprint<T: Serialize>(v: &T) -> Result<String, String> {
    let b = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    let h = b.into_iter().fold(0xcbf29ce484222325u64, |h, x| {
        (h ^ u64::from(x)).wrapping_mul(0x100000001b3)
    });
    Ok(format!("{VERSION}:{h:016x}"))
}
fn check(b: bool, m: &str) -> Result<(), String> {
    if b {
        Ok(())
    } else {
        Err(m.into())
    }
}
fn unique<T: Ord>(mut i: impl Iterator<Item = T>) -> bool {
    let mut seen = BTreeSet::new();
    i.all(|x| seen.insert(x))
}
impl Graph {
    pub fn validate(&self) -> Result<(), String> {
        check(
            self.nodes.len() <= 500_000 && self.edges.len() <= 2_000_000,
            "graph limit",
        )?;
        check(unique(self.edges.iter().map(|e| e.id)), "duplicate edge id")?;
        let map: BTreeMap<_, _> = self.edges.iter().map(|e| (e.id, e)).collect();
        for e in &self.edges {
            check(
                e.id > 0
                    && e.corridor > 0
                    && e.from < self.nodes.len()
                    && e.to < self.nodes.len()
                    && e.from != e.to
                    && e.length_mm > 0
                    && e.cost_ms.iter().any(Option::is_some)
                    && e.cost_ms
                        .iter()
                        .flatten()
                        .all(|&x| x > 0 && x < 10_000_000_000),
                "invalid edge",
            )?;
        }
        for (a, b) in &self.motor_turn_bans {
            check(
                map.get(a)
                    .zip(map.get(b))
                    .is_some_and(|(x, y)| x.to == y.from),
                "invalid turn ban",
            )?;
        }
        Ok(())
    }
}
impl Baseline {
    pub fn validate(&self) -> Result<(), String> {
        self.graph.validate()?;
        let a = &self.assumptions;
        check(
            !a.as_of.is_empty()
                && (1900..=2200).contains(&a.price_year)
                && (1..=3660).contains(&a.horizon_days)
                && (1..=10000).contains(&a.demand_per_1000)
                && (1..=5000).contains(&a.max_connector_m)
                && (1..=1440).contains(&a.max_trip_minutes)
                && a.budget_rub <= 1_000_000_000_000
                && !a.authority.is_empty()
                && a.population_basis.valid()
                && a.budget_basis.valid(),
            "invalid study assumptions",
        )?;
        check(
            self.origins.len() <= 10000
                && self.services.len() <= 2000
                && self.origins.len().saturating_mul(self.services.len()) <= 1_000_000
                && unique(self.origins.iter().map(|o| o.place.id))
                && unique(self.services.iter().map(|s| s.place.id)),
            "duplicate/too many origins or services",
        )?;
        check(
            self.origins
                .iter()
                .all(|o| o.place.id > 0 && o.place.provenance.valid())
                && self.services.iter().all(|s| {
                    s.place.id > 0 && s.place.provenance.valid() && s.capacity_basis.valid()
                }),
            "missing source or ID",
        )?;
        check(
            self.origins
                .iter()
                .flat_map(|o| o.residents)
                .map(u64::from)
                .sum::<u64>()
                <= 100_000_000,
            "population limit",
        )?;
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct RouteKey {
    start: usize,
    mode: Mode,
    closed: Vec<u64>,
}
struct Router {
    graph: Arc<Graph>,
    outgoing: Vec<Vec<usize>>,
    incident: Vec<[bool; 4]>,
    anchors: HashMap<(i64, i64, Mode, u32), Option<(usize, u64)>>,
    cache: HashMap<RouteKey, Arc<Vec<Option<u64>>>>,
    pub hits: usize,
}
impl Router {
    fn new(graph: Arc<Graph>) -> Self {
        let mut outgoing = vec![vec![]; graph.nodes.len()];
        let mut incident = vec![[false; 4]; graph.nodes.len()];
        for (i, e) in graph.edges.iter().enumerate() {
            outgoing[e.from].push(i);
            for m in 0..4 {
                if e.cost_ms[m].is_some() {
                    incident[e.from][m] = true;
                    incident[e.to][m] = true;
                }
            }
        }
        for a in &mut outgoing {
            a.sort_by_key(|&i| graph.edges[i].id);
        }
        Self {
            graph,
            outgoing,
            incident,
            anchors: HashMap::new(),
            cache: HashMap::new(),
            hits: 0,
        }
    }
    fn times(&mut self, start: usize, mode: Mode, closed: &BTreeSet<u64>) -> Arc<Vec<Option<u64>>> {
        let key = RouteKey {
            start,
            mode,
            closed: closed.iter().copied().collect(),
        };
        if let Some(v) = self.cache.get(&key) {
            self.hits += 1;
            return v.clone();
        }
        let g = &self.graph;
        let mut result = vec![None; g.nodes.len()];
        if start < g.nodes.len() {
            // Inbound directed edge is route state, so a restriction need not remove a junction.
            let mut best = vec![u64::MAX; g.edges.len()];
            let mut q = BinaryHeap::from([Reverse((0u64, start, usize::MAX))]);
            while let Some(Reverse((cost, node, last))) = q.pop() {
                if last != usize::MAX && best[last] != cost {
                    continue;
                }
                if result[node].is_none() {
                    result[node] = Some(cost)
                }
                for &index in &self.outgoing[node] {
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
                    let next = cost.saturating_add(ms);
                    if next < best[index] {
                        best[index] = next;
                        q.push(Reverse((next, e.to, index)));
                    }
                }
            }
        }
        let value = Arc::new(result); // bounded cache: not a quadratic matrix for large networks
        if self.cache.len()
            >= ((128 * 1024 * 1024) / (16 * self.graph.nodes.len().max(1))).clamp(1, 256)
        {
            self.cache.clear();
        }
        self.cache.insert(key, value.clone());
        value
    }
    fn anchor(&mut self, p: &Place, mode: Mode, max_m: u32) -> Option<(usize, u64)> {
        let key = (p.x_mm, p.y_mm, mode, max_m);
        if let Some(v) = self.anchors.get(&key) {
            return *v;
        }
        let g = &self.graph;
        let mut nearest = None;
        let mut dist = f64::INFINITY;
        for (i, n) in g.nodes.iter().enumerate() {
            if n.layer != 0 || !self.incident[i][mode.index()] {
                continue;
            }
            let d = ((n.x_mm as f64 - p.x_mm as f64).hypot(n.y_mm as f64 - p.y_mm as f64)) / 1000.;
            if d <= f64::from(max_m) && d < dist {
                dist = d;
                nearest = Some(i)
            }
        }
        let value = nearest.map(|i| (i, (dist * 1000.).ceil() as u64));
        self.anchors.insert(key, value);
        value
    }
    fn route(
        &mut self,
        a: &Place,
        b: &Place,
        mode: Mode,
        closed: &BTreeSet<u64>,
        s: Sensitivity,
        max_m: u32,
    ) -> Option<u64> {
        if a.x_mm == b.x_mm && a.y_mm == b.y_mm {
            return Some(0);
        } // explicit co-location at model scale
        let (i, da) = self.anchor(a, mode, max_m)?;
        let (j, db) = self.anchor(b, mode, max_m)?;
        let t = self.times(i, mode, closed)[j]?; // first/last approach is a stated 4 km/h geometric proxy
                                                 // Uniform sensitivity multiplies the whole route, preserving its shortest path.
        Some(
            t.saturating_add((da + db) * 3600 / 4000)
                .saturating_mul(u64::from(s.travel_percent))
                .div_ceil(100),
        )
    }
}
pub fn route_ms(
    graph: &Graph,
    from: usize,
    to: usize,
    mode: Mode,
    closed: &BTreeSet<u64>,
) -> Result<Option<u64>, String> {
    graph.validate()?;
    check(
        from < graph.nodes.len() && to < graph.nodes.len(),
        "invalid endpoint",
    )?;
    Ok(Router::new(Arc::new(graph.clone())).times(from, mode, closed)[to])
}
/// Scenario state owns a private immutable baseline; all event changes are applied to copies.
pub struct Engine {
    baseline: Arc<Baseline>,
    fingerprint: String,
    router: Router,
}
impl Engine {
    pub fn new(mut b: Baseline) -> Result<Self, String> {
        b.origins.sort_by_key(|x| x.place.id);
        b.services.sort_by_key(|x| x.place.id);
        b.validate()?;
        let fp = fingerprint(&b)?;
        let router = Router::new(Arc::new(b.graph.clone()));
        Ok(Self {
            baseline: Arc::new(b),
            fingerprint: fp,
            router,
        })
    }
    pub fn baseline(&self) -> &Baseline {
        &self.baseline
    }
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
    pub fn cache_hits(&self) -> usize {
        self.router.hits
    }
    pub fn branch(&self, label: &str) -> Scenario {
        Scenario {
            label: label.into(),
            baseline_fingerprint: self.fingerprint.clone(),
            events: vec![],
        }
    }
    pub fn compare(&mut self, a: &Scenario, b: &Scenario) -> Result<Comparison, String> {
        let baseline = self.branch("Baseline");
        let mut out = Comparison {
            baseline: vec![],
            a: vec![],
            b: vec![],
        };
        for s in SENSITIVITIES {
            out.baseline.push(self.run(&baseline, s)?);
            out.a.push(self.run(a, s)?);
            out.b.push(self.run(b, s)?);
        }
        Ok(out)
    }
    pub fn run(&mut self, scenario: &Scenario, s: Sensitivity) -> Result<Report, String> {
        check(
            (1..=1000).contains(&s.travel_percent) && (1..=1000).contains(&s.capacity_percent),
            "invalid sensitivity",
        )?;
        check(
            scenario.baseline_fingerprint == self.fingerprint,
            "baseline revision mismatch",
        )?;
        check(
            unique(scenario.events.iter().map(|e| e.id)) && scenario.events.len() <= 2000,
            "duplicate or too many events",
        )?;
        let baseline = self.baseline.clone();
        let a = &baseline.assumptions;
        let mut services = baseline.services.clone();
        let mut shuttles = Vec::new();
        let mut closed = BTreeSet::new();
        let mut deferred = vec![];
        let mut capex = 0u64;
        let mut opex = 0u64;
        let mut availability: BTreeMap<u64, u32> = services
            .iter()
            .map(|x| (x.place.id, a.horizon_days))
            .collect();
        let mut events = scenario.events.clone();
        events.sort_by_key(|e| (e.effective_day, e.id));
        for e in &events {
            check(
                e.id > 0
                    && e.provenance.valid()
                    && e.authority == a.authority
                    && e.capex_rub <= a.budget_rub
                    && e.annual_opex_rub <= a.budget_rub,
                "invalid event, authority or cost",
            )?;
            if e.effective_day >= a.horizon_days {
                deferred.push(e.id);
                continue;
            }
            capex = capex.checked_add(e.capex_rub).ok_or("CAPEX overflow")?;
            let active = a
                .horizon_days
                .saturating_sub(e.effective_day.saturating_add(e.lead_days));
            opex = opex
                .checked_add(
                    e.annual_opex_rub
                        .checked_mul(u64::from(active))
                        .ok_or("OPEX overflow")?
                        .div_ceil(365),
                )
                .ok_or("OPEX overflow")?;
            if active == 0 {
                deferred.push(e.id);
                continue;
            }
            match &e.change {
                Change::AddService(x) => {
                    check(
                        x.place.id > 0
                            && x.place.provenance.valid()
                            && x.capacity_basis.valid()
                            && !services.iter().any(|s| s.place.id == x.place.id),
                        "invalid/new duplicate service",
                    )?;
                    availability.insert(x.place.id, active);
                    services.push(x.clone());
                }
                Change::AddShuttle(x) => {
                    check(
                        baseline.origins.iter().any(|o| o.place.id == x.origin)
                            && x.annual_seats > 0
                            && x.wait_minutes <= 1440,
                        "invalid shuttle",
                    )?;
                    shuttles.push((x.clone(), active));
                }
                Change::CloseCorridor(c) => {
                    check(
                        baseline.graph.edges.iter().any(|e| e.corridor == *c),
                        "unknown corridor",
                    )?;
                    closed.insert(*c);
                }
            }
        }
        check(
            capex.checked_add(opex).is_some_and(|n| n <= a.budget_rub),
            "budget exceeded",
        )?;
        check(
            shuttles
                .iter()
                .all(|(x, _)| services.iter().any(|v| v.place.id == x.service)),
            "unknown shuttle destination",
        )?;
        services.sort_by_key(|v| v.place.id);
        let scale = |v: u32, days: u32| {
            u64::from(v) * u64::from(days) * u64::from(s.capacity_percent) / 36_500
        };
        let mut slots: Vec<_> = services
            .iter()
            .map(|x| scale(x.annual_slots, availability[&x.place.id]))
            .collect();
        let service_slots = slots.iter().sum();
        let mut seats: Vec<_> = shuttles
            .iter()
            .map(|(x, days)| scale(x.annual_seats, *days))
            .collect();
        let original_seats: u64 = seats.iter().sum();
        let mut shuttle_diagnostics: Vec<_> = shuttles
            .iter()
            .enumerate()
            .map(|(i, (x, _))| ShuttleDiagnostic {
                origin: x.origin,
                service: x.service,
                outbound_ms: None,
                return_ms: None,
                wait_ms: u64::from(x.wait_minutes) * 60_000,
                feasible: false,
                slots: seats[i],
                used: 0,
            })
            .collect();
        // Largest remainder on integer person-equivalent annual visit demand, preserving aggregate demand.
        let mut need = vec![0u64; baseline.origins.len() * 3];
        let factor = u64::from(a.demand_per_1000) * u64::from(a.horizon_days);
        let denom = 365_000u64;
        let mut residual = vec![];
        let mut raw_sum = 0u64;
        for (i, o) in baseline.origins.iter().enumerate() {
            for (j, n) in o.residents.iter().enumerate() {
                let raw = u64::from(*n) * factor;
                raw_sum += raw;
                need[i * 3 + j] = raw / denom;
                residual.push((Reverse(raw % denom), i * 3 + j));
            }
        }
        residual.sort();
        let remainder = raw_sum.div_ceil(denom) - need.iter().sum::<u64>();
        for &(_, i) in residual.iter().take(remainder as usize) {
            need[i] += 1;
        }
        let demand = need.clone();
        let mut reachable = vec![false; need.len()];
        let mut candidates = Vec::new();
        let trip_limit = u64::from(a.max_trip_minutes) * 60_000;
        let mut offer = |i: usize, j: usize, transport: Option<usize>, ms: u64| {
            if ms <= trip_limit {
                reachable[i] = true;
                candidates.push((ms, i, j, transport));
            }
        };
        for (i, o) in baseline.origins.iter().enumerate() {
            for (j, service) in services.iter().enumerate() {
                let walk = self.router.route(
                    &o.place,
                    &service.place,
                    Mode::Walk,
                    &closed,
                    s,
                    a.max_connector_m,
                );
                let car = self.router.route(
                    &o.place,
                    &service.place,
                    Mode::Car,
                    &closed,
                    s,
                    a.max_connector_m,
                );
                // Limited mobility group uses accessible shuttle only, or a co-located service proxy.
                for k in 0..3 {
                    if let Some(ms) = walk.filter(|_| {
                        k != 2
                            || o.place.x_mm == service.place.x_mm
                                && o.place.y_mm == service.place.y_mm
                    }) {
                        offer(i * 3 + k, j, None, ms)
                    }
                    if k == 0 {
                        if let Some(ms) = car {
                            offer(i * 3 + k, j, None, ms)
                        }
                    }
                }
                for (p, (shuttle, _)) in shuttles.iter().enumerate() {
                    if shuttle.origin == o.place.id && shuttle.service == service.place.id {
                        let back = self.router.route(
                            &service.place,
                            &o.place,
                            Mode::Car,
                            &closed,
                            s,
                            a.max_connector_m,
                        );
                        let diag = &mut shuttle_diagnostics[p];
                        diag.outbound_ms = car;
                        diag.return_ms = back;
                        if let (Some(out), Some(back)) = (car, back) {
                            let ms = out.saturating_add(diag.wait_ms);
                            diag.feasible =
                                ms <= trip_limit && back.saturating_add(diag.wait_ms) <= trip_limit;
                            if diag.feasible {
                                offer(i * 3, j, Some(p), ms);
                                offer(i * 3 + 1, j, Some(p), ms);
                                if shuttle.accessible {
                                    offer(i * 3 + 2, j, Some(p), ms)
                                }
                            }
                        }
                    }
                }
            }
        }
        candidates.sort_unstable();
        let mut allocations = vec![Vec::<(u64, u64)>::new(); need.len()];
        for (ms, i, j, shuttle) in candidates {
            let n = need[i]
                .min(slots[j])
                .min(shuttle.map_or(u64::MAX, |q| seats[q]));
            if n == 0 {
                continue;
            }
            need[i] -= n;
            slots[j] -= n;
            if let Some(q) = shuttle {
                seats[q] -= n;
            }
            allocations[i].push((ms, n));
        }
        let summarize = |ids: Vec<usize>| {
            let mut m = Metrics::default();
            let mut values = Vec::new();
            for i in ids {
                m.demand += demand[i];
                if reachable[i] {
                    m.capacity_unserved += need[i]
                } else {
                    m.unreachable += need[i]
                }
                for &(ms, n) in &allocations[i] {
                    m.served += n;
                    values.push((ms, n));
                    if ms <= 900_000 {
                        m.within_15 += n
                    }
                    if ms <= 1_800_000 {
                        m.within_30 += n
                    }
                    if ms <= 3_600_000 {
                        m.within_60 += n
                    }
                }
            }
            values.sort_unstable();
            if m.served > 0 {
                let total = values
                    .iter()
                    .map(|&(ms, n)| u128::from(ms) * u128::from(n))
                    .sum::<u128>();
                m.mean_seconds = Some((total / u128::from(m.served) / 1000) as u64);
                let percentile = |p: u64| {
                    let mut count = 0;
                    let goal = (m.served * p).div_ceil(100);
                    values.iter().find_map(|&(ms, n)| {
                        count += n;
                        (count >= goal).then_some(ms.div_ceil(1000))
                    })
                };
                m.p50_seconds = percentile(50);
                m.p90_seconds = percentile(90);
            }
            m
        };
        let all = summarize((0..demand.len()).collect());
        check(
            all.demand == all.served + all.unreachable + all.capacity_unserved,
            "flow conservation",
        )?;
        for (i, d) in shuttle_diagnostics.iter_mut().enumerate() {
            d.used = d.slots - seats[i];
        }
        Ok(Report {
            version: VERSION.into(),
            baseline_fingerprint: self.fingerprint.clone(),
            scenario_fingerprint: fingerprint(scenario)?,
            label: scenario.label.clone(),
            sensitivity: s.name.into(),
            metrics: all,
            groups: std::array::from_fn(|j| summarize((j..demand.len()).step_by(3).collect())),
            origins: baseline
                .origins
                .iter()
                .enumerate()
                .map(|(i, o)| OriginResult {
                    id: o.place.id,
                    label: o.place.label.clone(),
                    metrics: summarize((i * 3..i * 3 + 3).collect()),
                })
                .collect(),
            capex_rub: capex,
            opex_rub: opex,
            balance_rub: a.budget_rub - capex - opex,
            deferred_events: deferred,
            service_slots,
            allocated_shuttle_seats: original_seats - seats.iter().sum::<u64>(),
            shuttles: shuttle_diagnostics,
        })
    }
}
