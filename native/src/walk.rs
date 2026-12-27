//! Side-specific walking graph. All times in seconds, local coordinates in metres.
use super::*;
use geo::Line;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
#[derive(Default)]
pub(super) struct Graph {
    pub points: Vec<Vec2>,
    pub edges: Vec<(usize, usize, f32)>,
    links: Vec<Vec<(usize, f32)>>,
    pub pins: Vec<(String, Vec2, Option<usize>)>,
    grid: HashMap<(i32, i32), Vec<usize>>,
}
fn line(a: Vec2, b: Vec2) -> Line<f64> {
    Line::new((a.x as f64, a.y as f64), (b.x as f64, b.y as f64))
}
fn clear(plan: &Planning, a: Vec2, b: Vec2, except: Option<usize>) -> bool {
    let l = line(a, b);
    if plan
        .survey
        .barriers
        .iter()
        .any(|[a, b]| rect(a.min(*b), a.max(*b)).intersects(&l))
    {
        return false;
    }
    let (x, y) = tree_cell(a.min(b));
    let (r, t) = tree_cell(a.max(b));
    for i in x..=r {
        for j in y..=t {
            if let Some(ids) = plan.tree_clearance.get(&(i, j)) {
                if ids
                    .iter()
                    .any(|&id| Some(id) != except && plan.buildings[id].footprint.intersects(&l))
                {
                    return false;
                }
            }
        }
    }
    true
}
pub(super) fn passable(plan: &Planning, st: &StreetEditor, a: Vec2, b: Vec2) -> bool {
    clear(plan, a, b, None) && !crosses(st, a, b)
}
fn crosses(st: &StreetEditor, a: Vec2, b: Vec2) -> bool {
    let l = line(a, b);
    st.streets
        .iter()
        .any(|s| s.layer == 0 && s.points.windows(2).any(|p| l.intersects(&line(p[0], p[1]))))
}
#[derive(Clone, Copy)]
struct Arm {
    angle: f32,
    left: Option<usize>,
    right: Option<usize>,
    allowed: bool,
}
impl Graph {
    fn node(&mut self, p: Vec2) -> usize {
        let id = self.points.len();
        self.points.push(p);
        self.links.push(Vec::new());
        id
    }
    fn edge(&mut self, a: usize, b: usize, cost: f32) {
        self.links[a].push((b, cost));
        self.links[b].push((a, cost));
        self.edges.push((a, b, cost));
    }
    fn span(
        &mut self,
        a: usize,
        b: usize,
        plan: &Planning,
        import: &ImportState,
        bridge: Option<&Structure>,
        delay: f32,
    ) {
        let (p, q) = (self.points[a], self.points[b]);
        let length = p.distance(q);
        let steps =
            ((length / 8.).ceil() as usize).clamp(if bridge.is_some() { 12 } else { 1 }, 4096);
        let mut last = a;
        let mut h = import.elevation(p);
        for i in 1..=steps {
            let u = i as f32 / steps as f32;
            let pos = p.lerp(q, u);
            let next = if i == steps { b } else { self.node(pos) };
            let level = if let Some(s) = bridge {
                let ramp = (1.5 * s.height / (s.grade / 100.).max(0.01)).min(length * 0.45);
                import.elevation(p) * (1. - u)
                    + import.elevation(q) * u
                    + ramp_height(
                        length * u,
                        length,
                        ramp,
                        if s.kind == PlanTool::Tunnel {
                            -s.height
                        } else {
                            s.height
                        },
                    )
            } else {
                import.elevation(pos)
            };
            let run = length / steps as f32;
            let slope = (level - h).abs() / run.max(0.01);
            if (bridge.is_some() || clear(plan, self.points[last], pos, None))
                && (plan.survey.max_grade == 0
                    || slope <= plan.survey.max_grade as f32 / 100. + 0.0001)
            {
                self.edge(
                    last,
                    next,
                    run * (1. + 3. * slope) / 1.3 + delay / steps as f32,
                );
            }
            h = level;
            last = next;
        }
    }
    fn index(&mut self, start: usize) {
        for i in start..self.points.len() {
            if !self.links[i].is_empty() {
                self.grid
                    .entry(tree_cell(self.points[i]))
                    .or_default()
                    .push(i);
            }
        }
    }
    pub fn nearest(&self, p: Vec2, limit: f32) -> Option<usize> {
        let (x, y) = tree_cell(p);
        let n = (limit / 24.).ceil() as i32;
        let mut best = None;
        let mut d = limit;
        for i in x - n..=x + n {
            for j in y - n..=y + n {
                if let Some(ids) = self.grid.get(&(i, j)) {
                    for &id in ids {
                        let gap = self.points[id].distance(p);
                        if gap < d {
                            d = gap;
                            best = Some(id)
                        }
                    }
                }
            }
        }
        best
    }
    fn junction(&mut self, arms: &mut [Arm], plan: &Planning, import: &ImportState) {
        if arms.len() < 2 {
            return;
        }
        arms.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        for (i, arm) in arms.iter().enumerate() {
            let next = arms[(i + 1) % arms.len()];
            if let (Some(a), Some(b)) = (arm.left, next.right) {
                self.span(a, b, plan, import, None, 0.);
            }
            if arms.len() >= 3 && arm.allowed {
                if let (Some(a), Some(b)) = (arm.left, arm.right) {
                    self.span(a, b, plan, import, None, 8.);
                }
            }
        }
    }
    pub fn build(plan: &Planning, streets: &StreetEditor, import: &ImportState) -> Self {
        let mut g = Self::default();
        let roads: HashMap<_, _> = streets.streets.iter().map(|s| (s.id, &s.profile)).collect();
        let mut arms = vec![Vec::new(); plan.network.nodes.len()];
        let mut ends = Vec::new();
        for edge in &plan.network.edges {
            let (p, layer) = plan.network.nodes[edge.start];
            let q = plan.network.nodes[edge.end].0;
            if layer != 0 {
                continue;
            }
            let profile = edge.street.and_then(|s| roads.get(&s.id).copied());
            let bridge = if profile.is_none() {
                plan.structures
                    .iter()
                    .find(|s| s.a.distance(p) < 0.36 && s.b.distance(q) < 0.36)
            } else {
                None
            };
            let profile = profile.or_else(|| bridge.map(|s| &s.profile));
            let d = (q - p).normalize_or_zero();
            let mut offsets = [None, None];
            if let Some(profile) = profile {
                if let Some(section) = &profile.section {
                    for band in section.spans().filter(|s| s.kind == BandKind::Sidewalk) {
                        let off = band.center();
                        offsets[usize::from(off < 0.)] = Some(off);
                    }
                } else if profile.sidewalk > 0. {
                    let off = (profile.total() - profile.sidewalk) * 0.5;
                    offsets = [Some(off), Some(-off)];
                }
            } else {
                offsets = [Some(0.), Some(0.)];
            }
            let mut pair = [[None; 2]; 2];
            for (side, off) in offsets.into_iter().enumerate() {
                let Some(off) = off else { continue };
                if side == 1 && offsets[0] == Some(off) {
                    pair[0][1] = pair[0][0];
                    pair[1][0] = pair[1][1];
                    continue;
                }
                let trim = (off.abs() + 0.6).min(edge.length * 0.22);
                let a = g.node(p + d * trim + d.perp() * off);
                let b = g.node(q - d * trim + d.perp() * off);
                let start = g.points.len();
                g.span(a, b, plan, import, bridge, 0.);
                if bridge.is_some() {
                    ends.push(start..g.points.len());
                }
                pair[0][side] = Some(a);
                pair[1][1 - side] = Some(b);
            }
            for (j, id, v) in [(0, edge.start, d), (1, edge.end, -d)] {
                let allowed = edge.street.is_some_and(|s| {
                    s.class != RoadClass::Expressway
                        && !streets.applied_rules().any(|(position,edit)| {
                            position.distance(plan.network.nodes[id].0) < 0.5
                                && edit.no_crosswalk.contains(&ApproachKey {
                                    street: s.id,
                                    reversed: j == 1,
                                })
                        })
                });
                arms[id].push(Arm {
                    angle: v.to_angle(),
                    left: pair[j][0],
                    right: pair[j][1],
                    allowed,
                });
            }
        }
        for group in &mut arms {
            g.junction(group, plan, import);
        }
        g.index(0);
        // No midspan snaps to grade-separated structures.
        for range in ends {
            for i in range {
                if let Some(ids) = g.grid.get_mut(&tree_cell(g.points[i])) {
                    ids.retain(|&id| id != i);
                }
            }
        }
        // Park spines attach only where the end can reach a nearby sidewalk.
        let start = g.points.len();
        for &[a, b] in &plan.walks {
            if a.distance(b) < 1. || crosses(streets, a, b) {
                continue;
            }
            let u = g.node(a);
            let v = g.node(b);
            g.span(u, v, plan, import, None, 0.);
            for endpoint in [u, v] {
                let p = g.points[endpoint];
                if let Some(side) = g.nearest(p, 12.) {
                    if passable(plan, streets, p, g.points[side]) {
                        g.span(endpoint, side, plan, import, None, 0.);
                    }
                }
            }
        }
        g.index(start);
        for [a, b] in &plan.survey.links {
            if let (Some(u), Some(v)) = (g.nearest(*a, 12.), g.nearest(*b, 12.)) {
                let (p, q) = (g.points[u], g.points[v]);
                if u != v && clear(plan, p, q, None) && !crosses(streets, p, q) {
                    let start = g.points.len();
                    g.span(u, v, plan, import, None, 0.);
                    g.index(start);
                }
            }
        }
        for s in &plan.stops {
            let Some((p,_))=stop_location(s.p,s.mode,streets) else {
                g.pins.push((format!("S{}",s.id),s.p,None));
                continue;
            };
            g.pin(format!("S{}", s.id), p, None, plan, streets, import);
        }
        for (i, b) in plan.buildings.iter().enumerate() {
            let points = ring_points(b.footprint.exterior());
            let mut options = Vec::new();
            for j in 0..points.len() {
                let p = (points[j] + points[(j + 1) % points.len()]) * 0.5;
                if let Some(id) = g.nearest(p, 65.) {
                    options.push((p.distance(g.points[id]), p));
                }
            }
            options.sort_by(|a, b| a.0.total_cmp(&b.0));
            let name = format!("B{}", plan.building_ids.get(&b.key).unwrap_or(&b.key));
            if let Some(&p) = plan.survey.doors.get(&b.key) {
                g.pin(name, p, Some(i), plan, streets, import);
                continue;
            }
            if let Some(spec)=plan.building_overrides.get(&b.key) {
                let id=spec.facade_floors.get(&0).copied().or(spec.system)
                    .unwrap_or_else(||crate::facade::automatic(spec.style,spec.floors.first().copied().unwrap_or(b.kind)));
                if spec.architecture.frontage>0 && id<15 && b.floor>=2.35 {
                    let span=|j:usize|points[j].distance(points[(j+1)%points.len()]);
                    if let Some(j)=(0..points.len()).max_by(|&a,&b|span(a).total_cmp(&span(b))).filter(|&j|span(j)>=2.4){
                        let p=(points[j]+points[(j+1)%points.len()])*0.5;
                        g.pin(name,p,Some(i),plan,streets,import);
                        continue;
                    }
                }
            }
            let mut placed = false;
            for (_, p) in options {
                if g.pin(name.clone(), p, Some(i), plan, streets, import) {
                    placed = true;
                    break;
                }
                g.pins.pop();
            }
            if !placed && !points.is_empty() {
                g.pins.push((name, points[0], None));
            }
        }
        g
    }
    fn pin(
        &mut self,
        name: String,
        p: Vec2,
        except: Option<usize>,
        plan: &Planning,
        st: &StreetEditor,
        import: &ImportState,
    ) -> bool {
        let (x,y)=tree_cell(p);
        let mut candidates=Vec::new();
        for i in x-3..=x+3 {
            for j in y-3..=y+3 {
                if let Some(ids)=self.grid.get(&(i,j)){
                    candidates.extend(ids.iter().copied().filter(|&u|p.distance_squared(self.points[u])<65.*65.));
                }
            }
        }
        candidates.sort_unstable_by_key(|&u|(p.distance_squared(self.points[u]).to_bits(),u));
        let end = candidates.into_iter().take(16).find_map(|u| {
            let q = self.points[u];
            if !clear(plan, p, q, except) || crosses(st, p, q) {
                return None;
            }
            let access = p.lerp(q, (0.15 / p.distance(q).max(0.15)).min(1.));
            if !clear(plan, access, q, None) {
                return None;
            }
            let edge_count=self.edges.len();
            let degree=self.links[u].len();
            let v = self.node(access);
            let start = self.points.len();
            self.span(v, u, plan, import, None, 0.);
            if (start..self.points.len()).any(|n| self.links[n].len() != 2)
                || self.links[v].is_empty()
            {
                self.links[u].truncate(degree);
                self.links.truncate(v);
                self.points.truncate(v);
                self.edges.truncate(edge_count);
                None
            } else {
                Some(v)
            }
        });
        self.pins.push((name, p, end));
        end.is_some()
    }
    pub fn solve(&self, start: usize) -> (Vec<f32>, Vec<usize>) {
        let mut dist = vec![f32::INFINITY; self.points.len()];
        let mut prev = vec![usize::MAX; dist.len()];
        let mut queue = BinaryHeap::new();
        dist[start] = 0.;
        queue.push(Reverse((0u32, start)));
        while let Some(Reverse((bits, u))) = queue.pop() {
            if bits != dist[u].to_bits() {
                continue;
            }
            for &(v, cost) in &self.links[u] {
                let next = dist[u] + cost;
                if next < dist[v] {
                    dist[v] = next;
                    prev[v] = u;
                    queue.push(Reverse((next.to_bits(), v)));
                }
            }
        }
        (dist, prev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn road(a: Vec2, b: Vec2) -> Street {
        Street {
            id: new_id(),
            points: vec![a, b],
            name: "Bank".into(),
            profile: Profile::default(),
            layer: 0,
        }
    }
    fn bridge(y: f32) -> Structure {
        Structure {
            id: new_id(),
            a: Vec2::new(0., y),
            b: Vec2::new(100., y),
            height: 2.,
            kind: PlanTool::Bridge,
            profile: Profile::default(),
            span: 20.,
            pier_width: 1.,
            deck: 1.,
            grade: 8.,
            railing: true,
            style: 0,
        }
    }
    fn build(p: &mut Planning, s: &StreetEditor) -> Graph {
        p.network = build_network(
            &s.streets,
            &p.structures.iter().map(|b| (b.a, b.b)).collect::<Vec<_>>(),
            &[],
        );
        Graph::build(p, s, &ImportState::default())
    }
    #[test]
    fn two_bridges_change_access() {
        let mut p = Planning::default();
        let mut s = StreetEditor::default();
        s.replace(vec![
            road(Vec2::ZERO, Vec2::Y * 800.),
            road(Vec2::X * 100., Vec2::new(100., 800.)),
        ]);
        p.survey
            .barriers
            .push([Vec2::new(25., -10.), Vec2::new(75., 810.)]);
        p.structures = vec![bridge(80.), bridge(710.)];
        let trip = |p: &mut Planning| {
            let g = build(p, &s);
            let a = g.nearest(Vec2::new(4., 48.), 10.).unwrap();
            let b = g.nearest(Vec2::new(96., 48.), 10.).unwrap();
            g.solve(a).0[b]
        };
        let short = trip(&mut p);
        assert!(short < 300., "{short}");
        p.structures.remove(0);
        let long = trip(&mut p);
        assert!(long.is_finite() && long > 900., "{long}");
        p.structures.clear();
        assert!(trip(&mut p).is_infinite());
    }
    #[test]
    fn crossing_permission_changes_reach() {
        let mut p = Planning::default();
        let mut s = StreetEditor::default();
        s.replace(vec![
            road(-Vec2::X * 100., Vec2::X * 100.),
            road(-Vec2::Y * 100., Vec2::Y * 100.),
        ]);
        let trip = |s: &StreetEditor| {
            let g = build(&mut Planning::default(), s);
            let a = g.nearest(Vec2::new(48., 4.), 8.).unwrap();
            let b = g.nearest(Vec2::new(48., -4.), 8.).unwrap();
            g.solve(a).0[b]
        };
        assert!(trip(&s).is_finite());
        let approaches: Vec<_> = s
            .streets
            .iter()
            .flat_map(|s| {
                [false, true].map(|reversed| ApproachKey {
                    street: s.id,
                    reversed,
                })
            })
            .collect();
        s.junction_edits.push(JunctionEdit {
            id: 1,
            anchor: Vec2::ZERO,
            no_crosswalk: approaches.iter().copied().collect(),
            approaches,
            corners: vec![],
            prohibited: default(),
            refuges: default(),
            turn_lanes: default(),
        });
        assert!(trip(&s).is_infinite());
        p.survey.barriers.push([Vec2::splat(-5.), Vec2::splat(5.)]);
        assert!(!passable(&p, &s, Vec2::ZERO, Vec2::splat(10.)));
    }
}

#[cfg(test)]
mod coverage {
    use super::*;
    #[test]
    fn slope_filter_cuts_a_steep_connection() {
        let mut import = ImportState::default();
        import.terrain = TerrainProject::demo();
        let mut p = Planning::default();
        let mut graph = Graph::default();
        let a = graph.node(Vec2::ZERO);
        let b = graph.node(Vec2::X * 40.);
        p.survey.max_grade = 1;
        graph.span(a, b, &p, &import, None, 0.);
        assert!(!graph.solve(a).0[b].is_finite());
        p.survey.max_grade = 0;
        graph.span(a, b, &p, &import, None, 0.);
        let time = graph.solve(a).0[b];
        assert!(time.is_finite() && time > 40. / 1.3);
    }
    #[test]
    fn park_connection_and_barrier() {
        let mut p = Planning::default();
        let mut st = StreetEditor::default();
        st.replace(
            [0., 100.]
                .map(|x| Street {
                    id: new_id(),
                    points: vec![Vec2::new(x, -80.), Vec2::new(x, 80.)],
                    layer: 0,
                    profile: Profile::default(),
                    name: "Park edge".into(),
                })
                .to_vec(),
        );
        p.network = build_network(&st.streets, &[], &[]);
        p.walks.push([Vec2::X * 9., Vec2::X * 91.]);
        let connected = |p: &Planning| {
            let g = Graph::build(p, &st, &ImportState::default());
            let u = g.nearest(Vec2::new(4., 0.), 8.).unwrap();
            let v = g.nearest(Vec2::new(96., 0.), 8.).unwrap();
            g.solve(u).0[v].is_finite()
        };
        assert!(connected(&p));
        p.survey
            .barriers
            .push([Vec2::new(40., -8.), Vec2::new(60., 8.)]);
        assert!(!connected(&p));
    }
}
