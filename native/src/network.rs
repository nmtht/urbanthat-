use super::*;
use std::collections::{HashMap, HashSet};
#[derive(Clone, Copy, Debug, Default)]
pub struct NetworkStats {
    pub nodes: usize,
    pub edges: usize,
    pub components: usize,
    pub ends: usize,
    pub branches: usize,
    pub structures_connected: usize,
}
#[derive(Clone, Copy)]
struct Segment {
    a: Vec2,
    b: Vec2,
    layer: i32,
    street: Option<StreetRules>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreetRules {
    pub id: u64,
    pub class: RoadClass,
    pub direction: Direction,
    pub speed_limit_kph: Option<u16>,
}

#[derive(Clone, Copy, Debug)]
pub struct NetworkEdge {
    pub start: usize,
    pub end: usize,
    pub length: f32,
    pub street: Option<StreetRules>,
}

impl NetworkEdge {
    pub fn allows(&self, from: usize, to: usize) -> bool {
        let direction = self
            .street
            .map_or(Direction::Both, |street| street.direction);
        (from == self.start && to == self.end && direction != Direction::Reverse)
            || (from == self.end && to == self.start && direction != Direction::Forward)
    }
}
#[derive(Default)]
pub struct NetworkGraph {
    pub nodes: Vec<(Vec2, i32)>,
    pub edges: Vec<NetworkEdge>,
    pub stats: NetworkStats,
    pub anchors:[Option<usize>;2],
    pub route:Option<(f32,f32,Vec<usize>)>,
    pub query:String,
    pub closed:HashSet<usize>,
    pub decks:HashMap<usize,(Direction,Option<u16>)>,
    pub deck_index:HashMap<usize,usize>,
    pub deck_names:HashMap<usize,&'static str>,
    pub modes:HashMap<usize,[bool;2]>,
    pub reach:Vec<(usize,usize,f32)>,
    pub picking:Option<usize>,
    pending:Option<(usize,usize)>,
    miss:bool,
    mode:usize,
    minutes:u32,
    matches:Option<Vec<(usize,String)>>,
    itinerary:String,
}
fn cell(p: Vec2, step: f32) -> (i32, i32) {
    ((p.x / step).floor() as i32, (p.y / step).floor() as i32)
}
fn node(
    p: Vec2,
    layer: i32,
    nodes: &mut Vec<(Vec2, i32)>,
    grid: &mut HashMap<(i32, i32, i32), Vec<usize>>,
) -> usize {
    let (x, y) = cell(p, 0.35);
    for dx in -1..=1 {
        for dy in -1..=1 {
            if let Some(ids) = grid.get(&(x + dx, y + dy, layer)) {
                for &i in ids {
                    if nodes[i].0.distance(p) < 0.35 {
                        return i;
                    }
                }
            }
        }
    }
    let i = nodes.len();
    nodes.push((p, layer));
    grid.entry((x, y, layer)).or_default().push(i);
    i
}
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        let next = parent[i];
        let grand = parent[next];
        parent[i] = grand;
        i = grand;
    }
    i
}
pub fn build_network(
    streets: &[Street],
    structures: &[(Vec2, Vec2)],
    fire: &[(Vec2, Vec2)],
) -> NetworkGraph {
    let mut segs = vec![];
    for s in streets {
        for w in s.points.windows(2) {
            if w[0].distance(w[1]) > 0.05 {
                segs.push(Segment {
                    a: w[0],
                    b: w[1],
                    layer: s.layer,
                    street: Some(StreetRules {
                        id: s.id,
                        class: s.profile.road_class,
                        direction: s.profile.direction,
                        speed_limit_kph: s.profile.speed_limit_kph,
                    }),
                });
            }
        }
    }
    for &(a, b) in fire {
        if a.distance(b) > 0.05 {
            segs.push(Segment {
                a,
                b,
                layer: 0,
                street: None,
            });
        }
    }
    let mut splits = vec![vec![0_f32, 1_f32]; segs.len()];
    let mut contacts=crate::streets::contacts::Contacts::default();
    let mut spatial: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    let mut seen = HashSet::new();
    for (i, s) in segs.iter().enumerate() {
        let (x0, y0) = cell(s.a.min(s.b) - Vec2::splat(0.35), 32.);
        let (x1, y1) = cell(s.a.max(s.b) + Vec2::splat(0.35), 32.);
        for x in x0..=x1 {
            for y in y0..=y1 {
                let bucket = spatial.entry((x, y)).or_default();
                for &j in bucket.iter() {
                    if !seen.insert((j, i)) || segs[j].layer != s.layer {
                        continue;
                    }
                    let t = segs[j];
                    if let Some((u, v)) = super::streets::junction_contact(s.a, s.b, t.a, t.b) {
                        if let (Some(a),Some(b))=(s.street,t.street){
                            contacts.add((s.a.lerp(s.b,u)+t.a.lerp(t.b,v))*0.5,s.layer,a.id,b.id);
                        }
                        splits[i].push(u);
                        splits[j].push(v);
                        // Overlapping segments can share two boundaries. Split both axes at each.
                        for (a,b,other,idx) in [(s.a,s.b,[t.a,t.b],i),(t.a,t.b,[s.a,s.b],j)] {
                            let d=b-a;
                            for p in other {
                                let f=(p-a).dot(d)/d.length_squared();
                                if f>0. && f<1. && p.distance(a+d*f)<0.35 {splits[idx].push(f);}
                            }
                        }
                    }
                }
                bucket.push(i);
            }
        }
    }
    // A bridge connects only at its endpoints, never to roads below its interior.
    let mut attached = 0;
    for &(a, b) in structures {
        for p in [a, b] {
            let (x, y) = cell(p, 32.);
            let mut found = false;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(ids) = spatial.get(&(x + dx, y + dy)) {
                        for &i in ids {
                            let s = segs[i];
                            if s.layer != 0 {
                                continue;
                            }
                            let d = s.b - s.a;
                            let t = ((p - s.a).dot(d) / d.length_squared()).clamp(0., 1.);
                            if p.distance(s.a + d * t) < 0.35 {
                                splits[i].push(t);
                                found = true;
                            }
                        }
                    }
                }
            }
            if found {
                attached += 1;
            }
        }
    }
    let centers=contacts.finish();
    let mut graph = NetworkGraph::default();
    let mut index = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        let t = &mut splits[i];
        t.sort_by(f32::total_cmp);
        t.dedup_by(|a, b| (*a - *b).abs() < 0.00001);
        for w in t.windows(2) {
            let a = centers.at(s.a.lerp(s.b,w[0]),s.layer);
            let b = centers.at(s.a.lerp(s.b,w[1]),s.layer);
            let u = node(a, s.layer, &mut graph.nodes, &mut index);
            let v = node(b, s.layer, &mut graph.nodes, &mut index);
            if u != v {
                graph.edges.push(NetworkEdge {
                    start: u,
                    end: v,
                    length: a.distance(b),
                    street: s.street,
                });
            }
        }
    }
    for (deck_id,&(a, b)) in structures.iter().enumerate() {
        let u = node(a, 0, &mut graph.nodes, &mut index);
        let v = node(b, 0, &mut graph.nodes, &mut index);
        if u != v {
            graph.deck_index.insert(graph.edges.len(),deck_id);
            graph.edges.push(NetworkEdge {
                start: u,
                end: v,
                length: a.distance(b),
                street: None,
            });
        }
    }
    let mut parent = (0..graph.nodes.len()).collect::<Vec<_>>();
    for edge in &graph.edges {
        let x = root(&mut parent, edge.start);
        let y = root(&mut parent, edge.end);
        parent[x] = y;
    }
    let components = (0..parent.len())
        .map(|i| root(&mut parent, i))
        .collect::<HashSet<_>>()
        .len();
    let mut degree=vec![0usize;graph.nodes.len()];
    let mut pairs=HashSet::new();
    for e in &graph.edges {
        if pairs.insert((e.start.min(e.end),e.start.max(e.end))) {
            degree[e.start]+=1;
            degree[e.end]+=1;
        }
    }
    graph.stats = NetworkStats {
        ends: degree.iter().filter(|&&d| d==1).count(),
        branches: degree.iter().filter(|&&d| d>=3).count(),
        nodes: graph.nodes.len(),
        edges: graph.edges.len(),
        components,
        structures_connected: attached,
    };
    graph
}
#[cfg(test)]
mod tests {
    use super::*;
    fn street(a: Vec2, b: Vec2, layer: i32) -> Street {
        Street {
            id: new_id(),
            points: vec![a, b],
            profile: Profile::default(),
            name: "test".into(),
            layer,
        }
    }
    #[test]
    fn bridge_connects_two_roads_without_joining_crossing() {
        let roads = [
            street(Vec2::new(-40., 0.), Vec2::ZERO, 0),
            street(Vec2::new(100., 0.), Vec2::new(140., 0.), 0),
            street(Vec2::new(50., -40.), Vec2::new(50., 40.), 0),
        ];
        let g = build_network(&roads, &[(Vec2::ZERO, Vec2::new(100., 0.))], &[]);
        assert_eq!(g.stats.structures_connected, 2);
        assert_eq!(g.stats.components, 2);
    }
    #[test]
    fn overlap_splits_both_ends() {
        let g=build_network(&[street(Vec2::ZERO,100.*Vec2::X,0),street(25.*Vec2::X,75.*Vec2::X,0)],&[],&[]);
        assert_eq!((g.stats.nodes,g.stats.edges,g.stats.ends,g.stats.branches),(4,4,2,0));
    }
    #[test]
    fn turn_ban_is_directional() {
        let mut s=StreetEditor::default();
        s.replace(vec![street(-50.*Vec2::X,50.*Vec2::X,0),street(Vec2::ZERO,50.*Vec2::Y,0)]);
        let g=build_network(&s.streets,&[],&[]);
        let a=ApproachKey{street:s.streets[0].id,reversed:true};
        let b=ApproachKey{street:s.streets[1].id,reversed:false};
        assert!(g.drive(&s,0,3).is_some());
        s.junction_edits.push(JunctionEdit{id:new_id(),anchor:Vec2::ZERO,approaches:vec![a,b,ApproachKey{reversed:false,..a}],
            prohibited:[(a,b)].into(),corners:vec![],refuges:default(),turn_lanes:default(),no_crosswalk:default()});
        assert!(g.drive(&s,0,3).is_none());
        assert!(g.drive(&s,3,0).is_some());
    }
    #[test]
    fn deck_rules(){
        let s=StreetEditor::default();
        let mut g=build_network(&[],&[(Vec2::ZERO,100.*Vec2::X)],&[]);
        g.decks.insert(0,(Direction::Reverse,Some(36)));
        assert!(g.drive(&s,0,1).is_none());
        assert_eq!(g.drive(&s,1,0).unwrap().1,10.);
        g.closed.insert(0);
        assert!(g.drive(&s,1,0).is_none());
    }
    #[test]
    fn long_one_way_route(){
        let mut s=StreetEditor::default();
        let mut r=street(Vec2::ZERO,Vec2::X,0);
        r.points=(0..=10000).map(|i|Vec2::X*(i as f32*10.)).collect();
        r.profile.direction=Direction::Forward;
        r.profile.speed_limit_kph=Some(36);
        s.replace(vec![r]);
        let g=build_network(&s.streets,&[],&[]);
        let (m,t,path)=g.drive(&s,0,10000).unwrap();
        assert_eq!((m,t,path.len()),(100000.,10000.,10000));
        assert!(g.drive(&s,10000,0).is_none());
    }
    #[test]
    fn t_junction_splits_axis() {
        let roads = [
            street(Vec2::ZERO, Vec2::new(100., 0.), 0),
            street(Vec2::new(50., 0.), Vec2::new(50., 50.), 0),
        ];
        let g = build_network(&roads, &[], &[]);
        assert_eq!(g.stats.components, 1);
        assert_eq!(g.stats.edges, 3);
    }

