//! Explicit hypothetical shuttle: seat-limited, time-scheduled, routed on S1.
//! Runs are independent of dynamic road queues; not an observed public timetable.
use crate::{residents::Trip, Graph, Mode, Place, Provenance, Router};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, BinaryHeap},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub seed: u64,
    /// Stop order in both directions. Coordinates are source-derived proxies, not actual stops.
    pub stops: Vec<Place>,
    /// Hypothetical departures from each terminus, minutes after midnight.
    pub first_departure_min: u32,
    pub last_departure_min: u32,
    pub headway_min: u32,
    pub seats: u32,
    pub max_wait_min: u32,
    pub catchment_m: u32,
    pub shift_per_1000: u32,
    pub connector_m: u32,
    pub horizon_min: u32,
    pub provenance: Provenance,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Departure {
    pub id: u32,
    pub stop_ids: Vec<u64>,
    pub arrive_min: Vec<u32>,
    pub depart_min: Vec<u32>,
    /// Seated passengers on every directed segment; never exceeds seats.
    pub segment_load: Vec<u32>,
    pub seats: u32,
    /// Index into Report.routes; one geometry shared by all runs in a direction.
    #[serde(default)]
    pub route_index: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusEdgeSpan {
    pub edge_id: u64,
    pub segment: usize,
    pub start_ms: u64,
    pub end_ms: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusRoute {
    pub stop_ids: Vec<u64>,
    pub spans: Vec<BusEdgeSpan>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BusPosition {
    OnEdge { edge_id: u64, progress: f64 },
    AtStop { stop_id: u64 },
    OffNetworkConnector { stop_id: u64 },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusFrame {
    pub id: u32,
    pub people: u32,
    pub position: BusPosition,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Completed,
    InProgress,
    NoRoute,
    NoDeparture,
    OverWait,
    NoSeat,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassengerLeg {
    pub index: usize,
    pub person: u32,
    pub origin_stop: u64,
    pub destination_stop: u64,
    pub ready_min: u32,
    pub access_min: u32,
    pub egress_min: u32,
    pub departure: Option<u32>,
    pub board_min: Option<u32>,
    pub end_min: Option<u32>,
    pub wait_min: Option<u32>,
    pub state: State,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub config: Config,
    pub selected_leg_indices: Vec<usize>,
    pub attempted: u64,
    pub boarded: u64,
    pub completed: u64,
    pub in_progress: u64,
    pub unserved: u64,
    pub no_route: u64,
    pub no_departure: u64,
    pub over_wait: u64,
    pub no_seat: u64,
    pub total_wait_min: u64,
    pub total_boarded_travel_min: u64,
    pub departures: Vec<Departure>,
    #[serde(default)]
    pub routes: Vec<BusRoute>,
    pub passengers: Vec<PassengerLeg>,
    pub limitations: Vec<String>,
}
fn walk_min(a: &Place, b: &Place) -> u32 {
    let mm = (a.x_mm as f64 - b.x_mm as f64).hypot(a.y_mm as f64 - b.y_mm as f64);
    (mm / (4000. * 1000. / 60.)).ceil() as u32
}
fn nearest(p: &Place, stops: &[Place], m: u32) -> Option<(usize, u32)> {
    stops
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let mm = (p.x_mm as f64 - s.x_mm as f64).hypot(p.y_mm as f64 - s.y_mm as f64);
            (mm <= f64::from(m) * 1000.).then_some((i, mm))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(i, _)| (i, walk_min(p, &stops[i])))
}
fn hash(seed: u64, t: &Trip) -> u64 {
    let mut x = seed
        ^ u64::from(t.person).rotate_left(13)
        ^ t.from.rotate_left(31)
        ^ t.to.rotate_left(47)
        ^ u64::from(t.departure_min);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
/// Find a directed path through the ordered stop anchors without dropping inbound
/// road state at intermediate stops. This is a shortest waypoint path, not a set
/// of independent legs that could violate a turn restriction at a shared stop.
fn route_offsets(
    graph: &Graph,
    router: &mut Router,
    stops: &[Place],
    order: &[usize],
    closed: &BTreeSet<u64>,
    connector_m: u32,
) -> Option<(Vec<u32>, BusRoute)> {
    let anchors = order
        .iter()
        .map(|&i| router.anchor(&stops[i], Mode::Car, connector_m))
        .collect::<Option<Vec<_>>>()?;
    let stride = graph.edges.len() + 1;
    let states = order.len().checked_mul(stride)?;
    if states > 20_000_000 {
        return None;
    }
    // State stage is the most recently reached stop; last edge maintains turn restrictions.
    let sentinel = graph.edges.len();
    let start = sentinel;
    let mut best = vec![u64::MAX; states];
    let mut prev = vec![usize::MAX; states];
    let mut outgoing = vec![Vec::new(); graph.nodes.len()];
    for (i, e) in graph.edges.iter().enumerate() {
        outgoing[e.from].push(i);
    }
    for row in &mut outgoing {
        row.sort_by_key(|&i| graph.edges[i].id);
    }
    best[start] = 0;
    let mut heap = BinaryHeap::from([Reverse((0u64, start))]);
    let mut finish = None;
    while let Some(Reverse((cost, state))) = heap.pop() {
        if best[state] != cost {
            continue;
        }
        let stage = state / stride;
        let last = state % stride;
        if stage + 1 == order.len() {
            finish = Some(state);
            break;
        }
        let node = if last == sentinel {
            anchors[0].0
        } else {
            graph.edges[last].to
        };
        if node == anchors[stage + 1].0 {
            let next = (stage + 1) * stride + last;
            if cost < best[next] {
                best[next] = cost;
                prev[next] = state;
                heap.push(Reverse((cost, next)));
            }
            continue;
        }
        for &edge in &outgoing[node] {
            let e = &graph.edges[edge];
            if closed.contains(&e.corridor) {
                continue;
            }
            let Some(ms) = e.cost_ms[Mode::Car.index()] else {
                continue;
            };
            if last != sentinel
                && graph
                    .motor_turn_bans
                    .contains(&(graph.edges[last].id, e.id))
            {
                continue;
            }
            let next = stage * stride + edge;
            let nc = cost.saturating_add(ms);
            if nc < best[next] {
                best[next] = nc;
                prev[next] = state;
                heap.push(Reverse((nc, next)));
            }
        }
    }
    let mut boundary = vec![0u64; order.len()];
    let mut paths = vec![Vec::<usize>::new(); order.len() - 1];
    let mut state = finish?;
    while state != start {
        let before = prev[state];
        if before == usize::MAX {
            return None;
        }
        if state / stride != before / stride {
            boundary[state / stride] = best[state];
        } else {
            let stage = state / stride;
            let edge = state % stride;
            if stage >= paths.len() || edge >= graph.edges.len() {
                return None;
            }
            paths[stage].push(edge);
        }
        state = before;
    }
    let mut offsets = vec![0u32];
    for i in 1..order.len() {
        let ms = boundary[i].saturating_sub(boundary[i - 1]).saturating_add(
            anchors[i - 1]
                .1
                .saturating_add(anchors[i].1)
                .saturating_mul(3600)
                / 4000,
        );
        let duration = u32::try_from(ms.div_ceil(60000)).ok()?.max(1);
        offsets.push(
            offsets[i - 1]
                .checked_add(duration)?
                .checked_add(u32::from(i > 1))?,
        );
    }
    let mut spans = vec![];
    for (segment, path) in paths.iter_mut().enumerate() {
        path.reverse();
        // Keep original approach/egress and rounded schedule. Only actual
        // directed edges get rendered motion; connectors/rounding are gaps.
        let mut cursor = u64::from(offsets[segment] + u32::from(segment > 0)) * 60_000;
        cursor = cursor.checked_add(anchors[segment].1.saturating_mul(3600) / 4000)?;
        for &i in path.iter() {
            let e = &graph.edges[i];
            let end = cursor.checked_add(e.cost_ms[Mode::Car.index()]?)?;
            spans.push(BusEdgeSpan {
                edge_id: e.id,
                segment,
                start_ms: cursor,
                end_ms: end,
            });
            cursor = end;
        }
        if cursor > u64::from(offsets[segment + 1]) * 60_000 {
            return None;
        }
    }
    Some((
        offsets,
        BusRoute {
            stop_ids: order.iter().map(|&i| stops[i].id).collect(),
            spans,
        },
    ))
}
impl Report {
    /// Replay on actual directed edge geometry; no movement on abstract connectors.
    pub fn at(&self, minute: f64) -> Vec<BusFrame> {
        if !minute.is_finite() || minute < 0. || minute >= f64::from(self.config.horizon_min) {
            return vec![];
        }
        let t = minute * 60_000.;
        let mut out = vec![];
        for d in &self.departures {
            let Some(&first) = d.depart_min.first() else {
                continue;
            };
            let Some(&last) = d.arrive_min.last() else {
                continue;
            };
            if t < f64::from(first) * 60_000. || t >= f64::from(last) * 60_000. {
                continue;
            }
            let Some(route) = self.routes.get(d.route_index) else {
                continue;
            };
            let rel = t - f64::from(first) * 60_000.;
            let i = route
                .spans
                .partition_point(|span| (span.end_ms as f64) <= rel);
            if let Some(span) = route
                .spans
                .get(i)
                .filter(|s| s.start_ms as f64 <= rel && rel < s.end_ms as f64)
            {
                out.push(BusFrame {
                    id: d.id,
                    people: d.segment_load.get(span.segment).copied().unwrap_or(0),
                    position: BusPosition::OnEdge {
                        edge_id: span.edge_id,
                        progress: ((rel - span.start_ms as f64)
                            / (span.end_ms - span.start_ms) as f64)
                            .clamp(0., 1.),
                    },
                });
                continue;
            }
            let dwell = (1..d.stop_ids.len().saturating_sub(1)).find(|&i| {
                t >= f64::from(d.arrive_min[i]) * 60_000.
                    && t < f64::from(d.depart_min[i]) * 60_000.
            });
            if let Some(i) = dwell {
                out.push(BusFrame {
                    id: d.id,
                    people: d.segment_load.get(i).copied().unwrap_or(0),
                    position: BusPosition::AtStop {
                        stop_id: d.stop_ids[i],
                    },
                });
                continue;
            }
            let j = (0..d.stop_ids.len().saturating_sub(1)).find(|&j| {
                t >= f64::from(d.depart_min[j]) * 60_000.
                    && t < f64::from(d.arrive_min[j + 1]) * 60_000.
            });
            if let Some(j) = j {
                let target = if route.spans.get(i).is_some_and(|s| s.segment == j) {
                    d.stop_ids[j]
                } else {
                    d.stop_ids[j + 1]
                };
                out.push(BusFrame {
                    id: d.id,
                    people: d.segment_load.get(j).copied().unwrap_or(0),
                    position: BusPosition::OffNetworkConnector { stop_id: target },
                });
            }
        }
        out
    }
}
/// The selected leg is exclusively assigned to transit; callers must remove these
/// indices from the road demand, even when no seat/ride is obtained. No passenger
/// duplicates in capacity/flow results. No transfer to another service or fallback.
pub fn run(
    graph: &Graph,
    places: &[Place],
    legs: &[Trip],
    config: &Config,
    closed: &BTreeSet<u64>,
) -> Result<Report, String> {
    graph.validate()?;
    let c = config;
    if !(2..=12).contains(&c.stops.len())
        || c.stops.iter().any(|p| p.id == 0 || !p.provenance.valid())
        || c.stops.iter().map(|p| p.id).collect::<BTreeSet<_>>().len() != c.stops.len()
        || !(1..=1440).contains(&c.headway_min)
        || c.first_departure_min > c.last_departure_min
        || c.last_departure_min > 1440
        || !(1..=2880).contains(&c.horizon_min)
        || c.seats > 1000
        || c.max_wait_min > 1440
        || c.catchment_m > 5000
        || c.connector_m > 5000
        || c.shift_per_1000 > 1000
        || !c.provenance.valid()
        || !c.provenance.conditional
    {
        return Err("invalid hypothetical transit configuration".into());
    }
    if !closed.is_subset(&graph.edges.iter().map(|e| e.corridor).collect()) {
        return Err("unknown closed corridor".into());
    }
    let pp = places.iter().map(|p| (p.id, p)).collect::<BTreeMap<_, _>>();
    if pp.len() != places.len() || legs.len() > 1_000_000 {
        return Err("duplicate places / transit demand limit".into());
    }
    let mut departures = vec![];
    let mut routes = vec![];
    let mut viable = [false; 2];
    let mut router = Router::new(Arc::new(graph.clone()));
    for direction in 0..2 {
        let order: Vec<usize> = if direction == 0 {
            (0..c.stops.len()).collect()
        } else {
            (0..c.stops.len()).rev().collect()
        };
        let Some((offsets, route)) =
            route_offsets(graph, &mut router, &c.stops, &order, closed, c.connector_m)
        else {
            continue;
        };
        viable[direction] = true;
        let route_index = routes.len();
        routes.push(route);
        for first in (c.first_departure_min..=c.last_departure_min.min(c.horizon_min - 1))
            .step_by(c.headway_min as usize)
        {
            let arrive_min = offsets
                .iter()
                .map(|&d| first.checked_add(d))
                .collect::<Option<Vec<_>>>()
                .ok_or("transit arrival overflow")?;
            let depart_min = arrive_min
                .iter()
                .enumerate()
                .map(|(i, &d)| d.checked_add(u32::from(i > 0 && i + 1 < order.len())))
                .collect::<Option<Vec<_>>>()
                .ok_or("transit departure overflow")?;
            departures.push(Departure {
                id: departures.len() as u32 + 1,
                stop_ids: order.iter().map(|&i| c.stops[i].id).collect(),
                arrive_min,
                depart_min,
                segment_load: vec![0; order.len() - 1],
                seats: c.seats,
                route_index,
            });
        }
    }
    let mut selected = vec![];
    // Eligibility is a geometric stop-catchment proxy only; access paths not observed.
    for (idx, t) in legs.iter().enumerate() {
        if !matches!(t.mode, Some(Mode::Walk | Mode::Car | Mode::Cycle))
            || hash(c.seed, t) % 1000 >= u64::from(c.shift_per_1000)
        {
            continue;
        }
        let (Some(a), Some(b)) = (pp.get(&t.from), pp.get(&t.to)) else {
            return Err("missing transit place".into());
        };
        let (Some((i, access)), Some((j, egress))) = (
            nearest(a, &c.stops, c.catchment_m),
            nearest(b, &c.stops, c.catchment_m),
        ) else {
            continue;
        };
        if i == j {
            continue;
        }
        selected.push((
            t.departure_min.saturating_add(access),
            idx,
            i,
            j,
            access,
            egress,
        ));
    }
    selected.sort_unstable();
    let mut r=Report{config:c.clone(),selected_leg_indices:vec![],attempted:0,boarded:0,completed:0,in_progress:0,unserved:0,no_route:0,no_departure:0,over_wait:0,no_seat:0,total_wait_min:0,total_boarded_travel_min:0,departures,routes,passengers:vec![],limitations:vec!["Hypothetical terminus departure windows in each direction; no measured timetable, no run-to-run bus/fleet circulation guarantee, no inferred ridership. One-minute intermediate dwell. S1 routed free flow through ordered anchors preserving inbound turn bans, with geometric approach proxy; independent of simulated road queues, bus vehicles not added to road capacity/PCE. Boarding by chronological ready time then stable trip index, seats released at alighting. Selected legs removed from road demand even when cancelled; no fallback or subsequent activity rescheduling.".into()]};
    for (ready, idx, i, j, access, egress) in selected {
        let source = c.stops[i].id;
        let target = c.stops[j].id;
        let direction = usize::from(i > j);
        let mut p = PassengerLeg {
            index: idx,
            person: legs[idx].person,
            origin_stop: source,
            destination_stop: target,
            ready_min: ready,
            access_min: access,
            egress_min: egress,
            departure: None,
            board_min: None,
            end_min: None,
            wait_min: None,
            state: State::NoRoute,
        };
        if viable[direction] {
            let mut has_departure = false;
            let mut within_wait = false;
            // Find earliest actual boarding among runs with ordering and remaining segment seats.
            let mut best: Option<(u32, usize, usize, usize)> = None;
            for (k, d) in r.departures.iter().enumerate() {
                let Some(a) = d.stop_ids.iter().position(|&x| x == source) else {
                    continue;
                };
                let Some(b) = d.stop_ids.iter().position(|&x| x == target) else {
                    continue;
                };
                if a >= b || d.depart_min[a] < ready || d.depart_min[a] >= c.horizon_min {
                    continue;
                }
                has_departure = true;
                let wait = d.depart_min[a] - ready;
                if wait > c.max_wait_min {
                    continue;
                }
                within_wait = true;
                if d.segment_load[a..b].iter().any(|&n| n >= c.seats) {
                    continue;
                }
                let x = (d.depart_min[a], k, a, b);
                if best.is_none_or(|v| x < v) {
                    best = Some(x)
                }
            }
            if let Some((board, k, a, b)) = best {
                let d = &mut r.departures[k];
                for v in &mut d.segment_load[a..b] {
                    *v += 1
                }
                let end = d.arrive_min[b].saturating_add(egress);
                p.departure = Some(d.id);
                p.board_min = Some(board);
                p.end_min = Some(end);
                p.wait_min = Some(board - ready);
                p.state = if end <= c.horizon_min {
                    State::Completed
                } else {
                    State::InProgress
                };
                r.boarded += 1;
                r.total_wait_min += u64::from(board - ready);
                r.total_boarded_travel_min += u64::from(end - board);
            } else {
                p.state = if !has_departure {
                    State::NoDeparture
                } else if !within_wait {
                    State::OverWait
                } else {
                    State::NoSeat
                }
            }
        }
        match p.state {
            State::Completed => r.completed += 1,
            State::InProgress => r.in_progress += 1,
            State::NoRoute => r.no_route += 1,
            State::NoDeparture => r.no_departure += 1,
            State::OverWait => r.over_wait += 1,
            State::NoSeat => r.no_seat += 1,
        };
        r.selected_leg_indices.push(idx);
        r.passengers.push(p);
        r.attempted += 1;
    }
    r.selected_leg_indices.sort_unstable();
    r.passengers.sort_by_key(|p| p.index);
    r.unserved = r.no_route + r.no_departure + r.over_wait + r.no_seat;
    if r.attempted != r.completed + r.in_progress + r.unserved
        || r.boarded != r.completed + r.in_progress
        || r.departures
            .iter()
            .any(|d| d.segment_load.iter().any(|&l| l > d.seats))
    {
        return Err("transit conservation failed".into());
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{residents::Purpose, Edge, Node};
    fn prov() -> Provenance {
        Provenance {
            source: "fixture".into(),
            vintage: "synthetic".into(),
            basis: "test only".into(),
            conditional: true,
        }
    }
    fn place(id: u64, x: i64) -> Place {
        Place {
            id,
            label: id.to_string(),
            x_mm: x,
            y_mm: 0,
            provenance: prov(),
        }
    }
    fn trip(person: u32, from: u64, to: u64, dep: u32) -> Trip {
        Trip {
            person,
            from,
            to,
            purpose: Purpose::Work,
            mode: Some(Mode::Car),
            departure_min: dep,
            arrival_min: dep + 10,
            travel_ms: 600_000,
        }
    }
    fn fixture() -> (Graph, Vec<Place>, Config) {
        let places = vec![place(1, 0), place(2, 1000000), place(3, 2000000)];
        let edges = [(0, 1, 1), (1, 2, 2), (1, 0, 1), (2, 1, 2)]
            .into_iter()
            .enumerate()
            .map(|(i, (from, to, corridor))| Edge {
                id: i as u64 + 1,
                corridor,
                from,
                to,
                length_mm: 1000000,
                cost_ms: [None, Some(120000), None, None],
            })
            .collect();
        let graph = Graph {
            nodes: places
                .iter()
                .map(|p| Node {
                    x_mm: p.x_mm,
                    y_mm: 0,
                    layer: 0,
                })
                .collect(),
            edges,
            motor_turn_bans: BTreeSet::new(),
        };
        let c = Config {
            seed: 1,
            stops: places.clone(),
            first_departure_min: 60,
            last_departure_min: 60,
            headway_min: 30,
            seats: 1,
            max_wait_min: 20,
            catchment_m: 0,
            shift_per_1000: 1000,
            connector_m: 0,
            horizon_min: 1440,
            provenance: prov(),
        };
        (graph, places, c)
    }
    #[test]
    fn segment_reuse_and_fifo() {
        let (g, p, c) = fixture();
        let legs = vec![
            trip(1, 1, 2, 50),
            trip(2, 1, 3, 51),
            trip(3, 2, 3, 61),
            trip(4, 3, 1, 59),
            trip(5, 1, 2, 0),
            trip(6, 1, 2, 90),
        ];
        let r = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert_eq!(
            (
                r.attempted,
                r.boarded,
                r.completed,
                r.in_progress,
                r.unserved,
                r.no_seat,
                r.over_wait,
                r.no_departure
            ),
            (6, 3, 3, 0, 3, 1, 1, 1)
        );
        assert_eq!(r.departures[0].segment_load, vec![1, 1]);
        assert_eq!(r.departures[1].segment_load, vec![1, 1]);
        assert_eq!(r, run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap());
    }
    #[test]
    fn replay_uses_real_directed_edges_and_dwell_without_changing_schedule() {
        let (g, p, c) = fixture();
        let legs = vec![trip(1, 1, 3, 59), trip(2, 3, 1, 59)];
        let r = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert_eq!(r.departures[0].arrive_min, vec![60, 62, 65]);
        assert_eq!(r.departures[0].depart_min, vec![60, 63, 65]);
        assert_eq!(r.routes.len(), 2);
        assert_eq!(
            r.routes[0]
                .spans
                .iter()
                .map(|s| s.edge_id)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(
            r.routes[1]
                .spans
                .iter()
                .map(|s| s.edge_id)
                .collect::<Vec<_>>(),
            vec![4, 3]
        );
        assert_eq!(
            r.at(61.),
            vec![
                BusFrame {
                    id: 1,
                    people: 1,
                    position: BusPosition::OnEdge {
                        edge_id: 1,
                        progress: 0.5
                    }
                },
                BusFrame {
                    id: 2,
                    people: 1,
                    position: BusPosition::OnEdge {
                        edge_id: 4,
                        progress: 0.5
                    }
                }
            ]
        );
        assert_eq!(
            r.at(62.5),
            vec![
                BusFrame {
                    id: 1,
                    people: 1,
                    position: BusPosition::AtStop { stop_id: 2 }
                },
                BusFrame {
                    id: 2,
                    people: 1,
                    position: BusPosition::AtStop { stop_id: 2 }
                }
            ]
        );
        assert_eq!(
            r.at(64.),
            vec![
                BusFrame {
                    id: 1,
                    people: 1,
                    position: BusPosition::OnEdge {
                        edge_id: 2,
                        progress: 0.5
                    }
                },
                BusFrame {
                    id: 2,
                    people: 1,
                    position: BusPosition::OnEdge {
                        edge_id: 3,
                        progress: 0.5
                    }
                }
            ]
        );
        assert!(r.at(59.99).is_empty() && r.at(65.).is_empty());
        let reopened: Report = serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap();
        assert_eq!(r, reopened);
        assert_eq!(r.at(64.), reopened.at(64.));
    }
    #[test]
    fn replay_abstract_connector_is_not_a_fake_path() {
        let (g, mut p, mut c) = fixture();
        p[0].x_mm = -100_000;
        c.stops[0] = p[0].clone();
        c.connector_m = 150;
        let r = run(&g, &p, &[trip(1, 1, 3, 59)], &c, &BTreeSet::new()).unwrap();
        let f = r.at(60.5);
        assert!(matches!(
            f.iter().find(|x| x.id == 1).unwrap().position,
            BusPosition::OffNetworkConnector { stop_id: 1 }
        ));
        let f = r.at(62.);
        assert!(matches!(
            f.iter().find(|x| x.id == 1).unwrap().position,
            BusPosition::OnEdge { edge_id: 1, .. }
        ));
    }
    #[test]
    fn closure_oneway_and_horizon() {
        let (mut g, p, mut c) = fixture();
        let legs = vec![trip(1, 1, 3, 59)];
        let r = run(&g, &p, &legs, &c, &BTreeSet::from([2])).unwrap();
        assert_eq!(r.no_route, 1);
        c.horizon_min = 60;
        let no = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert_eq!(no.no_departure, 1);
        c.horizon_min = 62;
        let r = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert_eq!((r.boarded, r.in_progress, r.completed), (1, 1, 0));
        g.motor_turn_bans.insert((1, 2));
        let r = run(&g, &p, &[trip(1, 1, 3, 59)], &c, &BTreeSet::new()).unwrap();
        assert_eq!(r.no_route, 1);
        g.motor_turn_bans.clear();
        g.edges.retain(|e| e.from < e.to);
        let legs = vec![trip(2, 3, 1, 59)];
        let r = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert_eq!(r.no_route, 1);
    }
    #[test]
    fn zero_seats_and_disabled() {
        let (g, p, mut c) = fixture();
        let legs = vec![trip(1, 1, 3, 59)];
        c.seats = 0;
        let r = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert_eq!((r.no_seat, r.boarded), (1, 0));
        c.shift_per_1000 = 0;
        let r = run(&g, &p, &legs, &c, &BTreeSet::new()).unwrap();
        assert!(r.selected_leg_indices.is_empty());
        assert_eq!(r.attempted, 0);
    }
}
