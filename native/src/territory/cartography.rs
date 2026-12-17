mod sites;
use rstar::{
    primitives::{GeomWithData, Rectangle},
    RTree, AABB,
};
type SpatialIndex = RTree<GeomWithData<Rectangle<[f32; 2]>, usize>>;
use super::*;
use egui::{vec2, Pos2, Rect, Shape, Stroke};
use serde_json::Value;
const THEMES: [&str; 7] = [
    "Atlas",
    "Competition",
    "Diagram",
    "Monochrome",
    "Landscape",
    "Figure Ground",
    "Custom",
];
const COLORS: [[u32; 8]; 6] = [
    [
        0xc96541, 0x9398a1, 0x468fbe, 0x666574, 0x85b89a, 0x284265, 0x8271b0, 0x423e53,
    ],
    [
        0xe24b71, 0xc0adbd, 0x56b6ce, 0xd78ba9, 0xa7c567, 0x642357, 0x933466, 0x705461,
    ],
    [
        0x5545c8, 0xb6b0dc, 0x28abc5, 0xf5bd40, 0x9aca59, 0xe42982, 0x5634b5, 0x343568,
    ],
    [
        0x303030, 0x919191, 0xb5b5b5, 0x555555, 0xcccccc, 0x202020, 0x555555, 0x303030,
    ],
    [
        0xb08064, 0xbdb7a1, 0x278eb4, 0xa7a699, 0x6da883, 0x275947, 0x5c806c, 0x696152,
    ],
    [
        0xcdcdcd, 0xe1e1e1, 0xdddddd, 0x202020, 0xeeeeee, 0x404040, 0xaaaaaa, 0xbababa,
    ],
];
pub(super) fn kind(name: &str) -> usize {
    let n = name.to_lowercase();
    if n == "farmland" {
        return 8;
    }
    [
        "road|дорог",
        "street|улиц",
        "river|water|рек|вод",
        "building|здан",
        "forest|park|лес|парк",
        "place|service|посел",
        "bound|границ",
        "rail|желез",
    ]
    .iter()
    .position(|w| w.split('|').any(|s| n.contains(s)))
    .unwrap_or(4)
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(super) struct Pen {
    width: f32,
    fill: u8,
    dash: bool,
    hatch: bool,
    pub labels: bool,
}
impl Pen {
    fn new(k: usize) -> Self {
        Self {
            width: 1.,
            fill: 165,
            dash: k == 6,
            hatch: false,
            labels: true,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(super) struct Options {
    pub theme: usize,
    pub relief: crate::terrain::relief::Mode,
    pub intensity: u8,
    pub interval: u16,

    pens: BTreeMap<usize, Pen>,
    offset: BTreeMap<usize, [f32; 2]>,
    filter: String,
    pub legend: bool,
    pub labels: bool,
    auto: bool,
    highlight: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            theme: 0,
            relief: default(),
            intensity: 175,
            interval: 0,

            pens: default(),
            offset: default(),
            filter: String::new(),
            legend: true,
            labels: true,
            auto: true,
            highlight: String::new(),
        }
    }
}
impl Options {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn paint(&self, s: &Style, k: usize) -> Ink {
        let [r, g, b] = if let Some(row) = COLORS.get(self.theme) {
            let rgb = if k == 8 {
                [0xd7b56e, 0xecc298, 0xd7d168, 0xbfbfbf, 0xd8bc80, 0xeaeaea][self.theme]
            } else {
                row[k]
            };
            let [_, r, g, b] = rgb.to_be_bytes();
            [r, g, b]
        } else {
            s.color
        };

        Ink::from_rgba_unmultiplied(r, g, b, s.opacity)
    }
    pub fn layer(&mut self, ui: &mut egui::Ui, id: usize, k: usize) {
        ui.collapsing("Line / fill / labels", |ui| {
            let p = self.pens.entry(id).or_insert_with(|| Pen::new(k));
            ui.add(egui::Slider::new(&mut p.width, 0.2..=5.).text("Weight"));
            ui.add(egui::Slider::new(&mut p.fill, 0..=255).text("Fill"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.dash, "Dash");
                ui.checkbox(&mut p.hatch, "Hatch");
                ui.checkbox(&mut p.labels, "Text");
            });
        });
    }
}
struct Object {
    key: u64,
    layer: usize,
    name: String,
    attrs: BTreeMap<String, String>,
    index: String,
    parts: Vec<Part>,
    min: Vec2,
    max: Vec2,
    length: f64,
    area: f64,
}
struct Part {
    paths: Vec<Vec<Vec2>>,
    tri: Vec<usize>,
    points: bool,
}
fn parts(g: &Value, origin: [f64; 2], out: &mut Vec<Part>) -> Option<()> {
    let typ = g["type"].as_str()?;
    if typ == "GeometryCollection" {
        for child in g["geometries"].as_array()? {
            parts(child, origin, out)?
        }
        return Some(());
    }
    let coords = &g["coordinates"];
    let list = if typ.starts_with("Multi") {
        coords.as_array()?.as_slice()
    } else {
        std::slice::from_ref(coords)
    };
    let typ = typ.trim_start_matches("Multi");
    for item in list {
        let poly = typ == "Polygon";
        let point = typ == "Point";
        if !poly && !point && typ != "LineString" {
            return None;
        }
        let rings = if poly {
            item.as_array()?.as_slice()
        } else {
            std::slice::from_ref(item)
        };
        let mut paths = Vec::new();
        let mut flat = vec![];
        let mut holes = vec![];
        for ring in rings {
            let pts = if point {
                std::slice::from_ref(ring)
            } else {
                ring.as_array()?.as_slice()
            };
            let mut line = vec![];
            if poly && !flat.is_empty() {
                holes.push(flat.len() / 2)
            }
            for xy in pts {
                let q = local(origin, [xy[0].as_f64()?, xy[1].as_f64()?]);
                if !q.is_finite() || q.abs().max_element() > 500000. {
                    return None;
                }
                line.push(q);
                if poly {
                    flat.extend([q.x as f64, q.y as f64])
                }
            }
            if line.len()
                < if point {
                    1
                } else if poly {
                    4
                } else {
                    2
                }
            {
                return None;
            }
            paths.push(line);
        }
        if paths.is_empty() {
            return None;
        }
        let tri = if poly {
            earcutr::earcut(&flat, &holes, 2).ok()?
        } else {
            vec![]
        };
        if poly && tri.is_empty() {
            return None;
        }
        out.push(Part {
            paths,
            tri,
            points: point,
        });
    }
    Some(())
}
impl Object {
    fn read(v: &Value, layer: usize, origin: [f64; 2]) -> Option<Self> {
        let mut attrs = BTreeMap::new();
        if let Some(fields) = v["properties"].as_object() {
            for (k, v) in fields {
                if k == "tags" {
                    let tags = v
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .unwrap_or_else(|| v.clone());
                    if let Some(tags) = tags.as_object() {
                        for (key, val) in tags {
                            attrs.insert(key.clone(), val.as_str().unwrap_or("").to_string());
                        }
                        continue;
                    }
                }
                if !v.is_null() {
                    attrs.insert(
                        k.clone(),
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string()),
                    );
                }
            }
        }
        let name = ["name:ru", "name", "Название", "title", "ref"]
            .iter()
            .filter_map(|k| attrs.get(*k))
            .find(|x| !x.is_empty())
            .cloned()
            .unwrap_or_default();
        let index = attrs
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let mut items = vec![];
        parts(&v["geometry"], origin, &mut items)?;
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = -min;
        let (mut length, mut area) = (0., 0.);
        for part in &items {
            for (i, path) in part.paths.iter().enumerate() {
                for &q in path {
                    min = min.min(q);
                    max = max.max(q)
                }
                let mut sum = 0.;
                for p in path.windows(2) {
                    length += p[0].distance(p[1]) as f64;
                    sum += (p[0] - path[0])
                        .as_dvec2()
                        .perp_dot((p[1] - path[0]).as_dvec2());
                }
                if !part.tri.is_empty() {
                    area += sum.abs() * if i == 0 { 0.5 } else { -0.5 }
                }
            }
        }
        if !min.is_finite() {
            return None;
        }
        Some(Self {
            key: sites::geometry_key(&items),
            layer,
            name,
            attrs,
            index,
            parts: items,
            min,
            max,
            length,
            area,
        })
    }
    fn tag(&self, key: &str) -> &str {
        self.attrs.get(key).map(String::as_str).unwrap_or("")
    }
    fn show(&self, m: f32, k: usize) -> bool {
        match k {
            1 => {
                m < if self.tag("highway") == "service" {
                    4.
                } else {
                    12.
                }
            }
            3 => m < 5. && (self.max - self.min).max_element() > m * 1.6,
            0 => match self.tag("highway") {
                "tertiary" => m < 65.,
                "secondary" => m < 150.,
                _ => true,
            },
            2 if self.tag("waterway") == "stream" => m < 20.,
            5 => match self.tag("place") {
                "city" => true,
                "town" => m < 350.,
                "village" => m < 100.,
                "hamlet" => m < 35.,
                _ => m < 18.,
            },
            _ => true,
        }
    }
}
#[derive(Default)]
pub(super) struct Map {
    index: HashMap<usize, SpatialIndex>,
    by_layer: HashMap<usize, Vec<usize>>,
    objects: Vec<Object>,
    selected: Option<usize>,
    search: String,
    pub legend: Vec<(String, Ink)>,
    level: &'static str,
}
impl Map {
    pub fn load(root: &str, c: &Catalog) -> Self {
        let mut map = Self::default();
        let mut remaining = 48 * 1024 * 1024;
        for (id, l) in c.layers.iter().enumerate() {
            if l.raster {
                continue;
            }
            let mut path = Path::new(root).join(format!("vector-{id}.geojson"));
            if !path.exists()
                && Path::new(root).join("OSM.txt").exists()
                && !l.name.contains(['/', '\\'])
            {
                path = Path::new(root)
                    .join("sources")
                    .join(id.to_string())
                    .join(format!("{}.geojson", l.name));
            }
            let Ok(meta) = path.metadata() else { continue };
            if meta.len() > remaining {
                continue;
            }
            let Some(data) = std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            let Some(features) = data["features"].as_array() else {
                continue;
            };
            if features.len() as u64 != l.count {
                continue;
            }
            let Some(items) = features
                .iter()
                .map(|v| Object::read(v, id, c.origin))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            remaining -= meta.len();
            let start = map.objects.len();
            map.objects.extend(items);
            if map.objects.len() - start >= 128 {
                let entries = map.objects[start..]
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        GeomWithData::new(
                            Rectangle::from_corners(f.min.to_array(), f.max.to_array()),
                            start + i,
                        )
                    })
                    .collect();
                map.index.insert(id, RTree::bulk_load(entries));
            }
            map.by_layer
                .insert(id, (start..map.objects.len()).collect());
        }
        map
    }
    // Retain original paint order and hit priority after a spatial query.
    fn candidates(&self, layer: usize, rect: Rect) -> std::borrow::Cow<'_, [usize]> {
        let all = self
            .by_layer
            .get(&layer)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let Some(tree) = self.index.get(&layer) else {
            return all.into();
        };
        let envelope = AABB::from_corners([rect.min.x, rect.min.y], [rect.max.x, rect.max.y]);
        use rstar::Envelope;
        if envelope.contains_envelope(&tree.root().envelope()) {
            return all.into();
        }
        let mut ids: Vec<_> = tree
            .locate_in_envelope_intersecting(&envelope)
            .map(|item| item.data)
            .collect();
        ids.sort_unstable();
        ids.into()
    }
    pub fn target(&self) -> Option<Vec2> {
        let f = self.objects.get(self.selected?)?;
        Some((f.min + f.max) * 0.5)
    }
    pub fn has(&self, id: usize) -> bool {
        self.by_layer.contains_key(&id)
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, link: &mut Link, c: &Catalog, o: &mut Orbit) {
        let opt = &mut link.map;
        ui.horizontal_wrapped(|ui| {
            for (i, title) in THEMES.iter().enumerate() {
                ui.selectable_value(&mut opt.theme, i, *title);
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut opt.auto, "Auto LOD");
            ui.checkbox(&mut opt.labels, "Labels");
            ui.checkbox(&mut opt.legend, "Legend");
        });
        ui.small(format!(
            "{} · {} vector objects",
            self.level,
            self.objects.len()
        ));
        if self.objects.is_empty() {
            ui.small("Tile preview · rebuild package for vector controls");
            return;
        }
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Find object or tag"));
        if !self.search.is_empty() {
            let q = self.search.to_lowercase();
            for (id, f) in self
                .objects
                .iter()
                .enumerate()
                .filter(|(_, f)| f.index.contains(&q))
                .take(6)
            {
                if ui
                    .small_button(format!(
                        "{} · {} #{}",
                        c.layers[f.layer].name,
                        f.name,
                        id + 1
                    ))
                    .clicked()
                {
                    self.selected = Some(id);
                    go(
                        o,
                        (f.min + f.max) * 0.5,
                        ((f.max - f.min).max_element() * 1.7).max(300.),
                    )
                }
            }
        }
        ui.collapsing("Attribute rules", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut opt.filter)
                    .hint_text("Show only · highway=primary"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut opt.highlight).hint_text("Accent · building=yes"),
            );
            if ui.small_button("Clear rules").clicked() {
                opt.filter.clear();
                opt.highlight.clear();
            }
        });
        if let Some(id) = self.selected {
            let f = &self.objects[id];
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.strong(format!("{} · {}", c.layers[f.layer].name, f.name));
                    if ui.small_button("×").clicked() {
                        self.selected = None
                    }
                });
                if f.area > 0. {
                    ui.label(format!("≈ {:.0} m² · {:.1} m perimeter", f.area, f.length));
                } else if f.length > 0. {
                    ui.label(format!("≈ {:.1} m", f.length));
                }
                ui.collapsing("Attributes", |ui| {
                    for (k, v) in &f.attrs {
                        ui.label(format!("{k} · {v}"));
                    }
                });
                if !f.name.is_empty() {
                    let mut offset = opt.offset.get(&id).copied().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label("Callout");
                        for v in &mut offset {
                            ui.add(egui::DragValue::new(v).range(-800.0..=800.0));
                        }
                        if ui.small_button("Reset").clicked() {
                            offset = [0.; 2]
                        }
                    });
                    if offset == [0.; 2] {
                        opt.offset.remove(&id);
                    } else {
                        opt.offset.insert(id, offset);
                    }
                }
            });
        }
    }
}
struct Label {
    anchor: Pos2,
    text: String,
    priority: u8,
    angle: f32,
    offset: egui::Vec2,
    color: Ink,
}
#[derive(Default)]
pub(super) struct Frame {
    labels: Vec<Label>,
    hit: Option<usize>,
    pub click: Option<Pos2>,
    pub reserved: Vec<Rect>,
}
fn segment_distance(a: Pos2, b: Pos2, x: Pos2) -> f32 {
    let d = b - a;
    x.distance(a + d * ((x - a).dot(d) / d.length_sq().max(0.0001)).clamp(0., 1.))
}
fn inside(q: Pos2, paths: &[Vec<Pos2>]) -> bool {
    let mut yes = false;
    for line in paths {
        for seg in line.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (b.x - a.x) * (q.y - a.y) / (b.y - a.y) {
                yes = !yes
            }
        }
    }
    yes
}
// Intersections with lines y = x + d. Even/odd pairs preserve courtyard holes.
fn hatch(p: &egui::Painter, paths: &[Vec<Pos2>], color: Ink) {
    let clip = p.clip_rect();
    let mut d = clip.top() - clip.right();
    while d < clip.bottom() - clip.left() {
        let mut xs = vec![];
        for line in paths {
            for seg in line.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let (u, v) = (a.y - a.x, b.y - b.x);
                if (u > d) != (v > d) {
                    xs.push(a.x + (b.x - a.x) * (d - u) / (v - u))
                }
            }
        }
        xs.sort_by(f32::total_cmp);
        for pair in xs.chunks_exact(2) {
            p.line_segment(
                [
                    egui::pos2(pair[0], pair[0] + d),
                    egui::pos2(pair[1], pair[1] + d),
                ],
                (0.7, color),
            );
        }
        d += 10.;
    }
}
fn symbol(p: &egui::Painter, a: Pos2, f: &Object, r: f32, color: Ink) {
    p.circle_filled(a, r + 1.6, Ink::WHITE);
    p.circle_filled(a, r, color);
    let stroke = Stroke::new(1.35_f32, Ink::WHITE);
    let path = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| a + vec2(x, y)).collect(),
            stroke,
        ));
    };
    match f.tag("amenity") {
        "hospital" | "clinic" => {
            path(&[(-4., 0.), (4., 0.)]);
            path(&[(0., -4.), (0., 4.)]);
        }
        "school" | "college" | "university" => {
            path(&[(-5., -1.), (0., -3.), (5., -1.), (0., 1.), (-5., -1.)]);
            path(&[(-3., 0.), (-3., 2.), (0., 3.), (3., 2.), (3., 0.)]);
        }
        "library" => {
            path(&[
                (-4., -3.),
                (0., -2.),
                (4., -3.),
                (4., 2.),
                (0., 3.),
                (-4., 2.),
                (-4., -3.),
            ]);
            path(&[(0., -2.), (0., 3.)]);
        }
        "kindergarten" => {
            p.circle_stroke(a, 2., stroke);
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([a + d * 3.5, a + d * 5.], stroke);
            }
        }
        "community_centre" => path(&[
            (-4., 0.),
            (0., -4.),
            (4., 0.),
            (4., 4.),
            (-4., 4.),
            (-4., 0.),
        ]),
        _ => {
            p.circle_filled(a, r * 0.41, Ink::WHITE);
        }
    }
}
// Clip before dash generation so close-ups of regional boundaries stay bounded.
fn clipped(a: Pos2, b: Pos2, rect: Rect) -> Option<[Pos2; 2]> {
    let d = b - a;
    let (mut start, mut end) = (0f32, 1f32);
    for (v, w) in [
        (-d.x, a.x - rect.left()),
        (d.x, rect.right() - a.x),
        (-d.y, a.y - rect.top()),
        (d.y, rect.bottom() - a.y),
    ] {
        if v == 0. {
            if w < 0. {
                return None;
            }
        } else if v < 0. {
            start = start.max(w / v)
        } else {
            end = end.min(w / v)
        }
    }
    (start < end).then(|| [a + d * start, a + d * end])
}
impl Map {
    pub fn begin(&mut self, p: &egui::Painter, px: f32, overlays: &[Rect], active: bool) -> Frame {
        self.legend.clear();
        self.level = match 1. / px {
            m if m > 100. => "Region",
            m if m > 25. => "Territory",
            m if m > 6. => "Settlement",
            m if m > 1.5 => "City",
            m if m > 0.35 => "District",
            m if m > 0.09 => "Architecture",
            _ => "Street",
        };
        let click = p
            .ctx()
            .input(|i| {
                i.pointer
                    .primary_clicked()
                    .then(|| i.pointer.interact_pos())
                    .flatten()
            })
            .filter(|q| {
                active
                    && p.clip_rect().contains(*q)
                    && !overlays.iter().any(|r| r.contains(*q))
                    && !p.ctx().is_pointer_over_area()
            });
        Frame {
            click,
            reserved: overlays.to_vec(),
            ..default()
        }
    }
    pub fn draw(
        &mut self,
        frame: &mut Frame,
        p: &egui::Painter,
        project: &impl Fn(Vec2) -> Pos2,
        px: f32,
        s: &Style,
        l: &Layer,
        link: &Link,
    ) {
        let opt = &link.map;
        let k = kind(&l.name);
        let color = opt.paint(s, k);
        let pen = opt.pens.get(&s.id).cloned().unwrap_or_else(|| Pen::new(k));
        let filter = opt.filter.trim().to_lowercase();
        let highlight = opt.highlight.trim().to_lowercase();
        let mut drawn = false;
        let origin = project(Vec2::ZERO);
        let world = |q: Pos2| {
            let v = (q - origin) / px;
            egui::pos2(v.x, v.y)
        };
        let clip = p.clip_rect().expand(10.);
        let window = Rect::from_two_pos(world(clip.min), world(clip.max));
        for &id in self.candidates(s.id, window).iter() {
            let f = &self.objects[id];
            if link.sources.contains_key(&f.key) {
                continue;
            }
            let bounds = Rect::from_two_pos(project(f.min), project(f.max));
            if !bounds.expand(10.).intersects(p.clip_rect())
                || !f.index.contains(&filter)
                || (opt.auto && !f.show(1. / px, k) && self.selected != Some(id))
            {
                continue;
            }
            drawn = true;
            let active = self.selected == Some(id);
            let ink = if active {
                Ink::from_rgb(105, 105, 255)
            } else if !highlight.is_empty() && f.index.contains(&highlight) {
                Ink::from_rgb(237, 48, 116)
            } else {
                color
            };
            let weight = match k {
                0 => match f.tag("highway") {
                    "motorway" | "trunk" => 4.5,
                    "primary" => 3.6,
                    "secondary" => 2.8,
                    _ => 2.1,
                },
                1 => 1.15,
                2 => 2.,
                3 => 0.7,
                6 => 1.6,
                _ => 1.,
            };
            let width = (weight * pen.width * (px * 5.).sqrt().clamp(0.7, 2.)
                + if active { 2. } else { 0. })
            .clamp(0.45, 22.);
            let mut anchor = bounds.center();
            let mut angle = 0.;
            let mut best = 0.;
            let mut rank = 1;
            for part in &f.parts {
                let paths: Vec<Vec<_>> = part
                    .paths
                    .iter()
                    .map(|line| {
                        let mut path = Vec::with_capacity(line.len());
                        for (i, q) in line.iter().copied().map(project).enumerate() {
                            // Retain every polygon index and both ends of each road.
                            if opt.auto
                                && part.tri.is_empty()
                                && i + 1 < line.len()
                                && path
                                    .last()
                                    .is_some_and(|last: &Pos2| last.distance_sq(q) < 0.64)
                            {
                                continue;
                            }
                            path.push(q);
                        }
                        path
                    })
                    .collect();
                if part.points {
                    anchor = paths[0][0];
                    rank = match f.tag("place") {
                        "city" => 6,
                        "town" => 5,
                        "village" => 4,
                        _ => 3,
                    };
                    let r = if f.tag("amenity").is_empty() {
                        rank as f32 + 1.
                    } else {
                        8.
                    };
                    symbol(p, anchor, f, r, ink);
                    frame
                        .reserved
                        .push(Rect::from_center_size(anchor, vec2(r * 2., r * 2.)));
                    if frame.click.is_some_and(|q| q.distance(anchor) < r + 4.) {
                        frame.hit = Some(id)
                    }
                    continue;
                }
                if !part.tri.is_empty() {
                    let mut mesh = egui::Mesh::default();
                    let alpha = if opt.theme == 5 && k == 3 {
                        1.
                    } else {
                        pen.fill as f32 / 255.
                    };
                    for &q in paths.iter().flatten() {
                        mesh.colored_vertex(q, ink.gamma_multiply(alpha));
                    }
                    mesh.indices.extend(part.tri.iter().map(|&i| i as u32));
                    p.add(Shape::mesh(mesh));
                    if pen.hatch {
                        hatch(p, &paths, ink)
                    }
                    if frame
                        .click
                        .is_some_and(|q| bounds.contains(q) && inside(q, &paths))
                    {
                        frame.hit = Some(id)
                    }
                }
                for line in paths {
                    let dashed = pen.dash || k == 7;
                    for seg in line.windows(2) {
                        let Some(seg) = clipped(seg[0], seg[1], p.clip_rect().expand(width)) else {
                            continue;
                        };
                        if dashed {
                            p.extend(Shape::dashed_line(&seg, (width, ink), 8., 5.));
                        }
                        let (a, b) = (seg[0], seg[1]);
                        if frame
                            .click
                            .is_some_and(|q| segment_distance(a, b, q) < width * 0.5 + 4.)
                        {
                            frame.hit = Some(id)
                        }
                        let d = b - a;
                        let mid = a + d * 0.5;
                        if part.tri.is_empty() && d.length() > best && p.clip_rect().contains(mid) {
                            best = d.length();
                            anchor = mid;
                            angle = if d.x < 0. { (-d).angle() } else { d.angle() };
                        }
                    }
                    if !dashed {
                        if k == 0 || k == 1 {
                            p.add(Shape::line(
                                line.clone(),
                                Stroke::new(width + 1.6, Ink::from_white_alpha(s.opacity)),
                            ));
                        }
                        if width > 1.5 {
                            for &q in [line.first().unwrap(), line.last().unwrap()] {
                                p.circle_filled(q, width * 0.5, ink);
                            }
                        }
                        p.add(Shape::line(line, Stroke::new(width, ink)));
                    }
                }
            }
            if s.opacity > 0
                && opt.labels
                && pen.labels
                && !f.name.is_empty()
                && (rank > 1
                    || bounds.width().max(bounds.height()) > 80.
                    || active
                    || opt.offset.contains_key(&id))
            {
                frame.labels.push(Label {
                    anchor,
                    text: f.name.clone(),
                    priority: if active { 7 } else { rank },
                    angle,
                    offset: opt.offset.get(&id).copied().unwrap_or_default().into(),
                    color: ink,
                });
            }
        }
        if drawn {
            self.legend.push((l.name.clone(), color))
        }
    }
    pub fn finish(&mut self, mut frame: Frame, p: &egui::Painter) {
        if frame.click.is_some() {
            self.selected = frame.hit
        }
        frame
            .labels
            .sort_by_key(|l| std::cmp::Reverse((l.offset != egui::Vec2::ZERO, l.priority)));
        let mut used = HashSet::new();
        for l in frame.labels {
            if used.contains(&l.text) && l.offset == egui::Vec2::ZERO {
                continue;
            }
            let size = if l.priority == 1 {
                11.
            } else {
                10. + l.priority as f32
            };
            let g = p.layout_no_wrap(
                l.text.clone(),
                egui::FontId::proportional(size),
                Ink::from_rgb(41, 40, 52),
            );
            let d = egui::Vec2::angled(l.angle);
            let normal = vec2(-d.y, d.x);
            let half = (d.abs() * g.size().x + normal.abs() * g.size().y) * 0.5;
            let manual = l.offset != egui::Vec2::ZERO;
            let delta = if manual {
                l.offset
            } else if l.priority == 1 {
                -normal * 10.
            } else {
                vec2(half.x + 11., 0.)
            };
            let mid = l.anchor + delta;
            let r = Rect::from_center_size(mid, half * 2.).expand(2.);
            if !p.clip_rect().contains_rect(r)
                || (!manual && frame.reserved.iter().any(|b| r.intersects(*b)))
            {
                continue;
            }
            frame.reserved.push(r.expand(3.));
            used.insert(l.text);
            if manual {
                p.line_segment([l.anchor, mid], (1., l.color));
            }
            if l.angle == 0. {
                p.rect_filled(r, 2., Ink::from_white_alpha(230));
            }
            let pos = mid - (d * g.size().x + normal * g.size().y) * 0.5;
            p.add(egui::epaint::TextShape::new(pos, g, Ink::BLACK).with_angle(l.angle));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn courtyard_hit_and_net_area() {
        let v = json!({"geometry":{"type":"Polygon","coordinates":[[[0,0],[0.001,0],[0.001,0.001],[0,0.001],[0,0]],[[0.00025,0.00025],[0.00075,0.00025],[0.00075,0.00075],[0.00025,0.00075],[0.00025,0.00025]]]}});
        let f = Object::read(&v, 0, [0., 0.]).unwrap();
        assert!((f.area - 111.32 * 111.132 * 0.75).abs() < 0.1);
        let paths = f.parts[0]
            .paths
            .iter()
            .map(|line| line.iter().map(|p| egui::pos2(p.x, p.y)).collect())
            .collect::<Vec<_>>();
        assert!(!inside(egui::pos2(55., -55.), &paths));
        assert!(inside(egui::pos2(10., -10.), &paths));
        assert_eq!(f.parts[0].tri.len(), 24);
    }
    #[test]
    fn legacy_tags_and_street_lod() {
        let v = json!({"properties":{"name":"Мира","tags":"{\"highway\":\"service\"}"},"geometry":{"type":"LineString","coordinates":[[47,53],[47,53.001]]}});
        let f = Object::read(&v, 2, [53., 47.]).unwrap();
        assert_eq!(f.tag("highway"), "service");
        assert!(f.index.contains("мира"));
        assert!(f.show(1., 1) && !f.show(8., 1));
        assert!((f.length - 111.132).abs() < 0.01);
    }
    #[test]
    fn editing_snaps_to_visible_reference_geometry_only() {
        let mut browser = Browser::default();
        browser.catalog=Some(Arc::new(serde_json::from_value(json!({"version":1,"origin":[0,0],"size":2000,
            "layers":[{"name":"Main roads","bounds":[0,0,1,1],"count":1,"raster":false,"tiles":[]}],"places":[]})).unwrap()));
        browser.pixels_per_meter = 1.;
        browser.set_editing(true);
        browser.snap_gis = true;
        let f = Object::read(
            &json!({"geometry":{"type":"LineString","coordinates":[[0,0],[0.001,0]]}}),
            0,
            [0., 0.],
        )
        .unwrap();
        let key = f.key;
        browser.vectors.objects.push(f);
        browser.vectors.by_layer.insert(0, vec![0]);
        let mut link = Link::default();
        link.styles.push(Style {
            id: 0,
            visible: true,
            opacity: 255,
            color: [0; 3],
        });
        let p = Vec2::new(12., 2.);
        assert!(browser.snap(&link, p, 3.).distance(Vec2::new(12., 0.)) < 0.001);
        assert_eq!(browser.snap(&link, Vec2::new(-1., 1.), 3.), Vec2::ZERO);
        link.styles[0].visible = false;
        assert_eq!(browser.snap(&link, p, 3.), p);
        link.styles[0].visible = true;
        link.sources.insert(key, vec![1]);
        assert_eq!(browser.snap(&link, p, 3.), p);
    }
    #[test]
    fn indexed_window_preserves_order_and_crossing_lines() {
        let mut map = Map::default();
        let mut entries = Vec::new();
        for i in 0..10000 {
            let x = (i % 100) as f32;
            let y = (i / 100) as f32;
            entries.push(GeomWithData::new(
                Rectangle::from_corners([x, y], [x + 0.5, y + 0.5]),
                i,
            ));
        }
        entries.push(GeomWithData::new(
            Rectangle::from_corners([-5., 20.2], [150., 20.2]),
            10000,
        ));
        map.index.insert(1, RTree::bulk_load(entries));
        map.by_layer.insert(1, (0..10001).collect());
        let window = Rect::from_two_pos(egui::pos2(5.2, 20.1), egui::pos2(6.1, 20.4));
        assert_eq!(&*map.candidates(1, window), &[2005, 2006, 10000]);
        assert_eq!(map.candidates(1, Rect::EVERYTHING).len(), 10001);
        assert!(map.candidates(2, window).is_empty());
    }
    #[test]
    fn clip_for_extreme_zoom() {
        let r = Rect::from_min_max(Pos2::ZERO, egui::pos2(500., 500.));
        let [a, b] = clipped(egui::pos2(-1e6, 50.), egui::pos2(1e6, 50.), r).unwrap();
        assert!((a.distance(b) - 500.).abs() < 1.);
        assert!(clipped(egui::pos2(0., -50.), egui::pos2(10., -50.), r).is_none());
    }
    #[test]
    fn cartography_roundtrip() {
        let mut opts = Options::default();
        opts.offset.insert(41, [12., 24.]);
        opts.pens.insert(3, Pen::new(6));
        opts.theme = 2;
        let restored: Options =
            serde_json::from_slice(&serde_json::to_vec(&opts).unwrap()).unwrap();
        assert!(opts == restored);
    }
}

impl Map {
    // Reference strokes only. These objects must never enter street quantities or history.
    pub fn site_reference(
        &self,
        c: &Catalog,
        state: &crate::ImportState,
        orbit: &Orbit,
        screen_height: f32,
        gizmos: &mut Gizmos,
    ) {
        let center = orbit.target.xz();
        let radius = (orbit.distance * 1.6).clamp(120., 300000.);
        let mpp = orbit.distance * 0.83 / screen_height;
        let stride = (mpp * 2.).clamp(5., 500.);
        let window = Rect::from_center_size(
            egui::pos2(center.x, center.y),
            vec2(radius * 2., radius * 2.),
        );
        let height = |p: Vec2| {
            state
                .terrain
                .height(p, state.origin)
                .map(|h| Vec3::new(p.x, h + 0.35, p.y))
        };
        let opt = &state.link.map;
        let filter = opt.filter.trim().to_lowercase();
        let mut budget = 20000;
        for style in state
            .link
            .styles
            .iter()
            .filter(|s| s.visible && s.opacity > 0)
        {
            let ids = self.candidates(style.id, window);
            let k = kind(&c.layers[style.id].name);
            let ink = opt.paint(style, k);
            let [r, g, b, a] = ink.to_srgba_unmultiplied();
            let color = Color::srgba_u8(r, g, b, a);
            for &id in ids.iter() {
                let obj = &self.objects[id];
                if (opt.auto && !obj.show(mpp, k) && self.selected != Some(id))
                    || state.link.sources.contains_key(&obj.key)
                {
                    continue;
                }
                if (center - center.clamp(obj.min, obj.max))
                    .abs()
                    .max_element()
                    > radius
                    || !obj.index.contains(&filter)
                {
                    continue;
                }
                for part in &obj.parts {
                    for line in &part.paths {
                        if part.points {
                            if let Some(q) = height(line[0]) {
                                gizmos.line(q, q + Vec3::Y * 8., color);
                                budget -= 1;
                                if budget == 0 {
                                    return;
                                }
                            }
                        }
                        for w in line.windows(2) {
                            let Some([a, b]) = clipped(
                                egui::pos2(w[0].x, w[0].y),
                                egui::pos2(w[1].x, w[1].y),
                                window,
                            ) else {
                                continue;
                            };
                            let (a, b) = (Vec2::new(a.x, a.y), Vec2::new(b.x, b.y));
                            let steps = if state.terrain.has_grid() {
                                (a.distance(b) / stride).ceil().max(1.) as usize
                            } else {
                                1
                            };
                            let mut prev = height(a);
                            for i in 1..=steps {
                                let next = height(a.lerp(b, i as f32 / steps as f32));
                                if let (Some(u), Some(v)) = (prev, next) {
                                    gizmos.line(u, v, color);
                                }
                                prev = next;
                                budget -= 1;
                                if budget == 0 {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Browser {
    pub fn handle_radius(&self) -> f32 {
        (8. / self.pixels_per_meter.max(0.001)).clamp(0.2, 150.)
    }

    pub fn snap(&self, link: &Link, point: Vec2, tolerance: f32) -> Vec2 {
        let Some(catalog) = self
            .catalog
            .as_ref()
            .filter(|_| self.snap_gis && self.editing)
        else {
            return point;
        };
        let filter = link.map.filter.trim().to_lowercase();
        let mut nearest = point;
        let mut best = tolerance.min(self.handle_radius()).powi(2);
        for style in link.styles.iter().filter(|s| s.visible && s.opacity > 0) {
            let query = Rect::from_center_size(
                egui::pos2(point.x, point.y),
                vec2(2. * tolerance, 2. * tolerance),
            );
            let ids = self.vectors.candidates(style.id, query);
            let k = kind(&catalog.layers[style.id].name);
            for &id in ids.iter() {
                let f = &self.vectors.objects[id];
                if point.distance_squared(point.clamp(f.min, f.max)) > best
                    || link.sources.contains_key(&f.key)
                    || !f.index.contains(&filter)
                    || (link.map.auto
                        && !f.show(1. / self.pixels_per_meter, k)
                        && self.vectors.selected != Some(id))
                {
                    continue;
                }
                for path in f.parts.iter().flat_map(|part| &part.paths) {
                    let vertices = path.iter().copied();
                    let edges = path
                        .windows(2)
                        .map(|w| crate::streets::closest(point, w[0], w[1]));
                    for candidate in vertices.chain(edges) {
                        let d = point.distance_squared(candidate);
                        if d < best {
                            best = d;
                            nearest = candidate;
                        }
                    }
                }
            }
        }
        nearest
    }
}