    #[test]
    fn road_rules_survive_splitting_at_a_junction() {
        let mut through = street(Vec2::ZERO, Vec2::new(100., 0.), 0);
        through.profile.road_class = RoadClass::Collector;
        through.profile.direction = Direction::Reverse;
        through.profile.speed_limit_kph = Some(30);
        let id = through.id;
        let branch = street(Vec2::new(50., 0.), Vec2::new(50., 50.), 0);
        let graph = build_network(&[through, branch], &[], &[]);
        let edges: Vec<_> = graph
            .edges
            .iter()
            .filter(|edge| edge.street.is_some_and(|street| street.id == id))
            .collect();
        assert_eq!(edges.len(), 2);
        for edge in edges {
            assert_eq!(edge.length, 50.0);
            let rules = edge.street.unwrap();
            assert_eq!(rules.class, RoadClass::Collector);
            assert_eq!(rules.speed_limit_kph, Some(30));
            assert!(edge.allows(edge.end, edge.start));
            assert!(!edge.allows(edge.start, edge.end));
        }
    }
}

// State includes the inbound edge so a blocked turn does not close the whole node.
impl NetworkGraph {
    pub fn drive(&self, streets:&StreetEditor, start:usize, end:usize)->Option<(f32,f32,Vec<usize>)> {
        self.search(streets,start,end,None,&mut Vec::new())
    }

