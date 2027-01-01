//! S0–S2 scenario workspace; calculations never modify the source document.
use super::*;
use bevy_egui::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{mpsc, Mutex},
};
use urbanthat_sim as sim;
mod residents;
mod traffic;
mod economy;
mod governance;
mod calibration;
mod s7_mcp;
pub(crate) fn traffic_private() -> bool {
    std::env::args().any(|a| {
        a == "--traffic-private-ui-smoke"
            || a == "--traffic-private-play"
            || a == "--traffic-private-frames"
    })
}
pub(crate) fn traffic_smoke() -> bool {
    traffic_private() || std::env::args().any(|a| a == "--traffic-ui-smoke")
}

pub(crate) fn resident_place_candidate(d: &planning::districts::Feature) -> bool {
    residents::place_candidate(d)
}
const POP_URL: &str = "https://73.rosstat.gov.ru/storage/mediabank/0103_2025.pdf#page=21";
const CENSUS_URL: &str = "https://doi.org/10.48612/tochno/allsettlements";
const FAP_URL: &str = "https://base.garant.ru/411473263/9e534a707b90f3959c591b7a385541ab/";
const BUDGET_URL: &str =
    "https://nikolaevka.gosuslugi.ru/netcat_files/414/3125/r_e_SD_ot_23.12.2025_159.pdf";
const HOSPITAL_URL: &str = "https://doctor73.ru/clinics/uljanovsk/4061?changecity=32";
const AUTH: &str = "Условный совместный бюджет региона/муниципалитета; полномочия не подтверждены";
const CONDITIONS:&str="Сценарные цены и ёмкости, не смета, не действующее расписание. Координаты центров поселений — прокси. 2025 сельские веса масштабированы из ВПН-2020/2021; группы условные. ГП/ПЗЗ не используются как юридические ограничения.";
fn provenance(source: &str, vintage: &str, basis: &str, conditional: bool) -> sim::Provenance {
    sim::Provenance {
        source: source.into(),
        vintage: vintage.into(),
        basis: basis.into(),
        conditional,
    }
}
fn hypothesis(basis: &str) -> sim::Provenance {
    provenance(
        "S0–S2, сценарное допущение пользователя",
        "2025 RUB, не официальная оценка",
        basis,
        true,
    )
}
#[derive(Clone)]
pub(crate) struct Deck {
    pub id: u64,
    pub a: Vec2,
    pub b: Vec2,
    pub profile: Profile,
    pub raised: bool,
}
#[derive(Clone)]
pub(crate) struct Input {
    pub streets: Vec<Street>,
    pub decks: Vec<Deck>,
    pub turns: Vec<(Vec2, JunctionEdit)>,
    pub places: Vec<planning::districts::Feature>,
    pub district: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub target: u64,
    pub budget: u64,
    pub capex_a: u64,
    pub opex_a: u64,
    pub capex_b: u64,
    pub opex_b: u64,
    pub annual_fap_slots: u32,
    pub annual_hub_slots: u32,
    pub annual_branch_slots: u32,
    pub new_slots: u32,
    pub shuttle_seats: u32,
    pub wait_minutes: u32,
    pub travel_limit: u32,
    pub connector_m: u32,
    pub car_percent: u32,
    pub limited_percent: u32,
    pub demand_per_1000: u32,
    pub horizon_days: u32,
    pub start_day: u32,
    pub lead_a: u32,
    pub lead_b: u32,
    pub accessible_shuttle: bool,
    pub swap_klin: bool,
    pub close_a: u64,
    pub close_b: u64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            target: 0,
            budget: 18_000_000,
            capex_a: 13_500_000,
            opex_a: 2_250_000,
            capex_b: 3_000_000,
            opex_b: 5_000_000,
            annual_fap_slots: 3000,
            annual_hub_slots: 20000,
            annual_branch_slots: 6000,
            new_slots: 6000,
            shuttle_seats: 6000,
            wait_minutes: 15,
            travel_limit: 120,
            connector_m: 1500,
            car_percent: 50,
            limited_percent: 15,
            demand_per_1000: 1000,
            horizon_days: 1095,
            start_day: 0,
            lead_a: 365,
            lead_b: 0,
            accessible_shuttle: true,
            swap_klin: false,
            close_a: 0,
            close_b: 0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Study {
    pub settings: Config,
    pub baseline: sim::Baseline,
    pub a: sim::Scenario,
    pub b: sim::Scenario,
    pub comparison: sim::Comparison,
    pub source: String,
    pub cache_hits: usize,
    pub model_version: String,
    pub source_notes: Vec<String>,
    #[serde(default)]
    pub layer_joins: Vec<LayerJoinEvidence>,
}
fn mm(x: f32) -> i64 {
    (f64::from(x) * 1000.).round() as i64
}
fn edge_id(corridor: u64, a: &sim::Node, b: &sim::Node) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for x in [
        corridor,
        a.x_mm as u64,
        a.y_mm as u64,
        a.layer as u64,
        b.x_mm as u64,
        b.y_mm as u64,
        b.layer as u64,
    ] {
        for v in x.to_le_bytes() {
            h = (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        }
    }
    h.max(1)
}
fn travel_ms(length_mm: u64, kph: u16) -> u64 {
    (length_mm * 3600)
        .div_ceil(u64::from(kph.max(1)) * 1000)
        .max(1)
}
fn source_tag<'a>(s: Option<&'a ObjectSource>, key: &str) -> Option<&'a str> {
    s?.attributes.get(key).map(String::as_str)
}
fn modal_flags(profile: &Profile, source: Option<&ObjectSource>) -> [bool; 4] {
    let access = source_tag(source, "access");
    let deny = matches!(access, Some("no" | "private"));
    let path_only = matches!(
        source_tag(source, "highway"),
        Some("footway" | "path" | "steps" | "pedestrian" | "cycleway" | "bridleway")
    );
    let motor = profile.band_count(BandKind::Travel) > 0
        && !path_only
        && !profile.fire_access
        && !deny
        && !matches!(source_tag(source, "motor_vehicle"), Some("no" | "private"))
        && !matches!(source_tag(source, "motorcar"), Some("no" | "private"));
    let sidewalk = profile.band_count(BandKind::Sidewalk) > 0;
    let walk = (sidewalk || motor && profile.road_class != RoadClass::Expressway)
        && !deny
        && !matches!(source_tag(source, "foot"), Some("no" | "private"));
    let cycle = (profile.band_count(BandKind::Cycle) > 0
        || motor && profile.road_class != RoadClass::Expressway)
        && !deny
        && !matches!(source_tag(source, "bicycle"), Some("no" | "private"));
    let rail =
        (profile.band_count(BandKind::Rail) + profile.band_count(BandKind::Tram) > 0) && !deny;
    [walk, motor, cycle, rail]
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct LayerJoinEvidence {
    pub elevated_way: String,
    pub ground_way: String,
    pub bridge_or_tunnel: String,
}
fn osm_way(s: &Street) -> bool {
    s.source.as_ref().is_some_and(|o| {
        o.provider.eq_ignore_ascii_case("OpenStreetMap")
            && (source_tag(Some(o), "osm_type") == Some("way")
                || o.reference
                    .starts_with("https://www.openstreetmap.org/way/"))
            && source_tag(Some(o), "osm_id").is_some()
    })
}
fn explicit_structure(s: &Street) -> Option<&'static str> {
    if s.layer == 0 || !osm_way(s) {
        return None;
    }
    let tag = |key| {
        source_tag(s.source.as_ref(), key).is_some_and(|v| !matches!(v, "no" | "false" | "0" | ""))
    };
    if tag("bridge") {
        Some("bridge")
    } else if tag("tunnel") {
        Some("tunnel")
    } else {
        None
    }
}
fn endpoint_key(p: Vec2) -> (u32, u32) {
    let exact = |v: f32| if v == 0. { 0 } else { v.to_bits() };
    (exact(p.x), exact(p.y))
}
fn endpoint_root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x]
    }
    x
}
/// OSM layer is relative at crossings, not a refusal to follow a shared way endpoint.
/// Accept only exact pre-snap endpoints of distinct sourced OSM ways, one with an explicit
/// bridge/tunnel tag on a nonzero layer, the other at grade, with at least one shared mode.
/// Never join nearby segments, a crossing interior or unsourced hand-drawn endpoints.
fn osm_layer_continuations(
    n: &NetworkGraph,
    streets: &[Street],
) -> (Vec<usize>, Vec<LayerJoinEvidence>) {
    let mut parent = (0..n.nodes.len()).collect::<Vec<_>>();
    let mut street_nodes = BTreeMap::<u64, BTreeSet<usize>>::new();
    for e in &n.edges {
        if let Some(r) = e.street {
            street_nodes
                .entry(r.id)
                .or_default()
                .extend([e.start, e.end]);
        }
    }
    let mut ends = BTreeMap::<(u32, u32), Vec<(&Street, Vec2)>>::new();
    for s in streets.iter().filter(|s| osm_way(s)) {
        if s.points.len() < 2 {
            continue;
        }
        ends.entry(endpoint_key(s.points[0]))
            .or_default()
            .push((s, s.points[0]));
        let p = *s.points.last().unwrap();
        ends.entry(endpoint_key(p)).or_default().push((s, p));
    }
    let node_at = |s: &Street, p: Vec2| {
        street_nodes
            .get(&s.id)?
            .iter()
            .copied()
            .filter(|&i| n.nodes[i].1 == s.layer && n.nodes[i].0.distance(p) <= 0.35)
            .min_by(|&a, &b| {
                n.nodes[a]
                    .0
                    .distance_squared(p)
                    .total_cmp(&n.nodes[b].0.distance_squared(p))
                    .then_with(|| n.nodes[a].0.x.total_cmp(&n.nodes[b].0.x))
                    .then_with(|| n.nodes[a].0.y.total_cmp(&n.nodes[b].0.y))
            })
    };
    let mut evidence = BTreeSet::new();
    for group in ends.values_mut() {
        group.sort_by_key(|(s, _)| s.id);
        for &(upper, p) in group.iter() {
            let Some(tag) = explicit_structure(upper) else {
                continue;
            };
            let Some(a) = node_at(upper, p) else { continue };
            let modes = modal_flags(&upper.profile, upper.source.as_ref());
            for &(ground, q) in group.iter() {
                if ground.layer != 0 || ground.id == upper.id {
                    continue;
                }
                // No road-to-rail continuation based on incidental sidewalk/profile data.
                let same_family = ["highway", "railway"].iter().any(|key| {
                    source_tag(upper.source.as_ref(), key).is_some()
                        && source_tag(ground.source.as_ref(), key).is_some()
                });
                let ground_modes = modal_flags(&ground.profile, ground.source.as_ref());
                if !same_family || !modes.iter().zip(ground_modes).any(|(&u, v)| u && v) {
                    continue;
                }
                let Some(b) = node_at(ground, q) else {
                    continue;
                };
                let a = endpoint_root(&mut parent, a);
                let b = endpoint_root(&mut parent, b);
                if a != b {
                    // Prefer a layer-0 representative. Edges retain road ID, length, direction and mode;
                    // turn rules now attach to the same true junction instead of artificial connector arcs.
                    parent[a] = b;
                }
                evidence.insert(LayerJoinEvidence {
                    elevated_way: upper.source.as_ref().unwrap().reference.clone(),
                    ground_way: ground.source.as_ref().unwrap().reference.clone(),
                    bridge_or_tunnel: tag.into(),
                });
            }
        }
    }
    for i in 0..parent.len() {
        parent[i] = endpoint_root(&mut parent, i);
    }
    (parent, evidence.into_iter().collect())
}
#[cfg(test)]
fn graph(input: &Input) -> Result<sim::Graph, String> {
    graph_with_joins(input).map(|x| x.0)
}

