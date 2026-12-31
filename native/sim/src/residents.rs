//! S3: synthetic, settlement-level person-days. No household addresses, traffic dynamics,
//! fitted behaviour, public-transport timetables, or real individual records.
use super::*;
pub const VERSION: &str = "s3/1";
const DAY_MIN: u32 = 1440;
const MS_MIN: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Purpose {
    Home,
    Work,
    Education,
    Service,
    Other,
}
impl Purpose {
    pub const ALL: [Self; 5] = [
        Self::Home,
        Self::Work,
        Self::Education,
        Self::Service,
        Self::Other,
    ];
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Age {
    Child,
    YoungAdult,
    Adult,
    Older,
}
impl Age {
    pub const ALL: [Self; 4] = [Self::Child, Self::YoungAdult, Self::Adult, Self::Older];
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Role {
    Employed,
    Student,
    Other,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}
impl Day {
    pub fn weekend(self) -> bool {
        matches!(self, Self::Saturday | Self::Sunday)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destination {
    pub place: Place,
    pub purpose: Purpose,
    pub daily_capacity: u32,
    pub capacity_basis: Provenance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub seed: u64,
    pub day: Day,
    /// Relative age-band weights, allocated by largest remainder over exact population.
    pub age_weights: [u32; 4],
    /// Targets per 1000 total residents, not per eligible age category.
    pub employed_per_1000: u32,
    pub student_per_1000: u32,
    /// Relative frequencies for household sizes 1,2,3,4,5; target not exact observed counts.
    pub household_weights: [u32; 5],
    pub service_per_1000: u32,
    pub other_per_1000: u32,
    pub max_walk_minutes: u32,
    pub max_trip_minutes: u32,
    pub provenance: Vec<Provenance>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            seed: 42, day: Day::Wednesday, age_weights: [180,140,480,200],
            employed_per_1000: 450, student_per_1000: 95,
            household_weights: [300,350,200,100,50], service_per_1000: 4,
            other_per_1000: 250, max_walk_minutes: 30, max_trip_minutes: 120,
            provenance: vec![Provenance {source:"S3 scenario defaults".into(), vintage:"not an observed census or timetable".into(), basis:"Age shares, roles, occupancy, daily activity frequency and mode thresholds are hypothetical editable controls; household members are synthetic co-residents, not inferred kinship.".into(), conditional:true}],
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), String> {
        check(
            self.age_weights.iter().any(|&x| x > 0)
                && self.household_weights.iter().any(|&x| x > 0),
            "empty population weights",
        )?;
        check(
            self.age_weights
                .iter()
                .chain(&self.household_weights)
                .all(|&x| x <= 1_000_000_000),
            "invalid weight",
        )?;
        check(
            [
                self.employed_per_1000,
                self.student_per_1000,
                self.service_per_1000,
                self.other_per_1000,
            ]
            .iter()
            .all(|&x| x <= 1000)
                && self.employed_per_1000 + self.student_per_1000 <= 1000,
            "invalid role or activity shares",
        )?;
        check(
            (1..=180).contains(&self.max_walk_minutes)
                && (1..=180).contains(&self.max_trip_minutes),
            "invalid travel limit",
        )?;
        check(
            !self.provenance.is_empty()
                && self.provenance.len() <= 100
                && self.provenance.iter().all(Provenance::valid),
            "missing control provenance",
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Household {
    pub id: u32,
    pub home: u64,
    pub members: Vec<u32>,
    pub supervision_unresolved: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: u32,
    pub household: u32,
    pub home: u64,
    pub age: Age,
    pub role: Role,
    pub group: Group,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub person: u32,
    pub purpose: Purpose,
    pub place: u64,
    pub start_min: u32,
    pub end_min: u32,
}
/// A directed movement leg. Co-located settlement anchors have no physical movement;
/// they are represented here with mode=None, duration=0, same/identical anchors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trip {
    pub person: u32,
    pub from: u64,
    pub to: u64,
    pub purpose: Purpose,
    pub mode: Option<Mode>,
    pub departure_min: u32,
    pub arrival_min: u32,
    pub travel_ms: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UnservedReason {
    NoDestination,
    NoRoute,
    Capacity,
    TimeBudget,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unserved {
    pub person: u32,
    pub home: u64,
    pub purpose: Purpose,
    pub reason: UnservedReason,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub residents: u64,
    pub households: u64,
    pub requested: u64,
    pub assigned: u64,
    pub unserved: u64,
    pub no_destination: u64,
    pub no_route: u64,
    pub capacity: u64,
    pub time_budget: u64,
    pub trips: u64,
    pub colocated_legs: u64,
    pub travel_minutes: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OdDemand {
    pub from: u64,
    pub to: u64,
    pub hour: u32,
    pub purpose: Purpose,
    pub mode: Mode,
    pub trips: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceResult {
    pub id: u64,
    pub label: String,
    pub counts: Counts,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationResult {
    pub id: u64,
    pub purpose: Purpose,
    pub capacity: u32,
    pub used: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub version: String,
    pub baseline_fingerprint: String,
    pub input_fingerprint: String,
    pub config: Config,
    pub population_basis: Provenance,
    pub limitations: Vec<String>,
    pub totals: Counts,
    pub by_group: [Counts; 3],
    pub by_age: [Counts; 4],
    pub by_role: [Counts; 3],
    pub by_purpose: [Counts; 5],
    pub by_origin: Vec<PlaceResult>,
    pub by_mode: [u64; 4],
    pub departures_by_hour: [u64; 24],
    pub travel_histogram: [u64; 6],
    pub household_sizes: [u64; 5],
    pub age_counts: [u64; 4],
    pub role_counts: [u64; 3],
    pub people: Vec<Person>,
    pub households: Vec<Household>,
    pub activities: Vec<Activity>,
    pub trips: Vec<Trip>,
    pub unmet: Vec<Unserved>,
    pub od: Vec<OdDemand>,
    pub destination_usage: Vec<DestinationResult>,
    pub route_cache_pairs: usize,
    pub attempted_legs: u64,
    pub completed_legs: u64,
    pub cancelled_legs: u64,
    pub queued_or_in_path: u64,
    pub households_supervision_unresolved: u64,
}
/// Locked SplitMix64 iteration and modulo selection; portable and reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, (self.next() % ((i + 1) as u64)) as usize);
        }
    }
}
fn apportioned<const N: usize>(n: u32, weights: [u32; N]) -> [u32; N] {
    let sum = weights.iter().map(|&w| u64::from(w)).sum::<u64>();
    let mut out = weights.map(|w| (u64::from(n) * u64::from(w) / sum) as u32);
    let mut order: Vec<usize> = (0..N).collect();
    order.sort_by_key(|&i| (Reverse(u64::from(n) * u64::from(weights[i]) % sum), i));
    for &i in order.iter().take((n - out.iter().sum::<u32>()) as usize) {
        out[i] += 1
    }
    out
}
fn target(n: usize, per: u32) -> usize {
    ((n as u64 * u64::from(per) + 500) / 1000) as usize
}
fn population(origins: &[Origin], c: &Config) -> Result<(Vec<Person>, Vec<Household>), String> {
    let mut rng = Rng(c.seed);
    let total = origins
        .iter()
        .flat_map(|o| o.residents)
        .map(u64::from)
        .sum::<u64>();
    check(total <= 100_000, "S3 resident limit 100000")?;
    let mut people = Vec::with_capacity(total as usize);
    let mut households = vec![];
    for o in origins {
        for (i, &n) in o.residents.iter().enumerate() {
            for _ in 0..n {
                people.push(Person {
                    id: people.len() as u32 + 1,
                    household: 0,
                    home: o.place.id,
                    age: Age::Adult,
                    role: Role::Other,
                    group: [Group::CarAccess, Group::NoCar, Group::LimitedMobility][i],
                });
            }
        }
    }
    let counts = apportioned(total as u32, c.age_weights);
    let mut ages = Vec::with_capacity(people.len());
    for (i, n) in counts.into_iter().enumerate() {
        ages.extend(std::iter::repeat_n(Age::ALL[i], n as usize));
    }
    rng.shuffle(&mut ages);
    for (p, age) in people.iter_mut().zip(ages) {
        p.age = age;
    }
    // Form co-resident groups after assigning age. Give every household
    // an adult when possible. Merge compatible sampled sizes if adults are scarce;
    // mark unavoidable all-minor groups unresolved, never invent a guardian.
    let mut offset = 0;
    for o in origins {
        let n = o.residents.iter().sum::<u32>() as usize;
        let mut adults = (offset..offset + n)
            .filter(|&i| people[i].age != Age::Child)
            .collect::<Vec<_>>();
        let mut minors = (offset..offset + n)
            .filter(|&i| people[i].age == Age::Child)
            .collect::<Vec<_>>();
        rng.shuffle(&mut adults);
        rng.shuffle(&mut minors);
        let mut sizes = vec![];
        let mut left = n;
        let sum = c
            .household_weights
            .iter()
            .map(|&w| u64::from(w))
            .sum::<u64>();
        while left > 0 {
            let mut draw = rng.next() % sum;
            let mut size = 1;
            for (i, &w) in c.household_weights.iter().enumerate() {
                if draw < u64::from(w) {
                    size = i + 1;
                    break;
                }
                draw -= u64::from(w);
            }
            size = size.min(left);
            sizes.push(size);
            left -= size;
        }
        if sizes.len() > adults.len() {
            // Linear bounded merge pass, preserving the hard occupancy limit.
            sizes.sort_unstable();
            let mut merged = vec![];
            let mut need = sizes.len().saturating_sub(adults.len());
            let mut pending = 0;
            for size in sizes {
                if pending > 0 && pending + size <= 5 && need > 0 {
                    merged.push(pending + size);
                    pending = 0;
                    need -= 1;
                } else {
                    if pending > 0 {
                        merged.push(pending);
                    }
                    pending = size;
                }
            }
            if pending > 0 {
                merged.push(pending);
            }
            sizes = merged;
        }
        // First adult per household, then randomly assign remaining members.
        // Give larger groups priority for supervision if there is no feasible
        // way to supervise all groups at the settlement.
        sizes.sort_by_key(|&s| Reverse(s));
        let mut allocation = sizes
            .iter()
            .map(|_| Vec::new())
            .collect::<Vec<Vec<usize>>>();
        for row in &mut allocation {
            if let Some(i) = adults.pop() {
                row.push(i)
            }
        }
        adults.extend(minors);
        rng.shuffle(&mut adults);
        for (size, mut row) in sizes.into_iter().zip(allocation) {
            while row.len() < size {
                row.push(adults.pop().expect("household size conservation"));
            }
            let id = households.len() as u32 + 1;
            let supervision_unresolved = row.iter().all(|&i| people[i].age == Age::Child);
            let mut ids = row
                .into_iter()
                .map(|i| {
                    people[i].household = id;
                    people[i].id
                })
                .collect::<Vec<_>>();
            ids.sort_unstable();
            households.push(Household {
                id,
                home: o.place.id,
                members: ids,
                supervision_unresolved,
            });
        }
        offset += n;
    }
    // Prioritize student-age supply (children then young adults), then disjoint employed adults.
    let mut child = people
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p.age == Age::Child).then_some(i))
        .collect::<Vec<_>>();
    let mut young = people
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p.age == Age::YoungAdult).then_some(i))
        .collect::<Vec<_>>();
    rng.shuffle(&mut child);
    rng.shuffle(&mut young);
    child.extend(young);
    let students = target(people.len(), c.student_per_1000);
    check(
        students <= child.len(),
        "student target exceeds eligible synthetic ages",
    )?;
    for i in child.into_iter().take(students) {
        people[i].role = Role::Student;
    }
    let mut workers = people
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            (matches!(p.age, Age::YoungAdult | Age::Adult) && p.role == Role::Other).then_some(i)
        })
        .collect::<Vec<_>>();
    rng.shuffle(&mut workers);
    let employed = target(people.len(), c.employed_per_1000);
    check(
        employed <= workers.len(),
        "employment target exceeds eligible synthetic ages",
    )?;
    for i in workers.into_iter().take(employed) {
        people[i].role = Role::Employed;
    }
    Ok((people, households))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OptionRoute {
    dest: usize,
    mode: Option<Mode>,
    out: u64,
    back: u64,
    within_limits: bool,
}
/// Reverse every directed edge (same ID, costs, corridor) and reverse prohibited
/// turns. The reversed state graph has precisely the reversed paths and costs of
/// the original, including one-way streets and restrictions. Both endpoint
/// anchor sets/tie order remain unchanged because incident modes are symmetric.
fn reversed_graph(graph: &Graph) -> Graph {
    let mut reversed = graph.clone();
    for e in &mut reversed.edges {
        std::mem::swap(&mut e.from, &mut e.to);
    }
    reversed.motor_turn_bans = graph.motor_turn_bans.iter().map(|&(a, b)| (b, a)).collect();
    reversed
}
fn options(
    base: &Baseline,
    origins: &[Origin],
    ds: &[Destination],
    c: &Config,
    closed: &BTreeSet<u64>,
) -> Result<Vec<[Vec<OptionRoute>; 3]>, String> {
    options_impl(base, origins, ds, c, closed, true)
}
fn options_impl(
    base: &Baseline,
    origins: &[Origin],
    ds: &[Destination],
    c: &Config,
    closed: &BTreeSet<u64>,
    reverse_trees: bool,
) -> Result<Vec<[Vec<OptionRoute>; 3]>, String> {
    check(
        origins.len().saturating_mul(ds.len()) <= 100_000,
        "S3 origin/destination matrix limit 100000",
    )?;
    let max_m = base.assumptions.max_connector_m;
    let sens = SENSITIVITIES[0];
    let modes = [Mode::Walk, Mode::Car, Mode::Cycle];
    let mut result = (0..origins.len())
        .map(|_| std::array::from_fn(|_| Vec::new()))
        .collect::<Vec<[Vec<OptionRoute>; 3]>>();
    // Keep the route-option filter common to both optimized and reference sweeps.
    let add_pair =
        |result: &mut [Vec<OptionRoute>; 3], j: usize, mode: Mode, out: u64, back: u64| {
            if out == 0 && back == 0 {
                if mode == Mode::Walk {
                    for row in result {
                        row.push(OptionRoute {
                            dest: j,
                            mode: None,
                            out,
                            back,
                            within_limits: true,
                        });
                    }
                }
                return;
            }
            let trip_ok = out.max(back) <= u64::from(c.max_trip_minutes) * MS_MIN;
            let walk_ok = out.max(back) <= u64::from(c.max_walk_minutes) * MS_MIN;
            for (g, row) in result.iter_mut().enumerate() {
                let allowed = match mode {
                    Mode::Walk => true,
                    Mode::Car => g == 0,
                    Mode::Cycle => g != 2,
                    Mode::Rail => false,
                };
                if allowed {
                    row.push(OptionRoute {
                        dest: j,
                        mode: Some(mode),
                        out,
                        back,
                        within_limits: trip_ok
                            && (mode != Mode::Walk
                                || walk_ok && (g != 2 || out.max(back) <= 15 * MS_MIN)),
                    });
                }
            }
        };
    let mut router = Router::new(Arc::new(base.graph.clone()));
    if reverse_trees {
        let mut reverse = Router::new(Arc::new(reversed_graph(&base.graph)));
        // At most two direction trees per origin/mode; no tree per POI. Keeping
        // both routers separate also preserves the original bounded cache in each.
        for (i, o) in origins.iter().enumerate() {
            for mode in modes {
                for (j, d) in ds.iter().enumerate() {
                    let Some(out) = router.route(&o.place, &d.place, mode, closed, sens, max_m)
                    else {
                        continue;
                    };
                    let Some(back) = reverse.route(&o.place, &d.place, mode, closed, sens, max_m)
                    else {
                        continue;
                    };
                    add_pair(&mut result[i], j, mode, out, back);
                }
            }
        }
    } else {
        // Original rectangular forward/original-return sweeps retained as reference
        // for exact option/report regression tests.
        let mut outbound = vec![[None; 3]; origins.len() * ds.len()];
        for (i, o) in origins.iter().enumerate() {
            for (m, mode) in modes.into_iter().enumerate() {
                for (j, d) in ds.iter().enumerate() {
                    outbound[i * ds.len() + j][m] =
                        router.route(&o.place, &d.place, mode, closed, sens, max_m);
                }
            }
        }
        for (j, d) in ds.iter().enumerate() {
            for (m, mode) in modes.into_iter().enumerate() {
                for (i, o) in origins.iter().enumerate() {
                    let Some(out) = outbound[i * ds.len() + j][m] else {
                        continue;
                    };
                    let Some(back) = router.route(&d.place, &o.place, mode, closed, sens, max_m)
                    else {
                        continue;
                    };
                    add_pair(&mut result[i], j, mode, out, back);
                }
            }
        }
    }
    // Short walk preferred for a local tour; otherwise quicker round trip. Stable ties.
    for by_group in &mut result {
        for rs in by_group {
            rs.sort_by_key(|r| {
                (
                    !r.within_limits,
                    !matches!(r.mode, None | Some(Mode::Walk)),
                    r.out + r.back,
                    ds[r.dest].place.id,
                    r.mode,
                )
            });
        }
    }
    Ok(result)
}
fn group(g: Group) -> usize {
    match g {
        Group::CarAccess => 0,
        Group::NoCar => 1,
        Group::LimitedMobility => 2,
    }
}
fn role(r: Role) -> usize {
    match r {
        Role::Employed => 0,
        Role::Student => 1,
        Role::Other => 2,
    }
}
fn minute(ms: u64) -> u32 {
    ms.div_ceil(MS_MIN) as u32
}
fn inc_unserved(c: &mut Counts, r: UnservedReason) {
    c.unserved += 1;
    match r {
        UnservedReason::NoDestination => c.no_destination += 1,
        UnservedReason::NoRoute => c.no_route += 1,
        UnservedReason::Capacity => c.capacity += 1,
        UnservedReason::TimeBudget => c.time_budget += 1,
    }
}
fn add(c: &mut Counts, reason: Option<UnservedReason>, tour: Option<OptionRoute>) {
    c.requested += 1;
    if let Some(r) = reason {
        inc_unserved(c, r);
    }
    if let Some(r) = tour {
        c.assigned += 1;
        if r.mode.is_none() {
            c.colocated_legs += 2;
        } else {
            c.trips += 2;
        }
        c.travel_minutes += u64::from(minute(r.out) + minute(r.back));
    }
}
#[derive(Clone, Copy)]
struct Window {
    preferred: u32,
    duration: u32,
    latest_home: u32,
}
fn window(p: Purpose) -> Window {
    match p {
        Purpose::Work => Window {
            preferred: 9 * 60,
            duration: 480,
            latest_home: 19 * 60,
        },
        Purpose::Education => Window {
            preferred: 8 * 60 + 30,
            duration: 300,
            latest_home: 16 * 60,
        },
        Purpose::Service => Window {
            preferred: 17 * 60,
            duration: 30,
            latest_home: 20 * 60,
        },
        Purpose::Other => Window {
            preferred: 19 * 60,
            duration: 45,
            latest_home: 22 * 60 + 30,
        },
        Purpose::Home => unreachable!(),
    }
}
/// Deterministic independent person-day demand. All tours return home before next activity,
/// no traffic assignment, induced delay, fare, household vehicle contention or rail/shuttle schedules.
pub fn run(
    baseline: &Baseline,
    destinations: &[Destination],
    config: &Config,
    closed: &BTreeSet<u64>,
) -> Result<Report, String> {
    run_impl(baseline, destinations, config, closed, true)
}
fn run_impl(
    baseline: &Baseline,
    destinations: &[Destination],
    config: &Config,
    closed: &BTreeSet<u64>,
    reverse_trees: bool,
) -> Result<Report, String> {
    baseline.validate()?;
    config.validate()?;
    check(
        destinations.len() <= 2000 && baseline.origins.len() <= 1000,
        "S3 place count limit",
    )?;
    check(
        unique(destinations.iter().map(|d| (d.place.id, d.purpose))),
        "duplicate destination/purpose",
    )?;
    check(
        destinations.iter().all(|d| {
            d.place.id > 0
                && d.place.provenance.valid()
                && d.capacity_basis.valid()
                && d.purpose != Purpose::Home
                && d.daily_capacity <= 100_000
        }),
        "invalid destination",
    )?;
    let mut origins = baseline.origins.clone();
    origins.sort_by_key(|o| o.place.id);
    let mut ds = destinations.to_vec();
    ds.sort_by_key(|d| (d.place.id, d.purpose));
    // A physical place ID has one coordinate pair even if multiple purposes are available there.
    let mut coords = BTreeMap::new();
    for p in origins
        .iter()
        .map(|o| &o.place)
        .chain(ds.iter().map(|d| &d.place))
    {
        let xy = (p.x_mm, p.y_mm);
        check(
            coords.insert(p.id, xy).is_none_or(|prev| prev == xy),
            "inconsistent place coordinate",
        )?;
    }
    let available = baseline
        .graph
        .edges
        .iter()
        .map(|e| e.corridor)
        .collect::<BTreeSet<_>>();
    check(closed.is_subset(&available), "unknown closed corridor")?;
    let (people, households) = population(&origins, config)?;
    let routes = if reverse_trees {
        options(baseline, &origins, &ds, config, closed)?
    } else {
        options_impl(baseline, &origins, &ds, config, closed, false)?
    };
    let route_cache_pairs = routes.iter().flatten().map(Vec::len).sum();
    let n = people.len();
    let mut report=Report{
        version:VERSION.into(), baseline_fingerprint:super::fingerprint(baseline)?,
        input_fingerprint:super::fingerprint(&(VERSION,baseline,&ds,config,closed))?,
        config:config.clone(),population_basis:baseline.assumptions.population_basis.clone(),
        limitations:vec![
            "Synthetic residents and households at settlement anchors only, not actual persons, addresses, kinship or measured joint demographic attributes.".into(),
            "Role targets are exact rounded shares of total synthetic residents; student age priority, household size draws and membership are modelling assumptions; adults anchor households where feasible; unavoidable all-minor groups are flagged supervision unresolved; no inferred kinship or actual car ownership.".into(),
            "Weekday work/education and daily discretionary request rates are synthetic; all tours home-based with deterministic flexible start and fixed activity duration. No real opening hours, escort chains, linked household decisions or public transport timetable.".into(),
            "Nearest S1 modal anchor and geometric 4 km/h connector; walk preferred if feasible, then quickest eligible round trip. Car-access group means person passenger-equivalent travel, never driver or vehicle count; cycle option is hypothetical; limited-mobility group conservatively short walk only. Rail/shuttle excluded absent timetable/accessible boarding model.".into(),
            "Capacity is scenario visits/day, assigned in deterministic seeded priority order; no queue delay or S4 traffic. Co-located anchor legs are not counted as physical trips.".into(),
        ],
        totals:Counts::default(),by_group:std::array::from_fn(|_|Counts::default()),by_age:std::array::from_fn(|_|Counts::default()),
        by_role:std::array::from_fn(|_|Counts::default()),by_purpose:std::array::from_fn(|_|Counts::default()),
        by_origin:origins.iter().map(|o|PlaceResult{id:o.place.id,label:o.place.label.clone(),counts:Counts::default()}).collect(),
        by_mode:[0;4],departures_by_hour:[0;24],travel_histogram:[0;6],household_sizes:[0;5],age_counts:[0;4],role_counts:[0;3],
        people,households,activities:vec![],trips:vec![],unmet:vec![],od:vec![],
        destination_usage:ds.iter().map(|d|DestinationResult{id:d.place.id,purpose:d.purpose,capacity:d.daily_capacity,used:0}).collect(),route_cache_pairs,
        attempted_legs:0, completed_legs:0, cancelled_legs:0, queued_or_in_path:0, households_supervision_unresolved:0,
    };
    let index = origins
        .iter()
        .enumerate()
        .map(|(i, o)| (o.place.id, i))
        .collect::<BTreeMap<_, _>>();
    report.totals.residents = n as u64;
    report.totals.households = report.households.len() as u64;
    for h in &report.households {
        report.household_sizes[h.members.len() - 1] += 1;
        report.households_supervision_unresolved += u64::from(h.supervision_unresolved);
        report.by_origin[index[&h.home]].counts.households += 1;
    }
    for p in &report.people {
        let a = p.age as usize;
        let r = role(p.role);
        report.age_counts[a] += 1;
        report.role_counts[r] += 1;
        report.by_group[group(p.group)].residents += 1;
        report.by_age[a].residents += 1;
        report.by_role[r].residents += 1;
        report.by_origin[index[&p.home]].counts.residents += 1;
    }
    let mut rng = Rng(config.seed ^ 0xD1B54A32D192ED03);
    let mut order = (0..n).collect::<Vec<_>>();
    rng.shuffle(&mut order);
    let mut service = order.clone();
    rng.shuffle(&mut service);
    let requests_service = service
        .into_iter()
        .take(target(n, config.service_per_1000))
        .collect::<BTreeSet<_>>();
    let mut other = order.clone();
    rng.shuffle(&mut other);
    let requests_other = other
        .into_iter()
        .take(target(n, config.other_per_1000))
        .collect::<BTreeSet<_>>();
    let mut od = BTreeMap::<(u64, u64, u32, Purpose, Mode), u64>::new();
    for i in order {
        let p = &report.people[i];
        let home_index = index[&p.home];
        let g = group(p.group);
        let a = p.age as usize;
        let r = role(p.role);
        let mut desired = vec![];
        if !config.day.weekend() {
            match p.role {
                Role::Employed => desired.push(Purpose::Work),
                Role::Student => desired.push(Purpose::Education),
                Role::Other => {}
            }
        }
        if requests_service.contains(&i) {
            desired.push(Purpose::Service);
        }
        if requests_other.contains(&i) {
            desired.push(Purpose::Other);
        }
        let mut cursor = 0;
        for purpose in desired {
            let w = window(purpose);
            let candidates = routes[home_index][g]
                .iter()
                .copied()
                .filter(|ro| ds[ro.dest].purpose == purpose)
                .collect::<Vec<_>>();
            let mut chosen = None;
            let mut capacity_exists = false;
            let mut within_limits = false;
            for cand in &candidates {
                if !cand.within_limits {
                    continue;
                }
                within_limits = true;
                let usage = &report.destination_usage[cand.dest];
                if usage.used >= usage.capacity {
                    continue;
                }
                capacity_exists = true;
                let depart = (cursor + 1)
                    .max(6 * 60)
                    .max(w.preferred.saturating_sub(minute(cand.out)));
                let arrive = depart + minute(cand.out);
                let leave = arrive + w.duration;
                let back = leave + minute(cand.back);
                if back <= w.latest_home {
                    chosen = Some((*cand, depart, arrive, leave, back));
                    break;
                }
            }
            let mut reason = None;
            let mut tour = None;
            if let Some((cand, depart, arrive, leave, back)) = chosen {
                let dest = ds[cand.dest].place.id;
                if depart > cursor {
                    report.activities.push(Activity {
                        person: p.id,
                        purpose: Purpose::Home,
                        place: p.home,
                        start_min: cursor,
                        end_min: depart,
                    });
                }
                report.activities.push(Activity {
                    person: p.id,
                    purpose,
                    place: dest,
                    start_min: arrive,
                    end_min: leave,
                });
                let legs = [
                    Trip {
                        person: p.id,
                        from: p.home,
                        to: dest,
                        purpose,
                        mode: cand.mode,
                        departure_min: depart,
                        arrival_min: arrive,
                        travel_ms: cand.out,
                    },
                    Trip {
                        person: p.id,
                        from: dest,
                        to: p.home,
                        purpose: Purpose::Home,
                        mode: cand.mode,
                        departure_min: leave,
                        arrival_min: back,
                        travel_ms: cand.back,
                    },
                ];
                for leg in legs {
                    if let Some(mode) = leg.mode {
                        let hour = leg.departure_min / 60;
                        report.by_mode[mode.index()] += 1;
                        report.departures_by_hour[hour as usize] += 1;
                        let bucket = [5, 15, 30, 60, 120]
                            .into_iter()
                            .position(|x| minute(leg.travel_ms) <= x)
                            .unwrap_or(5);
                        report.travel_histogram[bucket] += 1;
                        *od.entry((leg.from, leg.to, hour, leg.purpose, mode))
                            .or_default() += 1;
                    }
                    report.trips.push(leg);
                }
                cursor = back;
                report.destination_usage[cand.dest].used += 1;
                tour = Some(cand);
            } else {
                let why = if !ds.iter().any(|d| d.purpose == purpose) {
                    UnservedReason::NoDestination
                } else if candidates.is_empty() {
                    UnservedReason::NoRoute
                } else if !within_limits {
                    UnservedReason::TimeBudget
                } else if !capacity_exists {
                    UnservedReason::Capacity
                } else {
                    UnservedReason::TimeBudget
                };
                reason = Some(why);
                report.unmet.push(Unserved {
                    person: p.id,
                    home: p.home,
                    purpose,
                    reason: why,
                });
            }
            for counts in [
                &mut report.totals,
                &mut report.by_group[g],
                &mut report.by_age[a],
                &mut report.by_role[r],
                &mut report.by_purpose[purpose as usize],
                &mut report.by_origin[home_index].counts,
            ] {
                add(counts, reason, tour);
            }
        }
        if cursor < DAY_MIN {
            report.activities.push(Activity {
                person: p.id,
                purpose: Purpose::Home,
                place: p.home,
                start_min: cursor,
                end_min: DAY_MIN,
            });
        }
    }
    report
        .activities
        .sort_by_key(|a| (a.person, a.start_min, a.end_min));
    report
        .trips
        .sort_by_key(|t| (t.person, t.departure_min, t.arrival_min, t.purpose));
    report.unmet.sort_by_key(|u| (u.person, u.purpose));
    report.od = od
        .into_iter()
        .map(|((from, to, hour, purpose, mode), trips)| OdDemand {
            from,
            to,
            hour,
            purpose,
            mode,
            trips,
        })
        .collect();
    report.attempted_legs = report.totals.requested * 2;
    report.completed_legs = report.totals.assigned * 2;
    report.cancelled_legs = report.totals.unserved * 2;
    report.validate()?;
    Ok(report)
}
impl Report {
    /// Structural checks for imported report JSON. Does not establish factual provenance
    /// or authenticity; replay with identical source inputs to verify the calculation.
    pub fn validate(&self) -> Result<(), String> {
        self.config.validate()?;
        check(
            self.version == VERSION
                && self.population_basis.valid()
                && self.people.len() <= 100_000
                && self.households.len() <= self.people.len()
                && self.trips.len() <= self.people.len() * 6
                && self.activities.len() <= self.people.len() * 7
                && self.unmet.len() <= self.people.len() * 3,
            "invalid S3 report schema/size",
        )?;
        let n = self.people.len();
        check(
            self.people.iter().enumerate().all(|(i, p)| {
                p.id as usize == i + 1
                    && p.household > 0
                    && p.household as usize <= self.households.len()
                    && p.home > 0
            }),
            "invalid resident identity",
        )?;
        let mut seen = vec![false; n];
        let mut household_sizes = [0u64; 5];
        let mut supervision = 0u64;
        for (i, h) in self.households.iter().enumerate() {
            check(
                h.id as usize == i + 1 && (1..=5).contains(&h.members.len()),
                "invalid household",
            )?;
            household_sizes[h.members.len() - 1] += 1;
            let mut all_minor = true;
            for &id in &h.members {
                check(
                    id > 0 && id as usize <= n && !seen[id as usize - 1],
                    "duplicate or invalid membership",
                )?;
                let p = &self.people[id as usize - 1];
                check(
                    p.household == h.id && p.home == h.home,
                    "inconsistent household",
                )?;
                seen[id as usize - 1] = true;
                all_minor &= p.age == Age::Child;
            }
            check(
                h.supervision_unresolved == all_minor,
                "invalid supervision status",
            )?;
            supervision += u64::from(all_minor);
        }
        check(
            household_sizes == self.household_sizes
                && supervision == self.households_supervision_unresolved,
            "household distribution mismatch",
        )?;
        check(seen.iter().all(|&v| v), "resident lacks household")?;
        let mut intervals = vec![Vec::<(u32, u32, u64, u64)>::new(); n];
        let mut assigned = 0;
        let mut usage = BTreeMap::<(u64, Purpose), u32>::new();
        let mut visits = BTreeMap::<(u32, Purpose), &Activity>::new();
        for a in &self.activities {
            check(
                a.person > 0
                    && a.person as usize <= n
                    && a.start_min < a.end_min
                    && a.end_min <= DAY_MIN
                    && a.place > 0,
                "invalid activity interval",
            )?;
            if a.purpose == Purpose::Home {
                check(
                    a.place == self.people[a.person as usize - 1].home,
                    "home activity at wrong place",
                )?
            } else {
                assigned += 1;
                check(
                    visits.insert((a.person, a.purpose), a).is_none(),
                    "duplicate daily activity",
                )?;
                *usage.entry((a.place, a.purpose)).or_default() += 1;
                check(
                    a.end_min - a.start_min == window(a.purpose).duration,
                    "invalid activity duration",
                )?;
            }
            intervals[a.person as usize - 1].push((a.start_min, a.end_min, a.place, a.place));
        }
        let mut mode = [0; 4];
        let mut hours = [0; 24];
        let mut histogram = [0; 6];
        let mut colocated = 0;
        let mut travel = 0;
        let mut od = BTreeMap::<(u64, u64, u32, Purpose, Mode), u64>::new();
        let mut legs = BTreeMap::<(u32, u32, u32), &Trip>::new();
        for t in &self.trips {
            check(
                t.person > 0
                    && t.person as usize <= n
                    && t.from > 0
                    && t.to > 0
                    && t.departure_min <= t.arrival_min
                    && t.arrival_min < DAY_MIN
                    && t.travel_ms <= u64::from(DAY_MIN) * MS_MIN
                    && t.arrival_min - t.departure_min == minute(t.travel_ms),
                "invalid movement",
            )?;
            check(
                legs.insert((t.person, t.departure_min, t.arrival_min), t)
                    .is_none(),
                "duplicate trip time",
            )?;
            let p = &self.people[t.person as usize - 1];
            check(
                if t.purpose == Purpose::Home {
                    t.to == p.home
                } else {
                    t.from == p.home
                },
                "movement is not a home-based tour",
            )?;
            travel += u64::from(t.arrival_min - t.departure_min);
            if let Some(m) = t.mode {
                check(
                    t.travel_ms > 0 && m != Mode::Rail,
                    "invalid physical movement",
                )?;
                mode[m.index()] += 1;
                hours[(t.departure_min / 60) as usize] += 1;
                let bucket = [5, 15, 30, 60, 120]
                    .into_iter()
                    .position(|x| minute(t.travel_ms) <= x)
                    .unwrap_or(5);
                histogram[bucket] += 1;
                *od.entry((t.from, t.to, t.departure_min / 60, t.purpose, m))
                    .or_default() += 1;
            } else {
                check(t.travel_ms == 0, "colocated leg has travel time")?;
                colocated += 1;
            }
            intervals[t.person as usize - 1].push((t.departure_min, t.arrival_min, t.from, t.to));
        }
        check(
            unique(self.destination_usage.iter().map(|d| (d.id, d.purpose)))
                && self.destination_usage.iter().all(|d| {
                    d.used == usage.remove(&(d.id, d.purpose)).unwrap_or(0) && d.used <= d.capacity
                })
                && usage.is_empty(),
            "destination usage mismatch",
        )?;
        // Validate visits correspond to exactly one outbound and return leg of same mode.
        let mut outbound = BTreeMap::<(u32, u32), &Trip>::new();
        let mut returns = BTreeMap::<(u32, u32), &Trip>::new();
        for t in &self.trips {
            if t.purpose == Purpose::Home {
                check(
                    returns.insert((t.person, t.departure_min), t).is_none(),
                    "duplicate return leg",
                )?;
            } else {
                check(
                    outbound.insert((t.person, t.arrival_min), t).is_none(),
                    "duplicate outbound leg",
                )?;
            }
        }
        let mut age_counts = [0u64; 4];
        let mut role_counts = [0u64; 3];
        let mut totals = Counts::default();
        totals.residents = n as u64;
        totals.households = self.households.len() as u64;
        let mut by_group = std::array::from_fn::<_, 3, _>(|_| Counts::default());
        let mut by_age = std::array::from_fn::<_, 4, _>(|_| Counts::default());
        let mut by_role = std::array::from_fn::<_, 3, _>(|_| Counts::default());
        let mut by_purpose = std::array::from_fn::<_, 5, _>(|_| Counts::default());
        let mut by_origin = BTreeMap::<u64, Counts>::new();
        for h in &self.households {
            by_origin.entry(h.home).or_default().households += 1;
        }
        for p in &self.people {
            age_counts[p.age as usize] += 1;
            role_counts[role(p.role)] += 1;
            check(
                p.role != Role::Employed || matches!(p.age, Age::YoungAdult | Age::Adult),
                "invalid synthetic worker age",
            )?;
            check(
                p.role != Role::Student || matches!(p.age, Age::Child | Age::YoungAdult),
                "invalid synthetic student age",
            )?;
            by_age[p.age as usize].residents += 1;
            by_role[role(p.role)].residents += 1;
            by_group[group(p.group)].residents += 1;
            by_origin.entry(p.home).or_default().residents += 1;
        }
        check(
            age_counts == self.age_counts
                && role_counts == self.role_counts
                && age_counts == apportioned(n as u32, self.config.age_weights).map(u64::from)
                && role_counts[0] == target(n, self.config.employed_per_1000) as u64
                && role_counts[1] == target(n, self.config.student_per_1000) as u64,
            "synthetic target mismatch",
        )?;
        let mut requested = BTreeSet::<(u32, Purpose)>::new();
        for (&(person, purpose), a) in &visits {
            let p = &self.people[person as usize - 1];
            let out = outbound
                .remove(&(person, a.start_min))
                .ok_or("missing outbound movement")?;
            let back = returns
                .remove(&(person, a.end_min))
                .ok_or("missing return movement")?;
            check(
                out.purpose == purpose
                    && out.to == a.place
                    && back.from == a.place
                    && out.mode == back.mode
                    && back.arrival_min <= window(purpose).latest_home,
                "invalid tour or mode continuity",
            )?;
            check(
                out.mode != Some(Mode::Car) || p.group == Group::CarAccess,
                "mode eligibility violation",
            )?;
            check(
                out.mode != Some(Mode::Cycle) || p.group != Group::LimitedMobility,
                "mode eligibility violation",
            )?;
            let route = OptionRoute {
                dest: 0,
                mode: out.mode,
                out: out.travel_ms,
                back: back.travel_ms,
                within_limits: true,
            };
            let limit = u64::from(self.config.max_trip_minutes) * MS_MIN;
            check(route.out.max(route.back) <= limit, "trip limit exceeded")?;
            if out.mode == Some(Mode::Walk) {
                check(
                    route.out.max(route.back) <= u64::from(self.config.max_walk_minutes) * MS_MIN
                        && (p.group != Group::LimitedMobility
                            || route.out.max(route.back) <= 15 * MS_MIN),
                    "walk limit exceeded",
                )?;
            }
            requested.insert((person, purpose));
            for c in [
                &mut totals,
                &mut by_group[group(p.group)],
                &mut by_age[p.age as usize],
                &mut by_role[role(p.role)],
                &mut by_purpose[purpose as usize],
                by_origin.get_mut(&p.home).unwrap(),
            ] {
                add(c, None, Some(route));
            }
        }
        check(
            outbound.is_empty() && returns.is_empty(),
            "unattached movement",
        )?;
        for u in &self.unmet {
            check(
                u.person > 0 && u.person as usize <= n && u.purpose != Purpose::Home,
                "invalid unmet identity",
            )?;
            let p = &self.people[u.person as usize - 1];
            check(
                u.home == p.home && requested.insert((u.person, u.purpose)),
                "duplicate or contradictory demand",
            )?;
            for c in [
                &mut totals,
                &mut by_group[group(p.group)],
                &mut by_age[p.age as usize],
                &mut by_role[role(p.role)],
                &mut by_purpose[u.purpose as usize],
                by_origin.get_mut(&p.home).unwrap(),
            ] {
                add(c, Some(u.reason), None);
            }
        }
        for p in &self.people {
            check(
                requested.contains(&(p.id, Purpose::Work))
                    == (!self.config.day.weekend() && p.role == Role::Employed)
                    && requested.contains(&(p.id, Purpose::Education))
                        == (!self.config.day.weekend() && p.role == Role::Student),
                "role demand mismatch",
            )?;
        }
        check(
            by_purpose[Purpose::Service as usize].requested
                == target(n, self.config.service_per_1000) as u64
                && by_purpose[Purpose::Other as usize].requested
                    == target(n, self.config.other_per_1000) as u64,
            "discretionary demand target mismatch",
        )?;
        check(
            totals == self.totals
                && by_group == self.by_group
                && by_age == self.by_age
                && by_role == self.by_role
                && by_purpose == self.by_purpose,
            "report count mismatch",
        )?;
        check(
            unique(self.by_origin.iter().map(|o| o.id))
                && self
                    .by_origin
                    .iter()
                    .all(|o| o.counts == by_origin.remove(&o.id).unwrap_or_default())
                && by_origin.is_empty(),
            "origin metrics mismatch",
        )?;
        check(
            self.attempted_legs == totals.requested * 2
                && self.completed_legs == totals.assigned * 2
                && self.cancelled_legs == totals.unserved * 2
                && self.queued_or_in_path == 0
                && self.attempted_legs == self.completed_legs + self.cancelled_legs,
            "attempted movement conservation failed",
        )?;
        for (i, segments) in intervals.iter_mut().enumerate() {
            // Zero-time transfers must occur before a positive interval beginning at the same time.
            segments.sort_by_key(|x| (x.0, x.1));
            let p = &self.people[i];
            let mut current = p.home;
            let mut minute = 0;
            for &(start, end, from, to) in segments.iter() {
                check(
                    start == minute && from == current,
                    "person-day gap, overlap or discontinuous trip chain",
                )?;
                current = to;
                minute = end;
            }
            check(
                minute == DAY_MIN && current == p.home,
                "person-day does not return home",
            )?;
        }
        check(
            unique(self.unmet.iter().map(|u| (u.person, u.purpose)))
                && self.unmet.iter().all(|u| {
                    u.person > 0
                        && u.person as usize <= n
                        && u.home == self.people[u.person as usize - 1].home
                        && u.purpose != Purpose::Home
                }),
            "invalid unmet demand",
        )?;
        check(
            self.totals.residents == n as u64
                && self.totals.households == self.households.len() as u64
                && self.totals.assigned == assigned
                && self.totals.unserved == self.unmet.len() as u64
                && self.totals.requested == assigned + self.totals.unserved
                && self.totals.trips == mode.iter().sum::<u64>()
                && self.totals.colocated_legs == colocated
                && self.totals.travel_minutes == travel
                && self.trips.len() as u64 == assigned * 2,
            "report conservation failed",
        )?;
        check(
            mode == self.by_mode
                && hours == self.departures_by_hour
                && histogram == self.travel_histogram
                && self.od
                    == od
                        .into_iter()
                        .map(|((from, to, hour, purpose, mode), trips)| OdDemand {
                            from,
                            to,
                            hour,
                            purpose,
                            mode,
                            trips,
                        })
                        .collect::<Vec<_>>(),
            "OD or time/mode conservation failed",
        )?;
        check(
            self.destination_usage.iter().all(|d| d.used <= d.capacity)
                && self
                    .destination_usage
                    .iter()
                    .map(|d| u64::from(d.used))
                    .sum::<u64>()
                    == assigned,
            "destination capacity conservation failed",
        )?;
        for list in [
            &self.by_group[..],
            &self.by_age[..],
            &self.by_role[..],
            &self.by_purpose[..],
            &self
                .by_origin
                .iter()
                .map(|o| o.counts.clone())
                .collect::<Vec<_>>()[..],
        ] {
            check(
                list.iter().map(|c| c.requested).sum::<u64>() == self.totals.requested
                    && list.iter().map(|c| c.assigned).sum::<u64>() == self.totals.assigned
                    && list.iter().map(|c| c.trips).sum::<u64>() == self.totals.trips
                    && list.iter().all(|c| {
                        c.requested == c.assigned + c.unserved
                            && c.unserved
                                == c.no_route + c.no_destination + c.capacity + c.time_budget
                    }),
                "group metric conservation failed",
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(id: u64, x: i64) -> Place {
        Place {
            id,
            label: format!("proxy {id}"),
            x_mm: x,
            y_mm: 0,
            provenance: provenance(),
        }
    }
    fn provenance() -> Provenance {
        Provenance {
            source: "test fixture".into(),
            vintage: "synthetic".into(),
            basis: "not measured".into(),
            conditional: true,
        }
    }
    fn fixture(n: u32) -> (Baseline, Vec<Destination>) {
        let b = Baseline {
            graph: Graph {
                nodes: vec![
                    Node {
                        x_mm: 0,
                        y_mm: 0,
                        layer: 0,
                    },
                    Node {
                        x_mm: 2_000_000,
                        y_mm: 0,
                        layer: 0,
                    },
                    Node {
                        x_mm: 5_000_000,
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
                        length_mm: 2_000_000,
                        cost_ms: [Some(1_800_000), Some(120_000), Some(600_000), None],
                    },
                    Edge {
                        id: 2,
                        corridor: 1,
                        from: 1,
                        to: 0,
                        length_mm: 2_000_000,
                        cost_ms: [Some(1_800_000), Some(120_000), Some(600_000), None],
                    },
                ],
                motor_turn_bans: BTreeSet::new(),
            },
            origins: vec![
                Origin {
                    place: p(1, 0),
                    residents: [n / 2, n - n / 2, 0],
                },
                Origin {
                    place: p(2, 5_000_000),
                    residents: [1, 1, 1],
                },
            ],
            services: vec![],
            assumptions: Assumptions {
                as_of: "fixture".into(),
                price_year: 2025,
                horizon_days: 365,
                demand_per_1000: 1000,
                max_connector_m: 100,
                max_trip_minutes: 120,
                budget_rub: 0,
                authority: "fixture".into(),
                population_basis: provenance(),
                budget_basis: provenance(),
            },
        };
        let d = vec![
            Purpose::Work,
            Purpose::Education,
            Purpose::Service,
            Purpose::Other,
        ]
        .into_iter()
        .map(|purpose| Destination {
            place: p(3, 2_000_000),
            purpose,
            daily_capacity: n + 3,
            capacity_basis: provenance(),
        })
        .collect();
        (b, d)
    }
    #[test]
    fn exact_population_and_replay() {
        let (b, d) = fixture(1000);
        let c = Config {
            other_per_1000: 1000,
            ..Default::default()
        };
        let r = run(&b, &d, &c, &BTreeSet::new()).unwrap();
        assert_eq!(r, run(&b, &d, &c, &BTreeSet::new()).unwrap());
        assert_eq!(r.totals.residents, 1003);
        assert_eq!(
            r.age_counts,
            apportioned(1003, c.age_weights).map(u64::from)
        );
        assert_eq!(r.role_counts[0], target(1003, c.employed_per_1000) as u64);
        assert_eq!(r.role_counts[1], target(1003, c.student_per_1000) as u64);
        assert_eq!(r.by_group.map(|x| x.residents), [501, 501, 1]);
        assert_eq!(r.by_origin[1].counts.residents, 3);
        assert!(r.by_origin[1].counts.no_route > 0);
        assert_eq!(
            r.by_purpose[Purpose::Work as usize].requested,
            r.role_counts[0]
        );
        assert_eq!(
            r.by_purpose[Purpose::Service as usize].requested,
            target(1003, c.service_per_1000) as u64
        );
        assert_eq!(r.by_mode[Mode::Rail.index()], 0);
        let mut alt = c.clone();
        alt.seed += 1;
        let rr = run(&b, &d, &alt, &BTreeSet::new()).unwrap();
        assert_ne!(r.people, rr.people);
        assert_eq!(r.age_counts, rr.age_counts);
    }
    #[test]
    fn closures_capacity_weekend_and_unreachable_return() {
        let (mut b, mut d) = fixture(100);
        let c = Config {
            service_per_1000: 1000,
            other_per_1000: 1000,
            ..Default::default()
        };
        for x in &mut d {
            x.daily_capacity = 3;
        }
        let r = run(&b, &d, &c, &BTreeSet::new()).unwrap();
        assert!(r.totals.capacity > 0);
        assert!(r.destination_usage.iter().all(|x| x.used <= 3));
        let closed = run(&b, &d, &c, &BTreeSet::from([1])).unwrap();
        assert_eq!(closed.totals.assigned, 0);
        assert_eq!(closed.totals.no_route, closed.totals.requested);
        assert_eq!(r.people, closed.people);
        let weekend = run(
            &b,
            &d,
            &Config {
                day: Day::Sunday,
                ..c.clone()
            },
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(weekend.by_purpose[Purpose::Work as usize].requested, 0);
        assert_eq!(weekend.by_purpose[Purpose::Education as usize].requested, 0);
        assert_eq!(weekend.people, r.people);
        b.graph.edges.pop();
        assert_eq!(
            run(&b, &d, &c, &BTreeSet::new()).unwrap().totals.assigned,
            0
        );
    }
    #[test]
    fn colocated_and_report_corruption_rejected() {
        let (b, mut d) = fixture(20);
        for x in &mut d {
            x.place = p(3, 0);
        }
        let r = run(&b, &d, &Config::default(), &BTreeSet::new()).unwrap();
        assert_eq!(r.totals.trips, 0);
        assert_eq!(r.totals.colocated_legs, r.totals.assigned * 2);
        let mut corrupted = r.clone();
        let id = corrupted.households[0].members[0];
        corrupted.households[0].members.push(id);
        assert!(corrupted.validate().is_err());
        let mut corrupted = r.clone();
        corrupted.activities[0].start_min = 1;
        assert!(corrupted.validate().is_err());
        let mut corrupted = r;
        corrupted.totals.requested += 1;
        assert!(corrupted.validate().is_err());
    }
    #[test]
    fn time_budget_turn_bans_and_supervision() {
        let (mut b, mut d) = fixture(20);
        let c = Config {
            service_per_1000: 1000,
            other_per_1000: 1000,
            max_walk_minutes: 1,
            max_trip_minutes: 1,
            ..Default::default()
        };
        let r = run(&b, &d, &c, &BTreeSet::new()).unwrap();
        assert_eq!(r.totals.assigned, 0);
        assert!(r.totals.time_budget >= 40);
        // Exact modal route blocked by directed turn; walking and cycle also absent.
        b.graph.nodes[2].x_mm = 4_000_000;
        for e in &mut b.graph.edges {
            e.cost_ms = [None, Some(120_000), None, None];
        }
        b.graph.edges.extend([
            Edge {
                id: 3,
                corridor: 2,
                from: 1,
                to: 2,
                length_mm: 2_000_000,
                cost_ms: [None, Some(120_000), None, None],
            },
            Edge {
                id: 4,
                corridor: 2,
                from: 2,
                to: 1,
                length_mm: 2_000_000,
                cost_ms: [None, Some(120_000), None, None],
            },
        ]);
        b.graph.motor_turn_bans.insert((1, 3));
        for dest in &mut d {
            dest.place = p(3, 4_000_000);
        }
        let r = run(
            &b,
            &d,
            &Config {
                other_per_1000: 1000,
                ..Default::default()
            },
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(r.totals.assigned, 0);
        assert!(r.totals.no_route > 0);
        // Explicit all-minor hypothetical control is not mistaken for supervised households.
        let r = run(
            &b,
            &d,
            &Config {
                age_weights: [1, 0, 0, 0],
                student_per_1000: 0,
                employed_per_1000: 0,
                ..Default::default()
            },
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(r.households_supervision_unresolved, r.totals.households);
        assert_eq!(r.attempted_legs, r.completed_legs + r.cancelled_legs);
        assert_eq!(r.queued_or_in_path, 0);
    }
    #[test]
    fn reverse_tree_exact_asymmetric_routes_and_report() {
        let (mut b, mut d) = fixture(200);
        // Equal-distance snap tie: same node order and incident mode set in both graphs.
        b.graph.nodes = vec![
            Node {
                x_mm: 0,
                y_mm: 0,
                layer: 0,
            },
            Node {
                x_mm: 2_000_000,
                y_mm: 0,
                layer: 0,
            },
            Node {
                x_mm: 4_000_000,
                y_mm: 0,
                layer: 0,
            },
            Node {
                x_mm: 2_000_000,
                y_mm: 2_000_000,
                layer: 0,
            },
            Node {
                x_mm: 4_000_000,
                y_mm: 2_000_000,
                layer: 0,
            },
        ];
        let make = |id, from, to, car, walk, cycle| Edge {
            id,
            corridor: id,
            from,
            to,
            length_mm: 2_000_000,
            cost_ms: [walk, car, cycle, None],
        };
        b.graph.edges = vec![
            make(1, 0, 1, Some(120_000), Some(1_200_000), Some(600_000)),
            make(2, 1, 2, Some(180_000), Some(1_200_000), None),
            make(3, 2, 1, Some(240_000), Some(1_300_000), Some(500_000)),
            make(4, 1, 0, Some(360_000), Some(1_250_000), Some(610_000)),
            make(5, 1, 3, Some(600_000), None, Some(700_000)),
            make(6, 3, 4, Some(600_000), Some(1_400_000), Some(700_000)),
            make(7, 4, 2, Some(600_000), Some(1_500_000), Some(700_000)),
            make(8, 4, 3, None, Some(1_500_000), Some(700_000)),
            make(9, 3, 1, None, Some(1_500_000), Some(700_000)),
        ];
        b.graph.motor_turn_bans = BTreeSet::from([(1, 2), (3, 4)]);
        b.assumptions.max_connector_m = 1500;
        b.origins[1].place = p(2, 3_000_000); // tied nearest nodes 1/2
        for dest in &mut d {
            dest.place = p(3, 4_000_000);
        }
        d.push(Destination {
            place: b.origins[0].place.clone(),
            purpose: Purpose::Service,
            daily_capacity: 50,
            capacity_basis: provenance(),
        });
        let c = Config {
            service_per_1000: 1000,
            other_per_1000: 1000,
            ..Default::default()
        };
        let reverse = reversed_graph(&b.graph);
        reverse.validate().unwrap();
        for closed in [
            BTreeSet::new(),
            BTreeSet::from([5]),
            BTreeSet::from([2, 7]),
            BTreeSet::from([1, 4]),
        ] {
            for mode in Mode::ALL {
                for a in 0..b.graph.nodes.len() {
                    for z in 0..b.graph.nodes.len() {
                        assert_eq!(
                            route_ms(&b.graph, a, z, mode, &closed).unwrap(),
                            route_ms(&reverse, z, a, mode, &closed).unwrap()
                        );
                    }
                }
            }
            let original = options_impl(&b, &b.origins, &d, &c, &closed, false).unwrap();
            let optimized = options(&b, &b.origins, &d, &c, &closed).unwrap();
            assert_eq!(original, optimized);
            let old = run_impl(&b, &d, &c, &closed, false).unwrap();
            let new = run(&b, &d, &c, &closed).unwrap();
            assert_eq!(old, new);
            assert_eq!(
                super::super::fingerprint(&old).unwrap(),
                super::super::fingerprint(&new).unwrap()
            );
        }
        // Both asymmetric prohibited turns genuinely alter original directed routes.
        assert_eq!(
            route_ms(&b.graph, 0, 2, Mode::Car, &BTreeSet::new()).unwrap(),
            Some(1_920_000)
        );
        assert_eq!(
            route_ms(&b.graph, 2, 0, Mode::Car, &BTreeSet::new()).unwrap(),
            None
        );
    }
    /// Explicit benchmark with pilot-like 59 × 340 anchors, deliberately small
    /// synthetic grid. Not a district-model timing or calibration.
    #[test]
    #[ignore]
    fn reverse_tree_route_matrix_benchmark() {
        let (mut baseline, _) = fixture(1);
        const N: usize = 32;
        baseline.graph.nodes = (0..N * N)
            .map(|i| Node {
                x_mm: (i % N) as i64 * 100_000,
                y_mm: (i / N) as i64 * 100_000,
                layer: 0,
            })
            .collect();
        baseline.graph.edges.clear();
        for i in 0..N * N {
            for j in [
                (i % N + 1 < N).then_some(i + 1),
                (i % N > 0).then(|| i - 1),
                (i / N + 1 < N).then_some(i + N),
                (i / N > 0).then(|| i - N),
            ]
            .into_iter()
            .flatten()
            {
                let id = baseline.graph.edges.len() as u64 + 1;
                baseline.graph.edges.push(Edge {
                    id,
                    corridor: id,
                    from: i,
                    to: j,
                    length_mm: 100_000,
                    cost_ms: [Some(90_000), Some(12_000), Some(30_000), None],
                });
            }
        }
        let place = |id, node: usize| Place {
            id,
            label: format!("grid-{id}"),
            x_mm: baseline.graph.nodes[node].x_mm,
            y_mm: baseline.graph.nodes[node].y_mm,
            provenance: provenance(),
        };
        let origins = (0..59)
            .map(|i| Origin {
                place: place(i as u64 + 1, (i * 17) % (N * N)),
                residents: [1, 1, 1],
            })
            .collect::<Vec<_>>();
        let destinations = (0..340)
            .map(|i| Destination {
                place: place(i as u64 + 1000, (i * 3 + 7) % (N * N)),
                purpose: [
                    Purpose::Work,
                    Purpose::Education,
                    Purpose::Service,
                    Purpose::Other,
                ][i % 4],
                daily_capacity: 100,
                capacity_basis: provenance(),
            })
            .collect::<Vec<_>>();
        let config = Config::default();
        let closed = BTreeSet::new();
        let now = std::time::Instant::now();
        let reference =
            options_impl(&baseline, &origins, &destinations, &config, &closed, false).unwrap();
        let original = now.elapsed();
        let now = std::time::Instant::now();
        let optimized = options(&baseline, &origins, &destinations, &config, &closed).unwrap();
        let elapsed = now.elapsed();
        assert_eq!(reference, optimized);
        eprintln!("59×340 synthetic anchor matrix on {} vertices/{} directed arcs: old {:?}; reverse {:?}",baseline.graph.nodes.len(),baseline.graph.edges.len(),original,elapsed);
    }
    #[test]
    fn twenty_thousand_person_day() {
        let (b, d) = fixture(20_872);
        let c = Config {
            service_per_1000: 1000,
            other_per_1000: 1000,
            ..Default::default()
        };
        let now = std::time::Instant::now();
        let r = run(&b, &d, &c, &BTreeSet::new()).unwrap();
        eprintln!(
            "S3 20,875 residents {} physical legs in {:?}",
            r.totals.trips,
            now.elapsed()
        );
        assert_eq!(r.totals.residents, 20_875);
        assert!(r.totals.trips >= 60_000);
        assert_eq!(r.totals.requested, r.totals.assigned + r.totals.unserved);
    }
}