    pub fn pick_node(&mut self,point:Vec2,streets:&StreetEditor){
        let Some(slot)=self.picking else{return};
        let motor:HashSet<_>=streets.streets.iter().filter(|s|s.profile.band_count(BandKind::Travel)>0).map(|s|s.id).collect();
        let found=self.edges.iter().enumerate()
            .filter(|(i,e)|self.eligible(*i) && (self.mode!=0 || e.street.is_none_or(|r|motor.contains(&r.id))))
            .flat_map(|(_,e)|[e.start,e.end])
            .map(|v|(v,self.nodes[v].0.distance(point)))
            .filter(|(_,dist)|*dist<=30.)
            .min_by(|a,b|a.1.total_cmp(&b.1));
        self.miss=found.is_none();
        if let Some((v,_))=found{self.pending=Some((slot,v));self.picking=None;}
    }
    fn eligible(&self,i:usize)->bool{
        if self.mode==0 {return !self.closed.contains(&i)}
        self.modes.get(&i).is_some_and(|flags|flags[self.mode-1])
    }

    fn search(&self, streets:&StreetEditor, start:usize, end:usize, limit:Option<u64>,
        reach:&mut Vec<(usize,usize,f32)>)->Option<(f32,f32,Vec<usize>)>{
        use std::{cmp::Reverse,collections::BinaryHeap};
        if start>=self.nodes.len() || end>=self.nodes.len(){return None}
        let motor:HashSet<_>=streets.streets.iter().filter(|s|s.profile.band_count(BandKind::Travel)>0).map(|s|s.id).collect();
        let mut adj=vec![Vec::new();self.nodes.len()];
        for (i,e) in self.edges.iter().enumerate(){
            if !self.eligible(i) || self.mode==0 && e.street.is_some_and(|s|!motor.contains(&s.id)){continue}
            for (u,v) in [(e.start,e.end),(e.end,e.start)] {
                if let Some((dir,_))=self.decks.get(&i) {
                    if (*dir==Direction::Forward && u!=e.start)||(*dir==Direction::Reverse && u!=e.end){continue}
                }
                if e.allows(u,v){adj[u].push((i,v));}
            }
        }
        let mut rules=HashMap::<_,Vec<_>>::new();
        for (p,r) in streets.applied_rules() {
            if r.prohibited.is_empty(){continue}
            let (x,y)=cell(p,2.);
            for i in x-1..=x+1 {for j in y-1..=y+1 {
                rules.entry((i,j)).or_default().push((p,r));
            }}
        }
        let mut queue=BinaryHeap::new();
        let source=(start,self.edges.len());
        let mut best=HashMap::from([(source,0u64)]);
        let mut prev=HashMap::new();
        queue.push(Reverse((0u64,source)));
        while let Some(Reverse((cost,state @ (u,last))))=queue.pop(){
            if best[&state]!=cost {continue}
            if limit.is_none() && u==end {
                let mut path=Vec::new();
                let mut k=state;
                let mut meters=0.;
                while k!=source {
                    path.push(k.1);meters+=self.edges[k.1].length;k=prev[&k];
                }
                path.reverse();
                return Some((meters,cost as f32/1000.,path))
            }
            for &(i,v) in &adj[u] {
                if i==last {continue}
                let e=self.edges[i];
                if let (Some(incoming),Some(to))=(self.edges.get(last),e.street){
                    if let Some(from)=incoming.street {
                        let pair=(ApproachKey{street:from.id,reversed:incoming.end==u},
                            ApproachKey{street:to.id,reversed:e.end==u});
                        if rules.get(&cell(self.nodes[u].0,2.)).into_iter().flatten().any(|(p,r)|p.distance(self.nodes[u].0)<0.5 && r.prohibited.contains(&pair)){continue}
                    }
                }
                let speed=e.street.map_or_else(||self.decks.get(&i).and_then(|d|d.1).unwrap_or(15),|s|s.speed_limit_kph.unwrap_or(40)).max(1);
                let speed=match self.mode {1=>16,2=>50,_=>speed};
                let duration=(3600.*e.length/speed as f32).ceil().max(1.) as u64;
                let next=cost+duration;
                if let Some(budget)=limit {
                    if cost>=budget {continue}
                    reach.push((i,u,((budget-cost) as f32/duration as f32).min(1.)));
                    if next>budget {continue}
                }
                let key=(v,i);
                if next<*best.get(&key).unwrap_or(&u64::MAX) {
                    best.insert(key,next);prev.insert(key,state);queue.push(Reverse((next,key)));
                }
            }
        }
        None
    }
}