fn graph_with_joins(input: &Input) -> Result<(sim::Graph, Vec<LayerJoinEvidence>), String> {
    // Reuse the production topology builder. Explicit structures attach at their ends only;
    // unsourced generated fire axes are not ordinary public travel corridors.
    let links: Vec<_> = input
        .decks
        .iter()
        .map(|d| if d.raised { (d.a, d.a) } else { (d.a, d.b) })
        .collect();
    let eligible: Vec<_> = input
        .streets
        .iter()
        .filter(|s| {
            !matches!(source_tag(s.source.as_ref(), "railway"), Some("platform"))
                && !matches!(
                    source_tag(s.source.as_ref(), "public_transport"),
                    Some("platform")
                )
                && !matches!(source_tag(s.source.as_ref(), "highway"), Some("platform"))
        })
        .cloned()
        .collect();
    let n = build_network(&eligible, &links, &[]);
    let (parent, layer_joins) = osm_layer_continuations(&n, &eligible);
    let streets: BTreeMap<_, _> = input.streets.iter().map(|s| (s.id, s)).collect();
    let mut order: Vec<_> = parent
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    order.sort_by_key(|&i| (n.nodes[i].1, mm(n.nodes[i].0.x), mm(n.nodes[i].0.y)));
    let mut index = vec![0; n.nodes.len()];
    let mut nodes = Vec::<sim::Node>::new();
    for i in order {
        let (p, l) = n.nodes[i];
        let node = sim::Node {
            x_mm: mm(p.x),
            y_mm: mm(p.y),
            layer: l,
        };
        if nodes.last() != Some(&node) {
            nodes.push(node)
        }
        index[i] = nodes.len() - 1;
    }
    for i in 0..index.len() {
        index[i] = index[parent[i]];
    }
    let mut edges = BTreeMap::<u64, sim::Edge>::new();
    let mut approach = BTreeMap::<usize, Vec<(u64, ApproachKey, bool)>>::new();
    for (i, e) in n.edges.iter().enumerate() {
        let (id, profile, source, street) = if let Some(r) = e.street {
            let Some(s) = streets.get(&r.id) else {
                continue;
            };
            (s.id, &s.profile, s.source.as_ref(), true)
        } else if let Some(&j) = n.deck_index.get(&i) {
            let d = &input.decks[j];
            if d.raised {
                continue;
            }
            (d.id, &d.profile, None, false)
        } else {
            continue;
        };
        let platform = matches!(source_tag(source, "railway"), Some("platform"))
            || matches!(source_tag(source, "public_transport"), Some("platform"))
            || matches!(source_tag(source, "highway"), Some("platform"));
        if platform {
            continue;
        }
        let [walk, motor, cycle, rail] = modal_flags(profile, source);
        let speed = profile.speed_limit_kph.unwrap_or(match profile.road_class {
            RoadClass::Access => 20,
            RoadClass::Local => 30,
            RoadClass::Collector => 40,
            RoadClass::Arterial => 60,
            RoadClass::Expressway => 80,
        });
        let len = (f64::from(e.length) * 1000.).round().max(1.) as u64;
        for (u, v, reverse) in [(e.start, e.end, false), (e.end, e.start, true)] {
            let directional = match profile.direction {
                Direction::Both => true,
                Direction::Forward => !reverse,
                Direction::Reverse => reverse,
            };
            // Pedestrian direction isn't motor one-way; bicycle exceptions explicit in tags.
            let walkdir = match source_tag(source, "oneway:foot") {
                Some("yes" | "1") => !reverse,
                Some("-1") => reverse,
                _ => true,
            };
            let cycledir = source_tag(source, "oneway:bicycle") == Some("no") || directional;
            let cost = [
                (walk && walkdir).then(|| travel_ms(len, 4)),
                (motor && directional).then(|| travel_ms(len, speed)),
                (cycle && cycledir).then(|| travel_ms(len, 15)),
                (rail && directional).then(|| travel_ms(len, 50)),
            ];
            let (a, b) = (index[u], index[v]);
            if a == b || cost.iter().all(Option::is_none) {
                continue;
            }
            let key = edge_id(id, &nodes[a], &nodes[b]);
            let edge = sim::Edge {
                id: key,
                corridor: id,
                from: a,
                to: b,
                length_mm: len,
                cost_ms: cost,
            };
            if let Some(old) = edges.insert(key, edge.clone()) {
                if old != edge {
                    return Err("Конфликт стабильных ID дуг".into());
                }
            }
            if street && motor && directional {
                approach.entry(a).or_default().push((
                    key,
                    ApproachKey {
                        street: id,
                        reversed: reverse,
                    },
                    false,
                ));
                approach.entry(b).or_default().push((
                    key,
                    ApproachKey {
                        street: id,
                        reversed: !reverse,
                    },
                    true,
                ));
            }
        }
    }
    let mut bans = BTreeSet::new();
    for (p, r) in &input.turns {
        for (i, node) in nodes.iter().enumerate() {
            if node.layer != 0
                || ((node.x_mm as f64 / 1000. - p.x as f64)
                    .hypot(node.y_mm as f64 / 1000. - p.y as f64))
                    >= 0.5
            {
                continue;
            }
            let Some(entries) = approach.get(&i) else {
                continue;
            };
            for &(a, x, inbound) in entries {
                if !inbound {
                    continue;
                }
                for &(b, y, incoming) in entries {
                    if !incoming && r.prohibited.contains(&(x, y)) {
                        bans.insert((a, b));
                    }
                }
            }
        }
    }
    let result = sim::Graph {
        nodes,
        edges: edges.into_values().collect(),
        motor_turn_bans: bans,
    };
    result.validate()?;
    Ok((result, layer_joins))
}
#[derive(Clone, Copy)]
struct Census {
    osm: u64,
    census: u32,
    scaled: u32,
    oktmo: &'static str,
}
fn census() -> Vec<Census> {
    include_str!("../sim/data/nikolaevsky-census.csv")
        .lines()
        .skip(1)
        .filter_map(|line| {
            let v: Vec<_> = line.split(',').collect();
            Some(Census {
                osm: v.first()?.parse().ok()?,
                oktmo: v.get(1)?,
                census: v.get(2)?.parse().ok()?,
                scaled: v.get(3)?.parse().ok()?,
            })
        })
        .collect()
}
fn place(d: &planning::districts::Feature, basis: &str) -> sim::Place {
    let p = d.points.iter().copied().sum::<Vec2>() / d.points.len().max(1) as f32;
    let source = d
        .source
        .as_ref()
        .map(|s| s.reference.as_str())
        .unwrap_or("Нативная модель пользователя");
    sim::Place {
        id: d.id,
        label: d.name.clone(),
        x_mm: mm(p.x),
        y_mm: mm(p.y),
        provenance: provenance(source, "исходный проект", basis, true),
    }
}
fn groups(n: u32, c: &Config) -> [u32; 3] {
    let car = n * c.car_percent / 100;
    let limited = n * c.limited_percent / 100;
    [car, n - car - limited, limited]
}
fn service_id(id: u64, tag: u64) -> u64 {
    id.rotate_left(17) ^ tag
}
fn make_service(
    mut p: sim::Place,
    tag: u64,
    label: String,
    source: &str,
    basis: &str,
    slots: u32,
) -> sim::Service {
    p.id = service_id(p.id, tag);
    p.label = label;
    p.provenance = provenance(source, "2025/описание учреждения", basis, true);
    sim::Service{place:p,annual_slots:slots,capacity_basis:hypothesis("Годовые условные слоты посещений; фактическая производительность и расписание неизвестны")}
}
fn fap_match(d: &planning::districts::Feature) -> Option<&'static str> {
    let osm = source_tag(d.source.as_ref(), "osm_id")?;
    include_str!("../sim/data/nikolaevsky-fap.csv")
        .lines()
        .skip(1)
        .find_map(|line| {
            let v: Vec<_> = line.split(',').collect();
            (v.get(1) == Some(&osm)).then(|| v[0])
        })
}
fn pilot(
    input: &Input,
    c: &Config,
) -> Result<(sim::Baseline, u64, u64, Vec<String>, Vec<LayerJoinEvidence>), String> {
    if !input.district {
        return Err("Откройте редактируемую модель Николаевского района с исходной границей ОКТМО 73625000; пилот не подставляет её население в другой проект.".into());
    }
    if c.car_percent > 100 || c.limited_percent > 100 || c.car_percent + c.limited_percent > 100 {
        return Err("Сумма долей групп больше 100%".into());
    }
    let lookup: BTreeMap<_, _> = census().into_iter().map(|x| (x.osm, x)).collect();
    let mut used = BTreeSet::new();
    let mut origins = vec![];
    let mut facilities = vec![];
    let mut hub = None;
    let mut default_target = None;
    for d in &input.places {
        if d.kind != planning::districts::Kind::SettlementPoint {
            continue;
        }
        let Some(raw) = source_tag(d.source.as_ref(), "osm_id").and_then(|v| v.parse::<u64>().ok())
        else {
            continue;
        };
        let Some(weight) = lookup.get(&raw) else {
            continue;
        };
        if !used.insert(raw) {
            return Err("Повторяющийся OSM центр поселения".into());
        }
        let inferred = if c.swap_klin && matches!(raw, 2622162073 | 2622162079) {
            lookup
                .get(&if raw == 2622162073 {
                    2622162079
                } else {
                    2622162073
                })
                .unwrap_or(weight)
        } else {
            weight
        };
        let ambiguity = if matches!(raw, 2622162073 | 2622162079) {
            " Два Клина: соответствие координат и ОКТМО спорно; веса пары сохраняются, есть альтернативное распределение."
        } else {
            ""
        };
        let p=place(d,&format!("Центр поселения (не адрес жителей); ОКТМО {}, ВПН-2021 {} чел.; 2025 {} чел. (сельское распределение синтетическое).{}",inferred.oktmo,inferred.census,inferred.scaled,ambiguity));
        origins.push(sim::Origin {
            place: p.clone(),
            residents: groups(inferred.scaled, c),
        });
        if let Some(row) = fap_match(d) {
            facilities.push(make_service(
                p.clone(),
                41,
                format!("ФАП · {} (центр-прокси)", d.name),
                FAP_URL,
                &format!(
                    "Строка {row} тарифного реестра 2025; не подтверждение текущего режима работы"
                ),
                c.annual_fap_slots,
            ));
        }
        if raw == 1305073550 {
            default_target = Some(d.id);
        }
        if matches!(raw, 2425883657 | 1873618414 | 1305073550) {
            facilities.push(make_service(
                p.clone(),
                42,
                format!("Филиал ЦРБ · {} (центр-прокси)", d.name),
                HOSPITAL_URL,
                "Описание учреждения, дата и точный адрес филиала не подтверждены",
                c.annual_branch_slots,
            ));
        }
        if raw == 1028723760 {
            let s = make_service(
                p.clone(),
                43,
                "Николаевская ЦРБ · центр-прокси".into(),
                HOSPITAL_URL,
                "Описание районной больницы; не точный адрес объекта",
                c.annual_hub_slots,
            );
            hub = Some(s.place.id);
            facilities.push(s);
        }
    }
    let residents: u32 = origins.iter().flat_map(|x| x.residents).sum();
    if used.len() != 59 || residents != 20875 {
        return Err(format!("Контроль данных не пройден: {} из 59 поселений, {} из 20 875 жителей; не перераспределяем недостающих жителей",used.len(),residents));
    }
    let target = if c.target == 0 {
        default_target.ok_or("Нет населённого пункта для теста")?
    } else if c.target == u64::MAX {
        // Prioritisation by modeled synthetic weight only, not verified lack of service.
        origins
            .iter()
            .filter(|o| {
                !facilities
                    .iter()
                    .any(|f| f.place.x_mm == o.place.x_mm && f.place.y_mm == o.place.y_mm)
            })
            .max_by_key(|o| {
                (
                    o.residents.iter().sum::<u32>(),
                    std::cmp::Reverse(o.place.id),
                )
            })
            .map(|o| o.place.id)
            .ok_or("Нет центра без привязанной точки реестра")?
    } else {
        c.target
    };
    if !origins.iter().any(|o| o.place.id == target) {
        return Err("Целевой населённый пункт отсутствует".into());
    }
    let n_fap = facilities
        .iter()
        .filter(|x| x.place.label.starts_with("ФАП"))
        .count();
    let mut notes=vec![format!("{} ФАП из тарифного перечня 2025 (21 строка; Клин исключён по спорной привязке) и 4 узла ЦРБ, привязанные к центрам поселений.",n_fap),"Doctor73 в undated описании упоминает 26 ФАП, тарифный перечень 2025 содержит 21 строку; не считаем ни один список исчерпывающим. Территория обслуживания ЦРБ включает Большой Чирклей и другие центры; привязка участка не подтверждает наличие/отсутствие местного здания или его ёмкость: https://doctor73.ru/clinics/nikolaevskij/4061/0/territory".into(),"3 OSM locality не имеют соответствия переписи; население им не присвоено. 59/59 законных населённых пунктов; 22 121 (ВПН-2021), 20 875 (2025), 5 523 городских / 15 352 сельских.".into(),"Статическая достижимость при свободном движении: пешеход 4 км/ч, велосипед 15 км/ч, железнодорожный коридор 50 км/ч (геометрическая связность, НЕ пассажирское расписание), авто по скорости профиля/условным классам 20/30/40/60/80 км/ч. Наземные центры привязаны к ближайшим вершинам режима, подход 4 км/ч; не учитывает локальные препятствия и реальные входы.".into(),"Альтернативный кандидат: максимальный условный вес среди центров без привязанной точки из использованного перечня. Это сигнал о пробеле данных, не доказательство отсутствия медпомощи. A — новый локальный объём первичной помощи (Канадей: опубликовано извещение закупки ФАП 02.12.2026, 0168500000626004013, не факт ввода); B — условный доступный шаттл к районному узлу. Бюджет только дополнительных мероприятий: нет реального единого бюджета или подтверждения полномочий. Приоритет распределения: минимальное время, затем стабильный ID; группы не прогноз индивидуального поведения.".into(),"Исходный бюджет старого района 2026: доходы/расходы 1 042 174 305,83 ₽, трансферты 923 100 305,83 ₽, собственные доходы 119 074 000 ₽, дорожный фонд 16 319 100 ₽, строка регулируемых перевозок 3 018 873,68 ₽/год. Не исполнение и не свободные средства. Бюджет нового округа 2027 неизвестен; OPEX B требует отдельного финансирования.".into(),"Показатели — условные визиты за горизонт, не число реально обслуженных людей. Один визит/чел/год — параметр; три чувствительности (время −20%/+25%, ёмкость +25%/−25%), не доверительные интервалы. Доступность до 15/30/60 мин учитывает и ёмкость.".into()];
    let (graph, layer_joins) = graph_with_joins(input)?;
    notes.push(format!("Связность OSM: {} подтверждённых совпадающих пар концов bridge/tunnel → наземный OSM way; соединены только точные исходные концы с совместимыми режимами, не пересечения уровней, без добавления новой дороги.",layer_joins.len()));
    let b=sim::Baseline{graph,origins,services:facilities,assumptions:sim::Assumptions{as_of:"2025-01-01 baseline; roster 2025; scenario day 0 hypothetical".into(),price_year:2025,horizon_days:c.horizon_days,demand_per_1000:c.demand_per_1000,max_connector_m:c.connector_m,max_trip_minutes:c.travel_limit,budget_rub:c.budget,authority:AUTH.into(),population_basis:provenance(&format!("{POP_URL}; {CENSUS_URL}"),"2021 census; 2025-01-01","Census controls weighted to official 2025 urban/rural totals; not addresses or actual household groups",true),budget_basis:hypothesis("Лимит дополнительных расходов, не утверждённая бюджетная роспись. CAPEX при старте, OPEX пропорционально действию за горизонт; 365 дней в году")}};
    Ok((
        b,
        target,
        hub.ok_or("Районный узел не найден")?,
        notes,
        layer_joins,
    ))
}
fn run_study(input: Input, mut c: Config) -> Result<Study, String> {
    let (baseline, target, hub, source_notes, layer_joins) = pilot(&input, &c)?;
    c.target = target;
    let mut engine = sim::Engine::new(baseline)?;
    let o = engine
        .baseline()
        .origins
        .iter()
        .find(|x| x.place.id == target)
        .ok_or("target")?;
    let local = make_service(
        o.place.clone(),
        44,
        format!("Сценарный ФАП / мобильная услуга · {}", o.place.label),
        "Сценарий A",
        "Не существующий объект: условная площадка в центре поселения",
        c.new_slots,
    );
    let event = |id, label: &str, capex, opex, lead, change| sim::Event {
        id,
        label: label.into(),
        effective_day: c.start_day,
        lead_days: lead,
        capex_rub: capex,
        annual_opex_rub: opex,
        authority: AUTH.into(),
        provenance: hypothesis("Пользовательские параметры, не утверждённое финансирование"),
        change,
    };
    let mut a = engine.branch("A · локальная услуга");
    a.events.push(event(
        1,
        "ФАП / мобильная услуга",
        c.capex_a,
        c.opex_a,
        c.lead_a,
        sim::Change::AddService(local),
    ));
    let mut b = engine.branch("B · связь с районным узлом");
    b.events.push(event(
        2,
        "Доступный шаттл",
        c.capex_b,
        c.opex_b,
        c.lead_b,
        sim::Change::AddShuttle(sim::Shuttle {
            origin: target,
            service: hub,
            annual_seats: c.shuttle_seats,
            wait_minutes: c.wait_minutes,
            accessible: c.accessible_shuttle,
        }),
    ));
    if c.close_a != 0 {
        a.events.push(event(
            3,
            "Условное закрытие коридора A",
            0,
            0,
            0,
            sim::Change::CloseCorridor(c.close_a),
        ));
    }
    if c.close_b != 0 {
        b.events.push(event(
            4,
            "Условное закрытие коридора B",
            0,
            0,
            0,
            sim::Change::CloseCorridor(c.close_b),
        ));
    }
    let comparison = engine.compare(&a, &b)?;
    Ok(Study {
        settings: c,
        baseline: engine.baseline().clone(),
        a,
        b,
        comparison,
        source: "Открытая модель Николаевского района; никакой правки источника".into(),
        cache_hits: engine.cache_hits(),
        model_version: sim::VERSION.into(),
        source_notes,
        layer_joins,
    })
}
#[derive(Default)]
pub(crate) struct Panel {
    config: Config,
    study: Option<Study>,
    source_key: Option<(u64, u64, u64)>,
    job: Option<Mutex<mpsc::Receiver<Result<Study, String>>>>,
    job_key: Option<(u64, u64, u64)>,
    message: String,
    layer: usize,
    map_metric: usize,
    selected: Option<u64>,
    history: Vec<Config>,
    prior: Option<Config>,
    residents_tab: bool,
    residents: residents::Panel,
    traffic_tab: bool,
    traffic: traffic::Panel,
    economy_tab: bool,
    economy: economy::Panel,
    governance_tab: bool,
    governance: governance::Panel,
    calibration_tab: bool,
    calibration: calibration::Panel,
}
impl Panel {
    fn poll(&mut self, ctx: &egui::Context, key: (u64, u64, u64)) {
        let result = self
            .job
            .as_ref()
            .and_then(|r| match r.lock().ok()?.try_recv() {
                Ok(v) => Some(v),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Рабочий поток остановился".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some(result) = result {
            self.job = None;
            match result{Ok(study) if self.job_key==Some(key)=>{self.config=study.settings.clone();self.prior=Some(self.config.clone());self.study=Some(study);self.source_key=Some(key);self.message="Расчёт завершён. Проект не изменён.".into()},Ok(_)=>self.message="Исходная модель изменилась во время расчёта. Результат не применяется к другой ревизии.".into(),Err(e)=>self.message=format!("Расчёт не выполнен: {e}")}
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    fn start(
        &mut self,
        input: Input,
        key: (u64, u64, u64),
        config: Config,
        expected: Option<(String, String, String)>,
    ) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(Mutex::new(rx));
        self.job_key = Some(key);
        self.message = "Вычисление в фоновом потоке…".into();
        std::thread::spawn(move || {
            let result=run_study(input,config).and_then(|s|if expected.as_ref().is_some_and(|(base,a,b)|base!=&s.a.baseline_fingerprint || sim::fingerprint(&s.a).ok().as_ref()!=Some(a) || sim::fingerprint(&s.b).ok().as_ref()!=Some(b)){Err("Сохранённый снимок относится к другой ревизии; откройте исходную модель или создайте новый расчёт".into())}else{Ok(s)});
            let _ = tx.send(result);
        });
    }
    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        plan: &Planning,
        streets: &StreetEditor,
        project: u64,
        orbit: &mut Orbit,
        parent: Option<&winit::window::Window>,
    ) {
        let key = (project, streets.revision, plan.simulation_stamp());
        self.poll(ui.ctx(), key);
        if std::env::args().any(|a|a=="--calibration-ui-smoke"){self.calibration_tab=true;self.governance_tab=false;self.economy_tab=false;self.traffic_tab=false;self.residents_tab=false;}
        if std::env::args().any(|a| a == "--governance-ui-smoke") {self.governance_tab=true;self.economy_tab=false;self.traffic_tab=false;self.residents_tab=false;}
        if std::env::args().any(|a| a == "--economy-ui-smoke") { self.economy_tab=true; self.residents_tab=false; self.traffic_tab=false; }
        if std::env::args().any(|a| a == "--residents-ui-smoke") {
            self.residents_tab = true;
        }
        if traffic_smoke() {
            self.traffic_tab = true;
            self.residents_tab = false;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(
                    !self.residents_tab && !self.traffic_tab && !self.economy_tab && !self.governance_tab && !self.calibration_tab,
                    "Доступность · S0–S2",
                )
                .clicked()
            {
                self.residents_tab = false;
                self.traffic_tab = false;
                self.economy_tab = false;
                self.governance_tab = false;self.calibration_tab=false;
            }
            if ui
                .selectable_label(self.residents_tab, "Жители · S3")
                .clicked()
            {
                self.residents_tab = true;
                self.traffic_tab = false;
                self.economy_tab = false;
                self.governance_tab = false;self.calibration_tab=false;
            }
            if ui
                .selectable_label(self.traffic_tab, "Транспорт · S4")
                .clicked()
            {
                self.residents_tab = false;
                self.traffic_tab = true;
                self.economy_tab = false;
                self.governance_tab = false;self.calibration_tab=false;
            }
            if ui.selectable_label(self.economy_tab,"Экономика · S5").clicked(){self.economy_tab=true;self.traffic_tab=false;self.residents_tab=false;self.governance_tab=false;self.calibration_tab=false;}
            if ui.selectable_label(self.governance_tab,"Решения · S6").clicked(){self.governance_tab=true;self.economy_tab=false;self.traffic_tab=false;self.residents_tab=false;self.calibration_tab=false;}
            if ui.selectable_label(self.calibration_tab,"Достоверность · S7").clicked(){self.calibration_tab=true;self.governance_tab=false;self.economy_tab=false;self.traffic_tab=false;self.residents_tab=false;}
        });
        if self.calibration_tab{self.calibration.show(ui,plan,streets,(project,streets.revision,plan.residents_stamp()),parent);return;}
        if self.governance_tab {self.governance.show(ui,plan,streets,project,parent);return;}
        if self.economy_tab {self.economy.show(ui,plan,streets,key,parent);return;}
        if self.traffic_tab {
            self.traffic.show(
                ui,
                plan,
                streets,
                (project, streets.revision, plan.residents_stamp()),
                orbit,
                parent,
                self.residents.settings(),
            );
            return;
        }

        if self.residents_tab {
            self.residents.show(
                ui,
                plan,
                streets,
                (project, streets.revision, plan.residents_stamp()),
                orbit,
                parent,
            );
            return;
        }
        let input_key = key;
        let valid = self.source_key == Some(key);
        let before = self.config.clone();
        let mut undid = false;
        ui.heading("Лаборатория решений · S0–S2");
        ui.label("Николаевский район: доступность первичной помощи");
        ui.small(CONDITIONS);
        ui.separator();
        if !plan.simulation_district() {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Откройте редактируемый районный .urbanthat с исходной границей ОКТМО 73625000.",
            );
            return;
        }
        ui.label(
            "20 875 жителей (2025) · 59 поселений (ВПН-2021) · 3 неизвестных locality исключены",
        );
        ui.hyperlink_to("Ульяновскстат · 2025", POP_URL);
        ui.hyperlink_to("ВПН 2021 · обработка, CC BY 4.0", CENSUS_URL);
        ui.hyperlink_to("ФАП · тарифный реестр 2025", FAP_URL);
        ui.hyperlink_to("ЦРБ · описание учреждения", HOSPITAL_URL);
        ui.hyperlink_to(
            "Исходный бюджет прежнего района 2026 · решение №159",
            BUDGET_URL,
        );
        if self.config.opex_b > 3_018_873 {
            ui.colored_label(Color32::YELLOW,"OPEX B больше всей исходной строки муниципальных перевозок 2026 (3,019 млн ₽/год). Нужны дополнительное финансирование и подтверждённые полномочия; это не автоматическое перераспределение.");
        }
        let smoke = std::env::args().any(|a| a == "--simulation-ui-smoke");
        if smoke {
            ui.colored_label(
                Color32::LIGHT_RED,
                "QA · СИНТЕТИЧЕСКАЯ СЕТКА, НЕ ГЕОГРАФИЯ РАЙОНА",
            );
            if !plan.dirty
                && !streets.dirty
                && self.job.is_none()
                && self.study.is_none()
                && self.message.is_empty()
            {
                let mut smoke_config = self.config.clone();
                smoke_config.target = u64::MAX;
                self.start(plan.simulation_input(streets), key, smoke_config, None);
            }
        }
        let busy = self.job.is_some();
        ui.add_enabled_ui(!busy,|ui|{
            egui::ComboBox::from_id_salt("sim_target").selected_text(plan.districts.iter().find(|d|d.id==self.config.target).map(|d|d.name.as_str()).unwrap_or(if self.config.target==u64::MAX{"Наибольший вес без точки в перечне"}else{"Канадей (пилотный кандидат)"})).width(ui.available_width()-12.).show_ui(ui,|ui|{ui.selectable_value(&mut self.config.target,0,"Канадей · пилот (есть филиал)");ui.selectable_value(&mut self.config.target,u64::MAX,"Наибольший вес без точки в перечне (не доказательство дефицита)");let set:BTreeSet<_>=census().iter().map(|x|x.osm).collect();for d in plan.districts.iter().filter(|d|d.kind==planning::districts::Kind::SettlementPoint&&source_tag(d.source.as_ref(),"osm_id").and_then(|x|x.parse::<u64>().ok()).is_some_and(|x|set.contains(&x))){ui.selectable_value(&mut self.config.target,d.id,format!("{} · {}",d.name,d.id));}});
            ui.collapsing("Общие предпосылки и дата",|ui|{
                ui.small("День 0 — условный старт; денежные суммы в рублях 2025 года. Годовой спрос/ёмкость пропорциональны горизонту, OPEX — активным дням.");
                field(ui,"Горизонт, дней",&mut self.config.horizon_days,1..=3660);field(ui,"Старт мероприятий, день",&mut self.config.start_day,0..=3660);money(ui,"Общий лимит, ₽",&mut self.config.budget);
                field(ui,"Посещений / 1000 жителей / год",&mut self.config.demand_per_1000,1..=10000);field(ui,"Группа с авто, %",&mut self.config.car_percent,0..=100);field(ui,"Ограниченная мобильность, %",&mut self.config.limited_percent,0..=100);ui.small(format!("Без авто: {}% (условно)",100u32.saturating_sub(self.config.car_percent.saturating_add(self.config.limited_percent))));
                ui.checkbox(&mut self.config.swap_klin,"Альтернатива: поменять веса двух Клинов (спорная геопривязка)");field(ui,"Макс. подход до графа, м",&mut self.config.connector_m,1..=5000);field(ui,"Макс. поездка, мин",&mut self.config.travel_limit,1..=1440);
            });
            ui.collapsing("Условное закрытие коридора (не правка проекта)",|ui|{ui.small("0 = без закрытия. Введите ID нативной улицы; закрытие моделируется в состоянии на конец горизонта, не по часам.");corridor(ui,"Ветка A",&mut self.config.close_a,streets);corridor(ui,"Ветка B",&mut self.config.close_b,streets);});
            ui.collapsing("Baseline: условная вместимость",|ui|{field(ui,"ФАП, визитов/год на точку",&mut self.config.annual_fap_slots,0..=1000000);field(ui,"Филиал ЦРБ, визитов/год",&mut self.config.annual_branch_slots,0..=1000000);field(ui,"ЦРБ, визитов/год",&mut self.config.annual_hub_slots,0..=1000000);});
            ui.collapsing("A · ФАП / мобильная услуга",|ui|{money(ui,"CAPEX, ₽",&mut self.config.capex_a);money(ui,"OPEX, ₽/год",&mut self.config.opex_a);field(ui,"До ввода, дней",&mut self.config.lead_a,0..=3660);field(ui,"Новые визиты/год",&mut self.config.new_slots,0..=1000000);});
            ui.collapsing("B · Связь с районным узлом",|ui|{money(ui,"CAPEX, ₽",&mut self.config.capex_b);money(ui,"OPEX, ₽/год",&mut self.config.opex_b);field(ui,"До ввода, дней",&mut self.config.lead_b,0..=3660);field(ui,"Поездок туда-обратно/год (слоты)",&mut self.config.shuttle_seats,0..=1000000);field(ui,"Ожидание, мин",&mut self.config.wait_minutes,0..=1440);ui.checkbox(&mut self.config.accessible_shuttle,"Доступный шаттл для ограниченной мобильности");});
            ui.horizontal_wrapped(|ui|{if ui.button("Рассчитать Baseline / A / B").clicked(){self.start(plan.simulation_input(streets),input_key,self.config.clone(),None)}if ui.add_enabled(!self.history.is_empty(),egui::Button::new("Отменить ввод")).clicked(){if let Some(c)=self.history.pop(){self.config=c;undid=true;}}if ui.button("Сбросить допущения").clicked(){self.config=Config::default();}if ui.button("Открыть сохранённый сценарий").clicked(){if let Some(path)=dialog(parent).add_filter("UrbanThat Simulation",&["json"]).pick_file(){match load_study(&path){Ok(s)=>match (sim::fingerprint(&s.a),sim::fingerprint(&s.b)){(Ok(a),Ok(b))=>self.start(plan.simulation_input(streets),input_key,s.settings,Some((s.a.baseline_fingerprint,a,b))),_=>self.message="Некорректный снимок".into()},Err(e)=>self.message=e}}}});
        });
        if !undid && before != self.config && self.prior.as_ref() != Some(&self.config) {
            if self.history.last() != Some(&before) {
                self.history.push(before);
                if self.history.len() > 128 {
                    self.history.remove(0);
                }
            }
            self.prior = Some(self.config.clone());
        }
        if undid {
            self.prior = Some(self.config.clone());
        }
        ui.label(&self.message);
        if busy {
            ui.spinner();
        }
        let Some(study) = &self.study else { return };
        if smoke && valid {
            SMOKE_READY.store(true, std::sync::atomic::Ordering::Release);
        }
        if !valid {
            ui.colored_label(Color32::LIGHT_RED,"Ревизия проекта изменилась. Старый снимок сохранён в памяти, слой скрыт; пересчитайте.");
        }
        if self.config != study.settings {
            ui.colored_label(
                Color32::YELLOW,
                "Параметры изменены: ниже предыдущий расчёт.",
            );
        }
        ui.small(format!(
            "{} · {} · {} узлов / {} направленных дуг",
            study.model_version,
            study.a.baseline_fingerprint,
            study.baseline.graph.nodes.len(),
            study.baseline.graph.edges.len()
        ));
        let cmp = &study.comparison;
        ui.separator();
        ui.heading("Сопоставление · центральный вариант");
        grid(ui, cmp);
        for sh in &cmp.b[0].shuttles {
            let mins = |x: Option<u64>| {
                x.map(|ms| format!("{:.1} мин", ms as f64 / 60_000.))
                    .unwrap_or("маршрут не найден".into())
            };
            ui.small(format!("B · условный маршрут туда: {}; обратно: {}; ожидание {:.1} мин; слоты {}/{} использованы",mins(sh.outbound_ms),mins(sh.return_ms),sh.wait_ms as f64/60_000.,sh.used,sh.slots));
            if !sh.feasible {
                ui.colored_label(Color32::YELLOW,"Граф не подтвердил оба направления в заданный порог. Проверьте сеть/привязки; это НЕ свидетельство отсутствия реального транспортного сообщения.");
            } else if sh.used == 0 {
                ui.small("Маршрут по модели доступен, но ни один дополнительный слот не востребован при данных допущениях.");
            }
        }