impl NetworkGraph {
    pub fn panel(&mut self,ui:&mut bevy_egui::egui::Ui,streets:&StreetEditor) {
        use bevy_egui::egui;
        let old_mode=self.mode;
        ui.horizontal_wrapped(|ui|{
            for (i,label) in ["Drive","Cycle","Rail"].iter().enumerate(){
                ui.selectable_value(&mut self.mode,i,*label);
            }
        });
        if old_mode!=self.mode {
            self.pending=None;self.picking=None;self.miss=false;
            self.anchors=[None;2]; self.route=None; self.matches=None; self.reach.clear();
        }
        ui.small(["Free flow · posted speeds or 40 km/h on roads, 15 on access links and decks",
            "Dedicated cycle tracks · 16 km/h · follows corridor direction",
            "Rail and tram corridors · 50 km/h · no waiting time"][self.mode]);
        ui.small("Full network · choose A (blue) for reach, B (red) for a route. Green = reachable links. Orange = route.");
        let old=self.anchors;
        if let Some((slot,v))=self.pending.take(){self.anchors[slot]=Some(v);}
        ui.horizontal_wrapped(|ui|{
            for (i,label) in ["Pick A","Pick B"].iter().enumerate(){
                if ui.selectable_label(self.picking==Some(i),*label).clicked(){
                    self.picking=if self.picking==Some(i){None}else{Some(i)};
                    self.miss=false;
                }
            }
        });
        if self.picking.is_some(){
            ui.small(if self.miss{"No compatible node within 30 m. Try a junction or endpoint."}
                else{"Click near a junction or endpoint · Esc cancels"});
        }
        let time_changed=ui.add(egui::Slider::new(&mut self.minutes,0..=60).text("Reach · min")).changed();
        ui.horizontal_wrapped(|ui|{
            for (i,key) in ["A","B"].iter().enumerate(){
                ui.label(format!("{key} · {}",self.anchors[i].map_or("—".into(),|x|x.to_string())));
            }
            if ui.button("Swap").clicked(){self.anchors.swap(0,1);}
            if ui.button("Clear").clicked(){self.anchors=[None;2];self.picking=None;}
        });
        let changed=ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Street name or node number")).changed();
        if changed || self.matches.is_none(){
            let filter=self.query.trim().to_lowercase();
            let number=filter.parse::<usize>().ok();
            let names:HashMap<_,_>=streets.streets.iter().filter(|s|self.mode!=0||s.profile.band_count(BandKind::Travel)>0)
                .map(|s|(s.id,s.name.as_str())).collect();
            let mut rows=Vec::new();
            let mut seen=HashSet::new();
            'scan: for (i,edge) in self.edges.iter().enumerate() {
                if !self.eligible(i){continue}
                let name=match edge.street {
                    Some(r)=>if let Some(&name)=names.get(&r.id){name}else{continue},
                    None=>self.deck_names.get(&i).copied().unwrap_or("Access"),
                };
                let hit=filter.is_empty() || name.to_lowercase().contains(&filter);
                for v in [edge.start,edge.end] {
                    if (!hit && number!=Some(v)) || !seen.insert(v){continue}
                    let (p,layer)=self.nodes[v];
                    rows.push((v,format!("#{v} {name} · {:.0}, {:.0} · L{layer}",p.x,p.y)));
                    if rows.len()==81 {break 'scan}
                }
            }
            self.matches=Some(rows);
        }
        let rows=self.matches.as_deref().unwrap_or_default();
        egui::ScrollArea::vertical().id_salt("road_nodes").max_height(165.).show(ui,|ui|{
            for (v,label) in rows.iter().take(80){
                ui.horizontal_wrapped(|ui|{
                    if ui.small_button("A").clicked(){self.anchors[0]=Some(*v);}
                    if ui.small_button("B").clicked(){self.anchors[1]=Some(*v);}
                    ui.label(label.as_str());
                });
            }
            if rows.len()>80 {ui.small("First 80 matches · refine search");}
            if rows.is_empty(){ui.small("No compatible nodes found");}
        });
        if time_changed || old[0]!=self.anchors[0] {
            self.reach.clear();
            if let Some(a)=self.anchors[0].filter(|_|self.minutes>0){
                let mut lines=Vec::new();
                self.search(streets,a,a,Some(self.minutes as u64*60000),&mut lines);
                lines.sort_unstable_by(|a,b|(a.0,a.1).cmp(&(b.0,b.1)).then(b.2.total_cmp(&a.2)));
                lines.dedup_by_key(|x|(x.0,x.1));
                self.reach=lines;
            }
        }
        if self.minutes>0 && self.anchors[0].is_some() && self.reach.is_empty(){ui.label("No outgoing links in this mode.");}
        if old!=self.anchors {
            self.route=match self.anchors {[Some(a),Some(b)]=>self.drive(streets,a,b),_=>None};
            self.itinerary.clear();
            if let Some((_,_,path))=&self.route {
                let names:HashMap<_,_>=streets.streets.iter().map(|s|(s.id,s.name.as_str())).collect();
                let mut steps=path.iter().map(|&i|self.edges[i].street.and_then(|r|names.get(&r.id).copied()).unwrap_or_else(||self.deck_names.get(&i).copied().unwrap_or("Access"))).collect::<Vec<_>>();
                steps.dedup();
                self.itinerary=steps.join(" → ");
            }
        }
        if let Some((distance,time,_))=&self.route {
            ui.strong(format!("{distance:.0} m · {:.1} min",time/60.));
            ui.label(self.itinerary.as_str());
        }else if self.anchors.iter().all(Option::is_some){ui.label("No route found under current rules");}
    }
}