        if cmp.a[0].metrics == cmp.baseline[0].metrics
            && cmp.b[0].metrics == cmp.baseline[0].metrics
        {
            ui.label("При этих допущениях ни A, ни B не меняют показатели доступности. Это не подтверждает реальную достаточность услуг: вместимость и часы не измерены. Дополнительные затраты сами по себе не создают пользу.");
        }
        ui.small("P50/P90 — время в одну сторону только выполненных визитов; 0 означает совпадение прокси-центров, не реальную поездку нулевой длительности. Доля = число слотов / весь условный спрос; недостижимость и недостаток мест отдельно.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Весь район").clicked() {
                let (lo, hi) = study.baseline.origins.iter().fold(
                    (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
                    |(lo, hi), o| {
                        let p = Vec2::new(o.place.x_mm as f32 / 1000., o.place.y_mm as f32 / 1000.);
                        (lo.min(p), hi.max(p))
                    },
                );
                let t = (lo + hi) * 0.5;
                orbit.target.x = t.x;
                orbit.target.z = t.y;
                orbit.distance = (hi - lo).max_element() * 1.7;
                orbit.top = true;
            }
            if ui.button("Сохранить JSON-снимок").clicked() {
                if let Some(path) = dialog(parent)
                    .add_filter("JSON", &["json"])
                    .set_file_name("urbanthat-scenario.json")
                    .save_file()
                {
                    self.message = match save_study(&path, study) {
                        Ok(()) => "Снимок сохранён отдельно от проекта".into(),
                        Err(e) => e,
                    };
                }
            }
            if ui.button("Копировать отчёт").clicked() {
                ui.ctx().copy_text(report_text(study));
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Baseline", "A", "B", "Δ A−B"].iter().enumerate() {
                ui.selectable_value(&mut self.layer, i, *label);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Доля выполненных", "Доля ≤30 мин", "Доля ≤60 мин"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.map_metric, i, *label);
            }
        });
        ui.small("Цвет центров — выбранная доля от всего спроса; Δ зелёный = A лучше B, оранжевый = B лучше A. Пустой спрос — серый. Квадраты — прокси исходных услуг. Нажмите центр на карте.");
        egui::ComboBox::from_id_salt("sim_inspect_origin")
            .selected_text(
                self.selected
                    .and_then(|id| study.baseline.origins.iter().find(|o| o.place.id == id))
                    .map(|o| o.place.label.as_str())
                    .unwrap_or("Осмотреть поселение"),
            )
            .show_ui(ui, |ui| {
                for o in &study.baseline.origins {
                    ui.selectable_value(&mut self.selected, Some(o.place.id), &o.place.label);
                }
            });
        if let Some(id) = self.selected.or(Some(study.settings.target)) {
            if let Some(i) = study.baseline.origins.iter().position(|o| o.place.id == id) {
                let o = &study.baseline.origins[i];
                ui.separator();
                ui.heading(&o.place.label);
                ui.small(&o.place.provenance.basis);
                for v in [&cmp.baseline[0], &cmp.a[0], &cmp.b[0]] {
                    if let Some(x) = v.origins.iter().find(|x| x.id == id) {
                        ui.label(format!(
                            "{}: {} / {} · недостижимо {} · нет мест {}",
                            v.label,
                            x.metrics.served,
                            x.metrics.demand,
                            x.metrics.unreachable,
                            x.metrics.capacity_unserved
                        ));
                    }
                }
                if ui.button("Показать поселение").clicked() {
                    orbit.target.x = o.place.x_mm as f32 / 1000.;
                    orbit.target.z = o.place.y_mm as f32 / 1000.;
                    orbit.distance = 5000.;
                    orbit.top = true;
                }
            }
        }
        ui.collapsing("Группы (сценарные)", |ui| {
            for (i, name) in ["С авто", "Без авто", "Ограниченная мобильность"]
                .iter()
                .enumerate()
            {
                ui.strong(*name);
                for v in [&cmp.baseline[0], &cmp.a[0], &cmp.b[0]] {
                    let m = &v.groups[i];
                    ui.small(format!(
                        "{} · {}/{} · вне сети/лимита {}, нет мест {}",
                        v.label, m.served, m.demand, m.unreachable, m.capacity_unserved
                    ));
                }
            }
        });
        ui.collapsing(
            "Чувствительность и источники",
            |ui| {
                for v in [&cmp.baseline, &cmp.a, &cmp.b] {
                    let min = v.iter().map(|r| r.metrics.served).min().unwrap_or(0);
                    let max = v.iter().map(|r| r.metrics.served).max().unwrap_or(0);
                    ui.label(format!("{}: {}–{} визитов (не ДИ)", v[0].label, min, max));
                }
                for n in &study.source_notes {
                    ui.small(n);
                }
                ui.small(format!("Обращений к кэшу маршрутов: {}", study.cache_hits));
            },
        );
    }
    pub(crate) fn draw(
        &mut self,
        ctx: &egui::Context,
        orbit: &Orbit,
        key: (u64, u64, u64),
        plan: &Planning,
        map: bool,
        scene: Option<(&Camera, &GlobalTransform, &ImportState)>,
    ) {
        if self.economy_tab||self.governance_tab||self.calibration_tab {return;}
        if self.traffic_tab {
            if map || scene.is_some() {
                self.traffic
                    .draw(ctx, orbit, (key.0, key.1, plan.residents_stamp()), scene);
            }

            return;
        }
        if !map {
            return;
        }
        if self.residents_tab {
            self.residents
                .draw(ctx, orbit, (key.0, key.1, plan.residents_stamp()));
            return;
        }
        if self.source_key != Some(key) {
            return;
        }
        let Some(s) = &self.study else { return };
        let screen = ctx.screen_rect();
        let clip = ctx.available_rect();
        let painter = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        let px = screen.height() / (orbit.distance * 0.83);
        let to_screen = |p: &sim::Place| {
            let v =
                (Vec2::new(p.x_mm as f32 / 1000., p.y_mm as f32 / 1000.) - orbit.target.xz()) * px;
            screen.center() + egui::vec2(v.x, v.y)
        };
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let mut nearest = None;
        let mut best = 12_f32;
        for service in &s.baseline.services {
            let pos = to_screen(&service.place);
            if clip.contains(pos) {
                painter.rect_stroke(
                    egui::Rect::from_center_size(pos, egui::vec2(20., 20.)),
                    1.,
                    egui::Stroke::new(1.3_f32, Color32::from_rgb(44, 100, 170)),
                );
            }
        }
        for (i, o) in s.baseline.origins.iter().enumerate() {
            let pos = to_screen(&o.place);
            if !clip.contains(pos) {
                continue;
            }
            let metrics = [
                &s.comparison.baseline[0].origins[i].metrics,
                &s.comparison.a[0].origins[i].metrics,
                &s.comparison.b[0].origins[i].metrics,
            ];
            let ratio = |m: &sim::Metrics| {
                if m.demand == 0 {
                    0.
                } else {
                    (match self.map_metric {
                        1 => m.within_30,
                        2 => m.within_60,
                        _ => m.served,
                    }) as f32
                        / m.demand as f32
                }
            };
            let n = if self.layer == 3 {
                ratio(metrics[1]) - ratio(metrics[2])
            } else {
                ratio(metrics[self.layer.min(2)])
            };
            let ink = if metrics[0].demand == 0 {
                Color32::GRAY
            } else if self.layer == 3 {
                if n.abs() < 0.001 {
                    Color32::LIGHT_GRAY
                } else if n > 0. {
                    Color32::from_rgb(35, 180, 118)
                } else {
                    Color32::from_rgb(230, 136, 65)
                }
            } else {
                Color32::from_rgb((220. * (1. - n) + 20.) as u8, (80. + 120. * n) as u8, 95)
            };
            let r = if self.layer == 3 {
                4. + n.abs() * 8.
            } else {
                4. + (metrics[0].demand as f32).sqrt().min(9.)
            };
            painter.circle_filled(pos, r, ink);
            painter.circle_stroke(
                pos,
                r,
                egui::Stroke::new(
                    if self.selected == Some(o.place.id) {
                        2.5
                    } else {
                        1_f32
                    },
                    Color32::from_gray(40),
                ),
            );
            if self.selected == Some(o.place.id) || o.place.id == s.settings.target {
                painter.text(
                    pos + egui::vec2(r + 3., 0.),
                    egui::Align2::LEFT_CENTER,
                    &o.place.label,
                    egui::FontId::proportional(11.),
                    Color32::from_gray(30),
                );
            }
            if let Some(p) = pointer {
                let d = p.distance(pos);
                if d < best {
                    best = d;
                    nearest = Some(o.place.id);
                }
            }
        }
        if !ctx.is_pointer_over_area() && ctx.input(|i| i.pointer.primary_clicked()) {
            if let Some(id) = nearest {
                self.selected = Some(id);
            }
        }
        painter.text(
            clip.left_top() + egui::vec2(12., 16.),
            egui::Align2::LEFT_TOP,
            "СИМУЛЯЦИЯ · условные визиты",
            egui::FontId::proportional(14.),
            Color32::from_gray(35),
        );
    }
}
fn corridor(ui: &mut egui::Ui, label: &str, v: &mut u64, streets: &StreetEditor) {
    let selected = streets.streets.iter().find(|s| s.id == *v);
    egui::ComboBox::from_id_salt(("sim-corridor", label))
        .selected_text(if *v == 0 {
            format!("{label}: нет закрытия")
        } else {
            format!(
                "{label}: {} · {}",
                selected.map(|s| s.name.as_str()).unwrap_or("Неизвестный"),
                v
            )
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(v, 0, "Нет закрытия");
            egui::ScrollArea::vertical().max_height(280.).show_rows(
                ui,
                22.,
                streets.streets.len(),
                |ui, range| {
                    for i in range {
                        let s = &streets.streets[i];
                        ui.selectable_value(v, s.id, format!("{} · {}", s.name, s.id));
                    }
                },
            );
        });
}
fn dialog(parent: Option<&winit::window::Window>) -> rfd::FileDialog {
    let d = rfd::FileDialog::new();
    if let Some(w) = parent {
        d.set_parent(w)
    } else {
        d
    }
}
fn field(ui: &mut egui::Ui, label: &str, v: &mut u32, range: std::ops::RangeInclusive<u32>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(v).range(range));
    });
}
fn money(ui: &mut egui::Ui, label: &str, v: &mut u64) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(v)
                .speed(10000.)
                .range(0..=1_000_000_000_000u64),
        );
    });
}
fn minutes(v: Option<u64>) -> String {
    v.map(|n| format!("{:.1}", n as f64 / 60.))
        .unwrap_or("—".into())
}
fn grid(ui: &mut egui::Ui, c: &sim::Comparison) {
    let r = [&c.baseline[0], &c.a[0], &c.b[0]];
    egui::Grid::new("sim_metrics").striped(true).show(ui, |ui| {
        ui.label("Показатель");
        for s in ["База", "A", "B"] {
            ui.strong(s);
        }
        ui.end_row();
        let rows = [
            ("Спрос", r.map(|x| x.metrics.demand)),
            ("Выполнено", r.map(|x| x.metrics.served)),
            ("Недостижимо", r.map(|x| x.metrics.unreachable)),
            ("Ёмкость исчерпана", r.map(|x| x.metrics.capacity_unserved)),
            ("Слоты услуг", r.map(|x| x.service_slots)),
            ("Шаттл использован", r.map(|x| x.allocated_shuttle_seats)),
            ("≤15 мин", r.map(|x| x.metrics.within_15)),
            ("≤30 мин", r.map(|x| x.metrics.within_30)),
            ("≤60 мин", r.map(|x| x.metrics.within_60)),
            ("CAPEX ₽", r.map(|x| x.capex_rub)),
            ("OPEX ₽", r.map(|x| x.opex_rub)),
            ("Остаток ₽", r.map(|x| x.balance_rub)),
        ];
        for (label, vals) in rows {
            ui.label(label);
            for v in vals {
                ui.label(v.to_string());
            }
            ui.end_row();
        }
        for (label, vals) in [
            ("Среднее, мин", r.map(|x| x.metrics.mean_seconds)),
            ("P50, мин", r.map(|x| x.metrics.p50_seconds)),
            ("P90, мин", r.map(|x| x.metrics.p90_seconds)),
        ] {
            ui.label(label);
            for v in vals {
                ui.label(minutes(v));
            }
            ui.end_row();
        }
    });
}
fn report_text(s: &Study) -> String {
    let mut out = format!(
        "# UrbanThat · Николаевский район · S0–S2\n{}\nСнимок: {}\n{}\n\n",
        s.model_version, s.a.baseline_fingerprint, CONDITIONS
    );
    let c = &s.settings;
    out+=&format!("\n## Допущения\nУсловный горизонт {} дней, старт мероприятий на дне {}, цена 2025, лимит {} ₽. Спрос {} посещений/1000 жителей/год; группы: с авто {}%, ограниченная мобильность {}%, без авто {}%. Максимальный путь {} мин, подход {} м. Годовые слоты: FAP {}, филиал {}, ЦРБ {}, A {}, B {} условных поездок туда-обратно. Лаг A {} / B {} дней, ожидание B {} мин. Клинов альтернативная раскладка: {}.\nПолномочие: {}.\n",c.horizon_days,c.start_day,c.budget,c.demand_per_1000,c.car_percent,c.limited_percent,100u32.saturating_sub(c.car_percent.saturating_add(c.limited_percent)),c.travel_limit,c.connector_m,c.annual_fap_slots,c.annual_branch_slots,c.annual_hub_slots,c.new_slots,c.shuttle_seats,c.lead_a,c.lead_b,c.wait_minutes,c.swap_klin,AUTH);
    for v in [&s.comparison.baseline, &s.comparison.a, &s.comparison.b] {
        let r = &v[0];
        out+=&format!("## {}\nСпрос {} · выполнено {} · недостижимо {} · нет мест {} · <=15/30/60 мин {}/{}/{} · P90 {} мин · CAPEX {} ₽, OPEX {} ₽, остаток {} ₽\n",r.label,r.metrics.demand,r.metrics.served,r.metrics.unreachable,r.metrics.capacity_unserved,r.metrics.within_15,r.metrics.within_30,r.metrics.within_60,minutes(r.metrics.p90_seconds),r.capex_rub,r.opex_rub,r.balance_rub);
    }
    out += &s.source_notes.join("\n");
    out +=
        &format!("\nИсточники: {POP_URL}\n{CENSUS_URL}\n{FAP_URL}\n{HOSPITAL_URL}\n{BUDGET_URL}\n");
    out
}
fn load_study(path: &Path) -> Result<Study, String> {
    use std::io::Read;
    let mut b = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(128 * 1024 * 1024 + 1).read_to_end(&mut b))
        .map_err(|e| e.to_string())?;
    if b.len() > 128 * 1024 * 1024 {
        return Err("Снимок больше 128 МиБ".into());
    }
    serde_json::from_slice(&b).map_err(|e| e.to_string())
}
fn save_study(path: &Path, study: &Study) -> Result<(), String> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(study).map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("Снимок больше 128 МиБ".into());
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Выберите новый файл (снимки не перезаписываются): {e}"))?;
    let result = f.write_all(&bytes).and_then(|_| f.sync_all());
    drop(f);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result.map_err(|e| e.to_string())
}
fn car_component_summary(graph: &sim::Graph) -> (usize, usize) {
    let mut parent = (0..graph.nodes.len()).collect::<Vec<_>>();
    let mut incident = vec![false; graph.nodes.len()];
    for e in &graph.edges {
        if e.cost_ms[sim::Mode::Car.index()].is_none() {
            continue;
        }
        incident[e.from] = true;
        incident[e.to] = true;
        let a = endpoint_root(&mut parent, e.from);
        let b = endpoint_root(&mut parent, e.to);
        parent[a] = b;
    }
    let mut sizes = BTreeMap::<usize, usize>::new();
    for (i, yes) in incident.iter().enumerate() {
        if *yes {
            *sizes.entry(endpoint_root(&mut parent, i)).or_default() += 1;
        }
    }
    (sizes.len(), sizes.values().copied().max().unwrap_or(0))
}
pub(crate) fn check(input: Input, candidate_largest: bool) -> Result<serde_json::Value, String> {
    let t = std::time::Instant::now();
    let mut config = Config::default();
    if candidate_largest {
        config.target = u64::MAX;
    }
    let study = run_study(input, config)?;
    let solve_ms = t.elapsed().as_millis();
    let replay_t = std::time::Instant::now();
    let mut engine = sim::Engine::new(study.baseline.clone())?;
    let replay = engine.compare(&study.a, &study.b)?;
    if replay != study.comparison {
        return Err("Нарушена воспроизводимость".into());
    }
    let b = &study.baseline;
    let (car_components, largest_car_component) = car_component_summary(&b.graph);
    let report = &study.comparison;
    Ok(
        serde_json::json!({"version":sim::VERSION,"nodes":b.graph.nodes.len(),"directed_edges":b.graph.edges.len(),"mode_edges":sim::Mode::ALL.map(|m|b.graph.edges.iter().filter(|e|e.cost_ms[m.index()].is_some()).count()),"origins":b.origins.len(),"population":b.origins.iter().flat_map(|x|x.residents).sum::<u32>(),"services":b.services.len(),"baseline_fingerprint":study.a.baseline_fingerprint,"scenario_target":b.origins.iter().find(|x|x.place.id==study.settings.target).map(|o|&o.place.label),"baseline":report.baseline.iter().map(|r|&r.metrics).collect::<Vec<_>>(),"a":report.a.iter().map(|r|&r.metrics).collect::<Vec<_>>(),"b":report.b.iter().map(|r|&r.metrics).collect::<Vec<_>>(),"b_shuttle":report.b.iter().map(|r|&r.shuttles).collect::<Vec<_>>(),"budget_a":[report.a[0].capex_rub,report.a[0].opex_rub,report.a[0].balance_rub],"budget_b":[report.b[0].capex_rub,report.b[0].opex_rub,report.b[0].balance_rub],"cache_hits":study.cache_hits,"replay_exact":true,"source_unchanged":true,"source_layer_joins":study.layer_joins.len(),"car_components":car_components,"largest_car_component":largest_car_component,"source_layer_join_ways":study.layer_joins,"solve_ms":solve_ms,"replay_ms":replay_t.elapsed().as_millis(),"elapsed_ms":t.elapsed().as_millis()}),
    )
}
// Public QA fixture: synthetic geometry generated from a grid, never the private district file.
fn fixture_input() -> Input {
    use planning::districts::{Feature, Kind};
    let mut places = vec![];
    let mut streets = vec![];
    let records = census();
    let mut previous = None;
    for (i, row) in records.iter().enumerate() {
        let pos = Vec2::new((i % 10) as f32 * 300., (i / 10) as f32 * 300.);
        let id = 10_000 + i as u64;
        let name = match row.osm {
            1028723760 => "Николаевка",
            1305073550 => "Канадей",
            2425883659 => "Большой Чирклей",
            2425883657 => "Барановка",
            1873618414 => "Славкино",
            _ => "QA settlement",
        };
        let mut f = Feature::new(Kind::SettlementPoint, vec![pos], name.into());
        f.id = id;
        f.source = Some(ObjectSource {
            provider: "QA synthetic geometry / public row ID".into(),
            reference: format!("https://www.openstreetmap.org/node/{}", row.osm),
            attributes: BTreeMap::from([("osm_id".into(), row.osm.to_string())]),
            height_basis: String::new(),
        });
        places.push(f);
        if let Some(a) = previous {
            streets.push(Street {
                id: 20_000 + i as u64,
                source: None,
                points: vec![a, pos],
                profile: Profile {
                    speed_limit_kph: Some(50),
                    ..default()
                },
                name: "QA synthetic road".into(),
                layer: 0,
            });
        }
        previous = Some(pos);
    }
    Input {
        streets,
        decks: vec![],
        turns: vec![],
        places,
        district: true,
    }
}
pub(crate) fn traffic_frames(
    plan: &Planning,
    streets: &StreetEditor,
    out: &Path,
) -> Result<serde_json::Value, String> {
    traffic::capture_frames(plan, streets, out)
}
pub(crate) fn traffic_check(input: Input) -> Result<serde_json::Value, String> {
    traffic::check(input)
}
pub(crate) fn economy_frame(plan:&Planning,streets:&StreetEditor)->Result<image::RgbImage,String>{economy::frame(plan,streets)}
pub(crate) fn governance_check(input:Input,phases:sim::phases::Book,with_traffic:bool)->Result<serde_json::Value,String>{governance::check(input,phases,with_traffic)}
pub(crate) fn governance_fixture_check()->Result<serde_json::Value,String>{governance::check(fixture_input(),sim::phases::Book::default(),true)}
pub(crate) fn governance_frame(plan:&Planning,streets:&StreetEditor)->Result<image::RgbImage,String>{governance::frame(plan,streets)}
pub(crate) fn economy_check(input:Input)->Result<serde_json::Value,String>{economy::check(input)}
pub(crate) fn economy_fixture_check()->Result<serde_json::Value,String>{economy::check(fixture_input())}
pub(crate) fn traffic_fixture_check() -> Result<serde_json::Value, String> {
    let mut r = traffic::check(fixture_input())?;
    r["fixture"] = serde_json::json!("synthetic_grid_not_actual_geography");
    Ok(r)
}
pub(crate) fn residents_check(input: Input) -> Result<serde_json::Value, String> {
    residents::check(input)
}
pub(crate) fn residents_fixture_check() -> Result<serde_json::Value, String> {
    let mut r = residents::check(fixture_input())?;
    r["fixture"] = serde_json::json!("synthetic_grid_not_actual_geography");
    Ok(r)
}
pub(crate) fn fixture_check() -> Result<serde_json::Value, String> {
    let mut r = check(fixture_input(), false)?;
    r["alternate_target"] = check(fixture_input(), true)?;
    r["fixture"] = serde_json::json!("synthetic_grid_not_actual_geography");
    Ok(r)
}
pub(crate) fn seed_smoke(plan: &mut Planning, streets: &mut StreetEditor) {
    let f = fixture_input();
    streets.replace(f.streets);
    plan.districts = f.places;
    plan.boundary = vec![
        Vec2::new(-200., -200.),
        Vec2::new(3000., -200.),
        Vec2::new(3000., 1800.),
        Vec2::new(-200., 1800.),
    ];
    plan.boundary_source = Some(ObjectSource {
        provider: "QA synthetic grid — not real geometry".into(),
        reference: "simulation UI test fixture".into(),
        attributes: BTreeMap::from([
            ("osm_id".into(), "1760236".into()),
            ("oktmo_old".into(), "73625000".into()),
        ]),
        height_basis: String::new(),
    });
    plan.dirty = true;
}
pub(crate) fn mark_smoke_ready(){SMOKE_READY.store(true,std::sync::atomic::Ordering::Release);}
static SMOKE_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[derive(Resource)]
pub(crate) struct SmokeCapture {
    pub path: String,
    sent: Option<f32>,
    rx: Option<Mutex<mpsc::Receiver<String>>>,
}
impl SmokeCapture {
    pub(crate) fn new(path: String) -> Self {
        Self {
            path,
            sent: None,
            rx: None,
        }
    }
}
pub(crate) fn screenshot_smoke(
    mut commands: Commands,
    time: Res<Time>,
    mut state: Option<ResMut<SmokeCapture>>,
    mut exit: EventWriter<AppExit>,
) {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let Some(ref mut s) = state else { return };
    let now = time.elapsed_secs();
    if let Some(t) = s.sent {
        let result = s.rx.as_ref().and_then(|r| match r.lock().ok()?.try_recv() {
            Ok(v) => Some(Ok(v)),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("Egui capture worker disconnected")),
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some(result) = result {
            let saved=result.map_err(str::to_owned).and_then(|v|STANDARD.decode(v).map_err(|e|e.to_string())).and_then(|b|image::load_from_memory(&b).map_err(|e|e.to_string())).and_then(|img|{
                let rgb=img.to_rgb8();let dark=rgb.pixels().filter(|p|p.0.iter().all(|&x|x<120)).count();let chromatic=rgb.pixels().filter(|p|p.0.iter().max().unwrap()-p.0.iter().min().unwrap()>30).count();
                if rgb.width()<640||rgb.height()<480||dark<1000||chromatic<100{return Err(format!("Empty/incorrect Egui frame: {}x{}, dark {dark}, chromatic {chromatic}",rgb.width(),rgb.height()))}if traffic_private(){let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&s.path).map_err(|e|e.to_string())?;image::DynamicImage::ImageRgb8(rgb.clone()).write_to(&mut f,image::ImageFormat::Png).map_err(|e|e.to_string())?;}else{rgb.save(&s.path).map_err(|e|e.to_string())?;}println!("Simulation workspace native Egui frame: {}x{}, dark={dark}, chromatic={chromatic}",rgb.width(),rgb.height());Ok(())
            });
            match saved {
                Ok(()) => {
                    exit.send(AppExit::Success);
                }
                Err(e) => {
                    eprintln!("{e}");
                    exit.send(AppExit::error());
                }
            }
            return;
        }
        if now - t > 60. {
            eprintln!("Simulation Egui capture timeout");
            exit.send(AppExit::error());
        }
        return;
    }
    if now > if traffic_private() { 600. } else { 120. } {
        eprintln!("Simulation workspace did not complete");
        exit.send(AppExit::error());
        return;
    }
    if now > 3. && SMOKE_READY.load(std::sync::atomic::Ordering::Acquire) {
        // Bevy's Window screenshot occurs BEFORE the Egui pass. Reuse the production
        // map-frame compositor to capture actual live UI meshes and glyphs instead.
        let (tx, rx) = mpsc::channel();
        if !traffic_private() {
            let _ = std::fs::remove_file(&s.path);
        }
        commands.spawn(crate::views::MapCapture::new(tx));
        s.sent = Some(now);
        s.rx = Some(Mutex::new(rx));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn road(id: u64, a: Vec2, b: Vec2, layer: i32, profile: Profile) -> Street {
        Street {
            id,
            source: None,
            points: vec![a, b],
            profile,
            name: "fixture".into(),
            layer,
        }
    }
    #[test]
    fn graph_adapter_keeps_modes_grade_and_stable_arc_ids() {
        let car = Profile {
            speed_limit_kph: Some(50),
            direction: Direction::Forward,
            ..default()
        };
        let foot = object_source::nonmotor_profile(false, 2.);
        let rail = Profile {
            lanes: 0,
            sidewalk: 0.,
            rail: 2,
            ..default()
        };
        let mut platform = road(
            4,
            Vec2::new(0., -500.),
            Vec2::new(1000., -500.),
            0,
            rail.clone(),
        );
        platform.source = Some(ObjectSource {
            attributes: BTreeMap::from([("railway".into(), "platform".into())]),
            ..default()
        });
        let input = Input {
            streets: vec![
                road(1, Vec2::ZERO, 1000. * Vec2::X, 0, car),
                road(2, Vec2::new(1000., 0.), Vec2::new(1000., 500.), 0, foot),
                road(3, Vec2::new(500., -100.), Vec2::new(500., 100.), 1, rail),
                platform,
            ],
            decks: vec![],
            turns: vec![],
            places: vec![],
            district: false,
        };
        let g = graph(&input).unwrap();
        let at = |x: i64, y: i64, layer: i32| {
            g.nodes
                .iter()
                .position(|n| n.x_mm == x && n.y_mm == y && n.layer == layer)
                .unwrap()
        };
        let a = at(0, 0, 0);
        let b = at(1_000_000, 0, 0);
        let f = at(1_000_000, 500_000, 0);
        let r = at(500_000, -100_000, 1);
        assert_eq!(
            sim::route_ms(&g, a, b, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            Some(72_000)
        );
        assert_eq!(
            sim::route_ms(&g, b, a, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        assert_eq!(
            sim::route_ms(&g, a, f, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        assert!(sim::route_ms(&g, b, a, sim::Mode::Walk, &BTreeSet::new())
            .unwrap()
            .is_some());
        assert!(sim::route_ms(&g, a, f, sim::Mode::Walk, &BTreeSet::new())
            .unwrap()
            .is_some());
        assert_eq!(
            sim::route_ms(&g, r, b, sim::Mode::Rail, &BTreeSet::new()).unwrap(),
            None
        );
        assert!(g.edges.iter().all(|e| e.corridor != 4));
        let mut reordered = input.clone();
        reordered.streets.reverse();
        assert_eq!(g, graph(&reordered).unwrap());
    }
    #[test]
    fn public_fixture_controls_and_native_study_save_reopen() {
        let input = fixture_input();
        let s = run_study(input.clone(), Config::default()).unwrap();
        assert_eq!(s.baseline.origins.len(), 59);
        assert_eq!(
            s.baseline
                .origins
                .iter()
                .flat_map(|x| x.residents)
                .sum::<u32>(),
            20875
        );
        assert_eq!(s.baseline.services.len(), 24);
        assert_eq!(s.comparison.a[0].balance_rub, 0);
        assert_eq!(s.comparison.b[0].balance_rub, 0);
        let path = std::env::temp_dir().join(format!("urbanthat-sim-test-{}.json", new_id()));
        save_study(&path, &s).unwrap();
        assert!(save_study(&path, &s).is_err());
        let reopened = load_study(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(reopened.comparison, s.comparison);
        assert_eq!(reopened.baseline, s.baseline);
        let repeated = run_study(input.clone(), reopened.settings.clone()).unwrap();
        assert_eq!(s.comparison, repeated.comparison);
        let mut alt = s.settings;
        alt.swap_klin = true;
        let alt = run_study(input.clone(), alt).unwrap();
        assert_ne!(s.a.baseline_fingerprint, alt.a.baseline_fingerprint);
        assert_eq!(
            alt.baseline
                .origins
                .iter()
                .flat_map(|x| x.residents)
                .sum::<u32>(),
            20875
        );
    }
    #[test]
    fn alternate_preset_demonstrates_conditional_access_without_altering_baseline() {
        let input = fixture_input();
        let canonical = run_study(input.clone(), Config::default()).unwrap();
        let alternate = run_study(
            input,
            Config {
                target: u64::MAX,
                ..default()
            },
        )
        .unwrap();
        assert_eq!(canonical.baseline, alternate.baseline);
        assert_eq!(canonical.comparison.baseline, alternate.comparison.baseline);
        assert_ne!(canonical.settings.target, alternate.settings.target);
        assert!(
            alternate.comparison.a[0].metrics.served
                > alternate.comparison.baseline[0].metrics.served
        );
        assert_eq!(
            alternate.comparison.a[0].capex_rub + alternate.comparison.a[0].opex_rub,
            alternate.comparison.b[0].capex_rub + alternate.comparison.b[0].opex_rub
        );
    }
    #[test]
    fn osm_source_tagged_bridge_and_tunnel_only_join_exact_compatible_endpoints() {
        let source = |id: u64, structure: Option<&str>, highway: &str| {
            let mut tags = BTreeMap::from([
                ("osm_id".into(), id.to_string()),
                ("osm_type".into(), "way".into()),
                ("highway".into(), highway.into()),
            ]);
            if let Some(tag) = structure {
                tags.insert(tag.into(), "yes".into());
            }
            ObjectSource {
                provider: "OpenStreetMap".into(),
                reference: format!("https://www.openstreetmap.org/way/{id}"),
                attributes: tags,
                ..default()
            }
        };
        let make = |id: u64,
                    a: Vec2,
                    b: Vec2,
                    layer: i32,
                    structure: Option<&str>,
                    direction: Direction| {
            let mut s = road(
                id,
                a,
                b,
                layer,
                Profile {
                    direction,
                    speed_limit_kph: Some(50),
                    ..default()
                },
            );
            s.source = Some(source(id, structure, "tertiary"));
            s
        };
        let a = Vec2::ZERO;
        let p = Vec2::X * 100.;
        let q = Vec2::X * 200.;
        let b = Vec2::X * 300.;
        let crossing = make(
            14,
            Vec2::new(150., -100.),
            Vec2::new(150., 100.),
            0,
            None,
            Direction::Both,
        );
        let mut untagged = make(15, b, b + Vec2::Y * 100., 1, None, Direction::Both);
        let mut unsourced = road(16, a, a + Vec2::Y * 100., -1, Profile::default());
        unsourced.source = None;
        let mut input = Input {
            streets: vec![
                make(11, a, p, 0, None, Direction::Both),
                make(12, p, q, 1, Some("bridge"), Direction::Forward),
                make(13, q, b, 0, None, Direction::Both),
                crossing,
                untagged.clone(),
                unsourced,
            ],
            decks: vec![],
            turns: vec![],
            places: vec![],
            district: false,
        };
        let (g, joins) = graph_with_joins(&input).unwrap();
        assert_eq!(joins.len(), 2);
        let at = |x: i64, y: i64, l: i32| {
            g.nodes
                .iter()
                .position(|n| n.x_mm == x && n.y_mm == y && n.layer == l)
                .unwrap()
        };
        let u = at(0, 0, 0);
        let v = at(300_000, 0, 0);
        let cross = at(150_000, -100_000, 0);
        let bogus = at(300_000, 100_000, 1);
        assert_eq!(
            sim::route_ms(&g, u, v, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            Some(21600)
        );
        assert_eq!(
            sim::route_ms(&g, v, u, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        assert!(sim::route_ms(&g, v, u, sim::Mode::Walk, &BTreeSet::new())
            .unwrap()
            .is_some());
        assert_eq!(
            sim::route_ms(&g, u, cross, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        assert_eq!(
            sim::route_ms(&g, u, bogus, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        let from = ApproachKey {
            street: 11,
            reversed: true,
        };
        let to = ApproachKey {
            street: 12,
            reversed: false,
        };
        input.turns.push((
            p,
            JunctionEdit {
                id: 1,
                anchor: p,
                approaches: vec![from, to],
                no_crosswalk: default(),
                corners: vec![],
                prohibited: BTreeSet::from([(from, to)]),
                refuges: default(),
                turn_lanes: default(),
            },
        ));
        let banned = graph(&input).unwrap();
        assert_eq!(
            sim::route_ms(&banned, u, v, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        input.turns.clear();
        input.streets[1].layer = -1;
        input.streets[1].source = Some(source(12, Some("tunnel"), "tertiary"));
        assert_eq!(graph_with_joins(&input).unwrap().1.len(), 2);
        // Remove source evidence from the adjoining ground endpoint. An exact coordinate
        // alone (or an untagged elevated road) does not establish a connection.
        input.streets[0].source = None;
        let (g, joins) = graph_with_joins(&input).unwrap();
        assert_eq!(joins.len(), 1);
        let u = g
            .nodes
            .iter()
            .position(|n| n.x_mm == 0 && n.y_mm == 0 && n.layer == 0)
            .unwrap();
        let v = g
            .nodes
            .iter()
            .position(|n| n.x_mm == 300_000 && n.y_mm == 0 && n.layer == 0)
            .unwrap();
        assert_eq!(
            sim::route_ms(&g, u, v, sim::Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
        // Untagged elevated source needs no invented transition even at a sourced endpoint.
        untagged.source = Some(source(15, Some("bridge"), "tertiary"));
        untagged.points[0] += Vec2::new(0.001, 0.);
        input.streets[4] = untagged;
        assert_eq!(graph_with_joins(&input).unwrap().1.len(), 1);
        let mut rail = make(
            17,
            q,
            q + Vec2::Y * 100.,
            1,
            Some("bridge"),
            Direction::Both,
        );
        rail.profile = Profile {
            lanes: 0,
            sidewalk: 0.,
            rail: 2,
            ..default()
        };
        let o = rail.source.as_mut().unwrap();
        o.attributes.remove("highway");
        o.attributes.insert("railway".into(), "rail".into());
        input.streets.push(rail);
        assert_eq!(graph_with_joins(&input).unwrap().1.len(), 1);
    }
}


pub(crate) fn calibration_check(input:Input,traffic:bool)->Result<serde_json::Value,String>{calibration::check(input,traffic)}
pub(crate) fn calibration_fixture_check()->Result<serde_json::Value,String>{calibration::check(fixture_input(),true)}
pub(crate) fn calibration_frame(plan:&Planning,streets:&StreetEditor)->Result<image::RgbImage,String>{calibration::frame(plan,streets)}
pub(crate) fn serve_simulation_mcp(path:Option<&Path>)->Result<(),String>{s7_mcp::serve(path)}