#[test]
fn timed_deck_reach_obeys_direction_and_transport_mode(){
    let mut g=build_network(&[],&[(Vec2::ZERO,Vec2::X*100.)],&[]);
    let s=StreetEditor::default();
    assert_eq!(g.deck_index.get(&0),Some(&0));
    g.decks.insert(0,(Direction::Forward,Some(36)));
    let mut reach=vec![];
    g.search(&s,0,0,Some(5000),&mut reach);
    assert_eq!(reach,vec![(0,0,0.5)]);
    assert!(g.drive(&s,1,0).is_none());
    g.closed.insert(0);
    assert!(g.drive(&s,0,1).is_none());
    g.modes.insert(0,[true,false]);
    g.mode=1;
    assert!(g.drive(&s,0,1).is_some());
    g.mode=2;
    assert!(g.drive(&s,0,1).is_none());
}

#[test]
fn picking_ignores_incompatible_and_distant_nodes(){
    let mut streets=StreetEditor::default();
    streets.add(vec![Vec2::ZERO,Vec2::X*100.]);
    let mut g=build_network(&streets.streets,&[],&[]);
    g.picking=Some(0);
    g.pick_node(Vec2::Y*100.,&streets);
    assert!(g.pending.is_none());
    g.pick_node(Vec2::X,&streets);
    assert_eq!(g.pending,Some((0,0)));
    g.mode=2;g.pending=None;g.picking=Some(1);
    g.pick_node(Vec2::X,&streets);
    assert!(g.pending.is_none());
}
