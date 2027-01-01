//! Cartographic representation of the editor's live project.
//! The camera stays orthographic while the map is visible. All distances are
//! measured in logical pixels so HiDPI and normal displays agree.
use super::*;
use egui::{Color32 as Ink, Pos2, Stroke};
use geo::{Centroid, InteriorPoint};
#[path = "cartography.rs"]
mod cartography;
pub use cartography::Theme as MapTheme;
pub use cartography::MapStyle;
use cartography::{Labels, Theme};
use super::districts::{display_lod as lod,projected_cache::{ProjectedLayer,ViewKey}};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Scale {
    #[default]
    Street,
    District,
    Plan,
}
impl Scale {
    pub fn label(self) -> &'static str {
        match self {
            Self::Street => "Улица",
            Self::District => "Район",
            Self::Plan => "План 2D",
        }
    }
    fn next(self, mpp: f32) -> Self {
        // Different entry and exit thresholds avoid flicker during wheel zoom.
        if mpp >= 1.15 || (self == Self::Plan && mpp > 0.92) {
            Self::Plan
        } else if mpp >= 0.36 || (self != Self::Street && mpp > 0.28) {
            Self::District
        } else {
            Self::Street
        }
    }
}
#[derive(Resource, Default)]
pub struct Atlas {
    pub base:crate::basemap::Base,
    pub browser: crate::territory::Browser,
    transition: MapTransition,
    pub desk: Desk,
    pub previous: Desk,
    pub style: MapStyle,
    pub access: super::access::Access,
    pub scale: Scale,
    pub locked: Option<Scale>,
    cache: Vec<AreaFill>,
    pub(crate) district_cache:super::districts::RenderCache,
    pub(crate) district_draw_current:bool,
    road_map:RoadMapCache,
    area_screen:Option<(AreaView,egui::Mesh)>,
    last_wide_view:Option<ViewKey>,
    contour_screen:Option<((u64,Option<[f64;2]>,u16),ViewKey,ProjectedLayer)>,
    anchors: Vec<(usize, Vec2, f64)>,
    contours: Vec<[Vec2; 2]>,
    contour_key: Option<(u64, Option<[f64; 2]>,u16)>,
    relief:crate::terrain::relief::Relief,
}
// Runtime-only road envelope/class/length index, preserving source order and exact paths.
#[derive(Clone,Copy)]
struct RoadBox{index:usize,lo:[f32;2],hi:[f32;2]}
impl rstar::RTreeObject for RoadBox{type Envelope=rstar::AABB<[f32;2]>;fn envelope(&self)->Self::Envelope{rstar::AABB::from_corners(self.lo,self.hi)}}
#[derive(Default)]
struct RoadMapCache{key:Option<(u64,u64,usize)>,tree:rstar::RTree<RoadBox>,lengths:Vec<f32>,widths:Vec<f32>,sources_key:Option<(u64,u64,u64,u64)>,existing:std::collections::HashSet<u64>,bucket:Option<i32>,paths:Vec<Option<Vec<Vec2>>>,screen:Option<(RoadView,ProjectedLayer)>}
#[derive(Clone,PartialEq)]struct AreaView{view:ViewKey,theme:Theme,desk:Desk,mask:u8,revision:u64,hidden:Vec<u64>}
#[derive(Clone,PartialEq)]struct RoadView{view:ViewKey,theme:Theme,desk:Desk,mask:u8,model_revision:u64,street_revision:u64,source_key:Option<(u64,u64,u64,u64)>,selected:Option<usize>,hidden:Vec<u64>}
impl RoadMapCache{
    fn ensure(&mut self,streets:&StreetEditor,model_rev:u64,editing:bool){let key=(streets.revision,model_rev,streets.streets.len());if self.key==Some(key)&&!streets.dirty&&!editing{return}self.key=Some(key);self.bucket=None;self.paths.clear();self.screen=None;self.lengths=streets.streets.iter().map(|s|s.points.windows(2).map(|w|w[0].distance(w[1])).sum()).collect();self.widths=streets.streets.iter().map(|s|s.profile.total()).collect();self.tree=rstar::RTree::bulk_load(streets.streets.iter().enumerate().filter_map(|(index,s)|{let first=*s.points.first()?;let(lo,hi)=s.points.iter().fold((first,first),|(lo,hi),&q|(lo.min(q),hi.max(q)));Some(RoadBox{index,lo:lo.to_array(),hi:hi.to_array()})}).collect());}
    fn visible(&self,min:Vec2,max:Vec2,px:f32)->Vec<usize>{let pad=Vec2::splat(12./px.max(1e-9));let mut ids=self.tree.locate_in_envelope_intersecting(&rstar::AABB::from_corners((min-pad).to_array(),(max+pad).to_array())).map(|x|x.index).collect::<Vec<_>>();ids.sort_unstable();ids}
    fn lod_path<'a>(&'a mut self,streets:&'a StreetEditor,i:usize,px:f32)->&'a [Vec2]{let bucket=lod::bucket(px);if bucket.is_none()||streets.selected==Some(i){return &streets.streets[i].points}if self.bucket!=bucket||self.paths.len()!=streets.streets.len(){self.bucket=bucket;self.paths=(0..streets.streets.len()).map(|_|None).collect();}if self.paths[i].is_none(){self.paths[i]=Some(lod::simplify_open(&streets.streets[i].points,lod::epsilon(bucket.unwrap())));}self.paths[i].as_deref().unwrap()}
    fn existing(&mut self,streets:&StreetEditor,plan:&Planning,import:&ImportState){let key=(streets.revision,plan.model_revision,import.terrain_revision,import.link.history_hint());if self.sources_key!=Some(key)||streets.dirty{self.existing=import.link.existing_ids();self.sources_key=Some(key);self.screen=None;}}
}
#[derive(Default)]
struct MapTransition {
    snapshot: Vec<egui::epaint::ClippedShape>,
    started: Option<std::time::Instant>,
    snapshot_key:Option<TransitionView>,
}
#[derive(Clone,PartialEq)]struct TransitionView{view:ViewKey,model:u64,district:u64,street:u64,terrain:u64,link:u64,theme:Theme,mask:u8,selected:Option<usize>,district_open:bool,hidden:Vec<u64>}
impl MapTransition {
    fn show(&mut self, ctx: &egui::Context, pending: bool) {
        if self.snapshot.is_empty() {
            return;
        }
        let start = self.started.get_or_insert_with(|| {
            crate::rendering::arm_scene();
            std::time::Instant::now()
        });
        if (crate::rendering::scene_ready() && !pending) || start.elapsed().as_secs_f32() > 6. {
            *self = Self::default();
            return;
        }
        let clip = ctx.available_rect();
        let p = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        p.rect_filled(clip, 0., PAPER);
        ctx.graphics_mut(|g| {
            let list = g.entry(p.layer_id());
            for shape in &self.snapshot {
                list.add(shape.clip_rect.intersect(clip), shape.shape.clone());
            }
        });
        let badge = egui::Rect::from_center_size(
            clip.center_top() + egui::vec2(0., 32.),
            egui::vec2(150., 28.),
        );
        p.rect_filled(badge, 6., Ink::from_gray(32));
        p.text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            "Подготовка 3D…",
            egui::FontId::proportional(13.),
            Ink::WHITE,
        );
        ctx.request_repaint();
    }
}
#[derive(Component)]
pub struct Massing;
#[derive(Component)]
pub struct StreetDetail;

const PAPER: Ink = Ink::WHITE;
const INK: Ink = Ink::from_rgb(56, 53, 88);
const ACCENT: Ink = Ink::from_rgb(199, 40, 112);
const USES: [(LandUse, Ink); 6] = [
    (LandUse::Residential, Ink::from_rgb(255, 215, 119)),
    (LandUse::Mixed, Ink::from_rgb(248, 156, 129)),
    (LandUse::Commercial, Ink::from_rgb(150, 198, 226)),
    (LandUse::Industrial, Ink::from_rgb(193, 183, 224)),
    (LandUse::Park, Ink::from_rgb(166, 213, 167)),
    (LandUse::Public, Ink::from_rgb(232, 137, 180)),
];

struct AreaFill {
    points: Vec<Vec2>,
    triangles: Vec<u32>,
    lo: Vec2,
    hi: Vec2,
    ink: Ink,
    bit: u8,
    zone: Option<usize>,
    object_id:Option<u64>,
}
impl AreaFill {
    fn new(p: &Polygon<f64>, ink: Ink, bit: u8) -> Option<Self> {
        let (lo, hi) = bounds(p)?;
        let mut points = ring_points(p.exterior());
        let mut holes = Vec::new();
        for r in p.interiors() {
            holes.push(points.len());
            points.extend(ring_points(r));
        }
        let xy = points
            .iter()
            .flat_map(|p| [p.x as f64, p.y as f64])
            .collect::<Vec<_>>();
        let triangles = earcutr::earcut(&xy, &holes, 2)
            .ok()?
            .into_iter()
            .map(|i| i as u32)
            .collect();
        Some(Self {
            points,
            triangles,
            lo,
            hi,
            ink,
            bit,
            zone: None,
            object_id:None,
        })
    }
}
impl Atlas {
    pub fn switching_view(&self) -> bool {
        self.transition.started.is_some()
    }
    pub fn map(&self) -> bool {
        self.scale == Scale::Plan
    }
    pub fn set_theme(&mut self, t: MapTheme) {
        self.style.theme = t;
    }
    pub fn map_tools(&mut self, ui: &mut egui::Ui) {
        self.style.controls(ui);
        ui.separator();
    }
    pub fn edit_context(&self)->Desk{
        if self.access.open || self.desk==Desk::Analytics {Desk::Streets}
        else if self.desk==Desk::Map {self.previous}
        else {self.desk}
    }
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        let label = self.locked.map_or_else(
            || format!("Авто · {}", self.scale.label()),
            |s| s.label().into(),
        );
        egui::ComboBox::from_id_salt("drawing_scale")
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.locked, None, "По масштабу");
                for s in [Scale::Street, Scale::District, Scale::Plan] {
                    ui.selectable_value(&mut self.locked, Some(s), s.label());
                }
            })
            .response
            .on_hover_text("Закрепить стиль или менять его по масштабу");
    }
    pub fn update(&mut self, distance: f32, height: f32, editing_terrain: bool) {
        self.scale = if editing_terrain {
            Scale::Street
        } else {
            self.locked
                .unwrap_or_else(|| self.scale.next(distance * 0.83 / height.max(1.)))
        };
    }
    // Called after regeneration, never on a camera-only change.
    pub fn rebuild(&mut self, plan: &Planning, visual: &VisualSettings) {
        self.access.stale = true;
        self.area_screen=None;
        self.cache.clear();
        self.anchors.clear();
        for i in generator::order(&plan.zones).into_iter().rev() {
            let z=&plan.zones[i];
            let ink = USES
                .iter()
                .find(|(kind, _)| *kind == z.spec.use_type)
                .unwrap()
                .1;
            let shape = poly(&z.poly);
            if let Some(q) = shape
                .centroid()
                .filter(|q| shape.contains(q))
                .or_else(|| shape.interior_point())
            {
                self.anchors.push((
                    i,
                    Vec2::new(q.x() as f32, q.y() as f32),
                    shape.unsigned_area(),
                ));
            }
            if let Some(mut area) = AreaFill::new(&shape, ink, 2) {
                area.zone = Some(i);area.object_id=Some(z.id);
                self.cache.push(area);
            }
        }
        for (i,lot) in plan.parking.iter().enumerate() {
            self.cache.extend(AreaFill::new(&poly(lot),Ink::from_rgb(215,218,226),2).map(|mut a|{a.object_id=plan.parking_ids.get(i).copied();a}));
        }
        for b in &plan.buildings {
            let spec = plan.building_overrides.get(&b.key);
            let proposal = spec.and_then(|s| s.proposal).unwrap_or(!b.imported);
            let usage = spec
                .and_then(|s| s.floors.first())
                .copied()
                .unwrap_or(b.kind);
            self.cache.extend(AreaFill::new(
                &b.footprint,
                if let Some([r, g, b]) = visual.drawing().solid(proposal, usage, visual.accent) {
                    Ink::from_rgb(r, g, b)
                } else if !proposal {
                    Ink::from_rgb(176, 181, 189)
                } else {
                    Ink::from_rgb(95, 94, 121)
                },
                4,
            ).map(|mut a|{a.object_id=plan.building_ids.get(&b.key).copied();a}));
        }
    }
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        orbit: &Orbit,
        plan: &Planning,
        streets: &StreetEditor,
        import: &ImportState,
        overlays: &[egui::Rect],
    ) {
        let _map_timer=crate::performance::map_timer();self.district_draw_current=false;
        if !self.map() {
            if !import.publishing { self.base.scene(ctx,import.origin,orbit.target.xz(),orbit.distance); }
            if import.link.attached() {
                self.transition.show(ctx, self.browser.geometry_pending());
            } else {
                self.transition = default();
            }
            return;
        }
        self.transition.started = None;
        let shape_start = ctx.graphics(|g| {
            g.get(egui::LayerId::background())
                .map_or(0, |l| l.next_idx().0)
        });
        let screen = ctx.screen_rect();
        let clip = ctx.available_rect();
        let paint = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        paint.rect_filled(clip, 0., PAPER);
        let px = screen.height() / (orbit.distance * 0.83);
        let project = |p: Vec2| {
            let v = (p - orbit.target.xz()) * px;
            screen.center() + egui::vec2(v.x, v.y)
        };
        if !import.publishing{self.base.draw(&paint,import.origin,px,project);}
        let (mode,opacity,interval)=import.link.relief();
        {
        self.relief.draw(&paint,import,mode,opacity,project);
        self.browser.paint(&paint,&import.link,import.origin,px,project,overlays,self.desk==Desk::Territory&&!plan.district_ui.open);
        if self.desk==Desk::Territory&&!plan.district_ui.open{self.browser.draw_sites(&paint,&import.link,orbit,project);}
        }
        let theme = self.style.theme;
        let analysis = matches!(theme, Theme::Density | Theme::Green);
        let visible = |bit| plan.layer_mask & bit != 0;
        let key = (import.terrain_revision, import.origin, interval);
        if self.contour_key != Some(key) {
            self.contours = import.terrain.contours_at(import.origin,interval);
            self.contour_key = Some(key);
        }
        let min = orbit.target.xz()
            + Vec2::new(
                clip.left() - screen.center().x,
                clip.top() - screen.center().y,
            ) / px;
        let max = min + Vec2::new(clip.width(), clip.height()) / px;
        let wide=lod::bucket(px).is_some();let view_key=ViewKey::new(&paint,project,px,min,max);let settled=wide&&self.last_wide_view.as_ref()==Some(&view_key);self.last_wide_view=wide.then(||view_key.clone());
        if visible(8) && interval!=u16::MAX {
            let reused=wide&&self.contour_screen.as_ref().is_some_and(|(k,v,layer)|*k==key&&*v==view_key&&layer.replay(&paint));
            if !reused{self.contour_screen=None;let capture=settled.then(||ProjectedLayer::start(&paint));
            for pair in &self.contours {
                let segment = pair.map(project);
                if egui::Rect::from_two_pos(segment[0], segment[1]).intersects(clip) {
                    paint
                        .line_segment(segment, Stroke::new(0.85_f32, Ink::from_rgb(214,221,202)));
                }
            }
            if let Some(start)=capture{let layer=ProjectedLayer::capture(&paint,start);layer.draw_initial(&paint);if layer.storable(){self.contour_screen=Some((key,view_key.clone(),layer));}}
            }
        }
        let road_ids=if visible(1){self.road_map.ensure(streets,plan.model_revision,streets.tool==Tool::Vertex&&ctx.input(|i|i.pointer.primary_down()));self.road_map.visible(min,max,px)}else{vec![]};
        // Exact native per-object visibility is part of both screen cache keys;
        // an edit within this frame cannot replay a stale geometry layer.
        let hidden:Vec<u64>=plan.layers.member.keys().copied().filter(|id|!plan.layers.visible(*id)).collect();
        let area_key=AreaView{view:view_key.clone(),theme,desk:self.desk,mask:plan.layer_mask,revision:plan.model_revision,hidden:hidden.clone()};
        let reused=wide&&self.area_screen.as_ref().is_some_and(|(k,m)|{if *k==area_key{paint.add(egui::Shape::mesh(m.clone()));true}else{false}});
        if !reused{self.area_screen=None;let mut mesh = egui::Mesh::default();
        for area in &self.cache {
            if !visible(area.bit)||area.object_id.is_some_and(|id|!plan.layers.visible(id)) {
                continue;
            }
            let rect = egui::Rect::from_two_pos(project(area.lo), project(area.hi));
            if !clip.intersects(rect) || rect.area() < 3. {
                continue;
            }
            let offset = mesh.vertices.len() as u32;
            let color = match area.zone {
                Some(i) => theme.zone(area.ink, plan.metrics.zones.get(i)),
                None if theme == Theme::Figure => {
                    if area.bit == 4 {
                        INK
                    } else {
                        PAPER
                    }
                }
                None if analysis && area.bit == 4 => Ink::from_black_alpha(38),
                None => area.ink,
            };

            for &p in &area.points {
                mesh.colored_vertex(project(p), color);
            }
            mesh.indices
                .extend(area.triangles.iter().map(|i| i + offset));
        }
        if settled&&mesh.vertices.len()<=1_500_000{self.area_screen=Some((area_key,mesh.clone()));}
        paint.add(egui::Shape::mesh(mesh));}
        let path = |pts: &[Vec2], width: f32, ink: Ink, closed: bool| {
            if pts.len() < 2 {
                return;
            }
            let (lo, hi) = pts
                .iter()
                .fold((pts[0], pts[0]), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            if hi.cmplt(min).any() || lo.cmpgt(max).any() {
                return;
            }
            let mut line: Vec<Pos2> = pts.iter().copied().map(project).collect();

            if closed {
                line.push(line[0]);
            }
            paint.add(egui::Shape::line(line, Stroke::new(width, ink)));
        };
        if plan.precision.open{
            let mut ruler=plan.precision.ruler.clone();
            if plan.precision.measuring{ruler.extend(plan.hover);}
            path(&ruler,2.5,Ink::from_rgb(240,110,15),false);
        }
        if visible(2) {
            {for (zi,z) in plan.zones.iter().enumerate() {
                if !plan.layers.visible(z.id){continue}
                if let Some(m)=plan.metrics.zones.get(zi){
                    for line in &m.paths{
                        path(line,1.5,Ink::from_rgb(146,99,65),false);
                        paint.circle_filled(project(line[0]),2.1,Ink::from_rgb(146,99,65));
                    }
                    for lot in &m.parcels {path(lot,0.8,Ink::from_black_alpha(95),true);}
                }
                if theme == Theme::Land && z.spec.use_type == LandUse::Park {
                    hatch(
                        &paint,
                        &z.poly.iter().copied().map(project).collect::<Vec<_>>(),
                    );
                }
                path(&z.poly, 1., PAPER, true);
            }
            }
            if plan.layers.visible(plan.boundary_id){path(&plan.boundary, 1.8, ACCENT, true);}
        }
        if visible(1) {
            if self.desk==Desk::Territory{self.road_map.existing(streets,plan,import);}
            let road_view=RoadView{view:view_key.clone(),theme,desk:self.desk,mask:plan.layer_mask,model_revision:plan.model_revision,street_revision:streets.revision,source_key:self.road_map.sources_key,selected:streets.selected,hidden:hidden.clone()};
            let reused=wide&&self.road_map.screen.as_ref().is_some_and(|(k,layer)|*k==road_view&&layer.replay(&paint));
            if !reused{self.road_map.screen=None;let capture=settled.then(||ProjectedLayer::start(&paint));
            let mut by_class:[Vec<usize>;5]=std::array::from_fn(|_|vec![]);for &i in &road_ids{let s=&streets.streets[i];if plan.layers.visible(s.id){by_class[s.profile.road_class as usize].push(i);}}
            // Draw casings before centre lines, in order of importance and original feature order.
            for (class, weight, ink) in [
                (RoadClass::Access, 0.8, Ink::from_gray(181)),
                (RoadClass::Local, 1.4, Ink::from_rgb(133, 139, 160)),
                (RoadClass::Collector, 2.7, Ink::from_rgb(93, 92, 139)),
                (RoadClass::Arterial, 4.4, INK),
                (RoadClass::Expressway, 6., Ink::from_rgb(55, 69, 123)),
            ] {
                for casing in [true, false] {
                    for &i in &by_class[class as usize] {
                        let road=&streets.streets[i];if road.points.len()<2{continue;}
                        let w = (self.road_map.widths[i] * px * 0.38).clamp(weight, weight * 3.);
                        let ink_for_road=if self.desk==Desk::Territory{self.road_map.existing.contains(&road.id)}else{true};
                        let points=self.road_map.lod_path(streets,i,px);
                        paint.add(egui::Shape::line(points.iter().copied().map(project).collect(),Stroke::new(
                            if casing { w + 2. } else { w },
                            if casing {
                                PAPER
                            } else if theme == Theme::Figure {
                                Ink::from_gray(211)
                            } else if analysis {
                                Ink::from_gray(160)
                            } else if self.desk==Desk::Territory && !ink_for_road{
                                Ink::from_rgb(105,105,255)
                            } else if road.profile.rail > 0 {
                                ACCENT
                            } else {
                                ink
                            },
                        )));
                    }
                }
            }
            if let Some(start)=capture{let layer=ProjectedLayer::capture(&paint,start);layer.draw_initial(&paint);if layer.storable(){self.road_map.screen=Some((road_view,layer));}}
            }
        }
        if visible(1) {
            for s in &plan.structures {
                if !plan.layers.visible(s.id){continue}
                if s.kind != PlanTool::Tunnel || plan.show_tunnels {
                    if s.raised(){
                        for (a,b) in [(s.a,s.a.lerp(s.b,0.35)),(s.b,s.a.lerp(s.b,0.65))]{
                            path(&[a,b],6.,PAPER,false);
                            path(&[a,b],3.,INK,false);
                            paint.circle_filled(project(b),3.5,Ink::from_rgb(207,77,39));
                        }
                        continue
                    }
                    path(&[s.a, s.b], 6., PAPER, false);
                    path(
                        &[s.a, s.b],
                        3.,
                        if s.kind == PlanTool::Tunnel {
                            Ink::GRAY
                        } else {
                            INK
                        },
                        false,
                    );
                }
            }
        }
        let transport=self.desk==Desk::Analytics && plan.stats_tab>=3;
        let legend=if transport{plan.analysis.legend()}else{vec![]};
        let mut rows = Vec::new();
        if visible(2) {
            if analysis {
                rows.extend(theme.legend());
            } else if theme == Theme::Land {
                for (kind, ink) in USES {
                    if plan.zones.iter().any(|z| z.spec.use_type == kind) {
                        rows.push((kind.name(), ink));
                    }
                }
            }
        }
        if theme == Theme::Figure && visible(4) {
            rows.push(("Здания", INK));
        }
        if visible(1) {
            if !plan.stops.is_empty()
                && !self.style.hide_icons
                && theme != Theme::Figure
                && !self.access.open
            {
                rows.push(("Остановка ОТ", ACCENT));
            }
        }
        if visible(1) {
            rows.push((
                "Дорожная сеть",
                if theme == Theme::Figure {
                    Ink::from_gray(211)
                } else if analysis {
                    Ink::from_gray(160)
                } else {
                    INK
                },
            ));
        }
        if self.desk==Desk::Territory {rows=self.browser.legend(&import.link);let mut key=self.district_cache.legend(plan);if !key.is_empty(){key.extend(rows.into_iter().take(4));key.truncate(((clip.height()-115.)/20.).max(1.) as usize);rows=key;}}
        if transport{rows=legend.iter().map(|(label,c)|(label.as_str(),*c)).collect();}
        if wide{let limit=((clip.height()-115.)/20.).max(2.) as usize;rows.truncate(limit.saturating_sub(1));rows.push(("Обзор · линии ≤0,45 px",ACCENT));}
        let panel = crate::design::free_corner(
            clip,
            egui::vec2(if self.desk==Desk::Territory{245.}else{150.}, 70. + rows.len() as f32 * 20.),
            overlays,
            false,
        );
        let mut reserved = overlays.to_vec();
        reserved.push(panel);
        let compass = crate::design::free_corner(clip, egui::vec2(40., 40.), &reserved, true);
        reserved.push(compass);
        if !self.access.open {
            let mut labels = Labels {
                paint: &paint,
                taken: reserved,
            };
            if visible(1) || visible(2) {
                if visible(1) && !self.style.hide_icons && theme != Theme::Figure {
                    for stop in &plan.stops {
                        if !plan.layers.visible(stop.id){continue}
                        labels.transit(project(stop.p), stop.mode);
                    }
                }
                for &(i, q, area) in self.anchors.iter().filter(|_|visible(2)) {
                    let p = project(q);
                    if area * (px as f64).powi(2) >= 1800. && clip.contains(p) {
                        if let Some(z) = plan.zones.get(i).filter(|z|plan.layers.visible(z.id)) {
                            labels.zone(p, &z.spec, &self.style, plan.metrics.zones.get(i));
                        }
                    }
                }
            }
            if visible(1) && !self.style.hide_roads {
                for &i in &road_ids {
                    let road=&streets.streets[i];if !plan.layers.visible(road.id){continue}
                    let major = matches!(
                        road.profile.road_class,
                        RoadClass::Collector | RoadClass::Arterial | RoadClass::Expressway
                    );
                    if px < if major { 0.52 } else { 1.4 } {
                        continue;
                    }
                    let segments = road.points.windows(2);
                    let length=self.road_map.lengths[i];
                    if length * px < 110. {
                        continue;
                    }
                    for fraction in [0.42, 0.68, 0.23] {
                        let mut dist = length * fraction;
                        let before = labels.taken.len();
                        for w in segments.clone() {
                            let len = w[0].distance(w[1]);
                            if len > 0. && dist <= len {
                                labels.label(
                                    project(w[0].lerp(w[1], dist / len)),
                                    road.name.clone(),
                                    true,
                                );
                                break;
                            }
                            dist -= len;
                        }
                        if labels.taken.len() > before {
                            break;
                        }
                    }
                }
            }
        }
        plan.outlines(streets,|points,closed|path(points,2.,ACCENT,closed));
        let selection = plan
            .drag
            .as_ref()
            .map(|(_, pts)| pts.clone())
            .unwrap_or_else(|| plan.vertices(streets));
        path(
            &selection,
            2.8,
            ACCENT,
            matches!(
                plan.selected,
                Some(Pick::Building(_) | Pick::Zone(_) | Pick::Parking(_) | Pick::Boundary)
            ),
        );
        if let [point] = selection.as_slice() {
            paint.circle_stroke(project(*point), 10., Stroke::new(2_f32, ACCENT));
        }
        if plan.tool == PlanTool::Vertex {
            for p in selection {
                paint.circle_filled(project(p), 4., ACCENT);
            }
        }
        let (mut draft, hover) = if plan.tool == PlanTool::None {
            (streets.draft.clone(), streets.hover)
        } else {
            (plan.draft.clone(), plan.hover)
        };
        if let Some(p) = hover.filter(|_| {
            !draft.is_empty() || !matches!(plan.tool, PlanTool::Select | PlanTool::Vertex)
        }) {
            draft.push(p);
        }
        if plan.tool == PlanTool::None
            && matches!(streets.tool, Tool::Curve | Tool::Ramp)
            && draft.len() == 3
        {
            draft = crate::streets::quadratic(draft[0], draft[1], draft[2]);
        }
        path(&draft, 2., ACCENT, false);
        for p in draft.iter().copied().take(3) {
            paint.circle_filled(project(p), 3., ACCENT);
        }
        if self.desk==Desk::Analytics && plan.stats_tab>=3{plan.analysis.draw(&paint,project);}
        if self.desk==Desk::Territory && plan.district_ui.open && plan.district_ui.wash>0{
            paint.rect_filled(clip,0.,egui::Color32::from_white_alpha((plan.district_ui.wash as f32*2.55) as u8));
        }
        if self.desk==Desk::Territory || (!import.publishing && self.base.context) || (self.desk==Desk::Map&&plan.brief_open&&!self.access.open){self.district_draw_current=true;let _district_timer=crate::performance::district_timer();plan.draw_districts_cached(&paint,project,px,min,max,&mut self.district_cache);}else if plan.layer_mask&2!=0{
            // Authored urban furniture and hardscape are model geometry, not an optional GIS underlay.
            for (i,item) in plan.districts.iter().enumerate().filter(|(_,x)|x.amenity.is_some()&&plan.legal_layers.visible(x)&&plan.layers.visible(x.id)){
                let inside=item.points.iter().any(|q|q.x>=min.x-30.&&q.x<=max.x+30.&&q.y>=min.y-30.&&q.y<=max.y+30.);
                if inside||item.kind==super::districts::Kind::PublicSpace {item.draw(&paint,project,px,1.,plan.district_ui.selected==Some(i));}
            }
        }
        let start = panel.min;
        let font = egui::FontId::proportional(12.);
        let north = compass.center();
        paint.circle_filled(north, 19., Ink::WHITE);
        paint.text(
            north - egui::vec2(0., 9.),
            egui::Align2::CENTER_CENTER,
            "N",
            font.clone(),
            INK,
        );
        paint.add(egui::Shape::convex_polygon(
            vec![
                north - egui::vec2(0., 2.),
                north + egui::vec2(5., 11.),
                north + egui::vec2(-5., 11.),
            ],
            INK,
            Stroke::NONE,
        ));
        paint.rect_filled(panel, 6., Ink::WHITE);
        paint.text(
            start + egui::vec2(12., 10.),
            egui::Align2::LEFT_TOP,
            if self.desk==Desk::Territory {"ТЕРРИТОРИАЛЬНОЕ ПЛАНИРОВАНИЕ".into()}else if transport{"ТРАНСПОРТ".into()}else{theme.title().to_uppercase()},
            font.clone(),
            INK,
        );
        for (i, (label, ink)) in rows.iter().enumerate() {
            let p = start + egui::vec2(17., 40. + i as f32 * 20.);
            paint.circle_filled(p, 5., *ink);
            paint.text(
                p + egui::vec2(12., 0.),
                egui::Align2::LEFT_CENTER,
                *label,
                font.clone(),
                INK,
            );
        }
        let m = scale_bar(px);
        let origin = panel.left_bottom() + egui::vec2(12., -12.);
        paint.line_segment(
            [origin, origin + egui::vec2(m * px, 0.)],
            Stroke::new(2_f32, INK),
        );
        paint.text(
            origin - egui::vec2(0., 3.),
            egui::Align2::LEFT_BOTTOM,
            if m>=1000. {format!("{} км",m/1000.)}else{format!("{m} м")},
            font,
            INK,
        );
        if !import.publishing{self.base.credit(ctx,clip);}
        if self.desk == Desk::Territory && import.link.attached() {
            let key=TransitionView{view:view_key,model:plan.model_revision,district:plan.district_revision,street:streets.revision,terrain:import.terrain_revision,link:import.link.history_hint(),theme,mask:plan.layer_mask,selected:plan.district_ui.selected,district_open:plan.district_ui.open,hidden};
            if self.transition.snapshot_key.as_ref()!=Some(&key){self.transition.snapshot.clear();ctx.graphics(|g|{if let Some(list)=g.get(paint.layer_id()){self.transition.snapshot.extend(list.all_entries().skip(shape_start).filter(|s|!matches!(s.shape,egui::Shape::Noop)).cloned());}});self.transition.snapshot_key=Some(key);}
        }else{self.transition.snapshot.clear();self.transition.snapshot_key=None;}
    }
}

fn scale_bar(px: f32) -> f32 {
    let span = 116. / px;
    let base = 10f32.powf(span.log10().floor());
    if span >= 5. * base {
        5. * base
    } else if span >= 2. * base {
        2. * base
    } else {
        base
    }
}

#[test]
fn zoom_has_deadbands_and_manual_override() {
    assert_eq!(Scale::Street.next(0.37), Scale::District);
    assert_eq!(Scale::District.next(0.31), Scale::District);
    assert_eq!(Scale::Plan.next(1.), Scale::Plan);
    assert_eq!(Scale::District.next(1.), Scale::District);
    assert_eq!(Scale::Street.next(2.), Scale::Plan);
    let mut atlas = Atlas {
        locked: Some(Scale::Plan),
        ..default()
    };
    atlas.update(100., 900., false);
    assert!(atlas.map());
    atlas.update(100., 900., true);
    assert!(!atlas.map());
    for px in [0.002, 0.1, 1., 5., 100.] {
        assert!((20.0..=116.01).contains(&(scale_bar(px) * px)));
    }
}
#[test]
fn courtyards_remain_open() {
    let ring = |a: f64, b: f64| LineString::from(vec![(a, a), (a, b), (b, b), (b, a), (a, a)]);
    let area = AreaFill::new(&Polygon::new(ring(0., 10.), vec![ring(2., 8.)]), INK, 4).unwrap();
    let sum: f32 = area
        .triangles
        .chunks_exact(3)
        .map(|t| {
            let p = |i: usize| area.points[t[i] as usize];
            (p(1) - p(0)).perp_dot(p(2) - p(0)).abs() / 2.
        })
        .sum();
    assert_eq!(sum, 64.);
}

impl Atlas {
    pub fn pointer(&self, import: &ImportState, origin: Vec3, direction: Vec3) -> Option<Vec2> {
        if self.map() {
            Some(origin.xz())
        } else {
            ground_hit(&import.terrain, import.origin, origin, direction)
        }
    }
}

// A reproducible site for comparing scales. Uses ordinary editable objects.
pub fn seed_atlas(plan: &mut Planning, streets: &mut StreetEditor) {
    let rotate = |x: f32, y: f32| Vec2::from_angle(-0.31).rotate(Vec2::new(x, y + 0.00042 * x * x));
    let mut roads = Vec::new();
    let mut add = |points: Vec<Vec2>, class: RoadClass| {
        roads.push(Street {source:None,
            id: new_id(),
            name: format!("Проспект {}", roads.len() + 1),
            points,
            layer: 0,
            profile: Profile {
                road_class: class,
                lanes: if class == RoadClass::Arterial { 4 } else { 2 },
                lamps: false,
                ..default()
            },
        });
    };
    for j in -2..=2 {
        let y = j as f32 * 122.;
        add(
            (-5..=5).map(|i| rotate(i as f32 * 95., y)).collect(),
            if j == 0 {
                RoadClass::Arterial
            } else {
                RoadClass::Local
            },
        );
    }
    for i in -4..=4 {
        let x = i as f32 * 95.;
        add(
            vec![rotate(x, -310.), rotate(x, 310.)],
            if i % 3 == 0 {
                RoadClass::Collector
            } else {
                RoadClass::Local
            },
        );
    }
    streets.replace(roads);
    for j in -2..2 {
        for i in -4..4 {
            let x = i as f32 * 95.;
            let y = j as f32 * 122.;
            let kind = match (i, j) {
                (-4, -2) | (3, 1) => continue,
                (1, -1) | (1, -2) | (-2, 1) => LandUse::Park,
                (-1, 0) | (0, -1) => LandUse::Public,
                (-4, 1) | (-3, 1) => LandUse::Industrial,
                (2, _) => LandUse::Commercial,
                (_, 0) => LandUse::Mixed,
                _ => LandUse::Residential,
            };
            let mut spec = ZoneSpec::preset(kind);
            spec.morphology = match kind {
                LandUse::Mixed => Morphology::Corridor,
                LandUse::Commercial => Morphology::Point,
                LandUse::Public => Morphology::Cluster,
                LandUse::Residential if (i + j) % 3 == 0 => Morphology::Random,
                _ => spec.morphology,
            };
            spec.tree_spacing = 17.;
            spec.caption = match (i, j) {
                (1, -1) => "Центральный парк",
                (-1, 0) => "Ратуша",
                (-3, -1) => "Западный двор",
                (2, 1) => "Восточный рынок",
                (-3, 1) => "Литейная",
                (0, -1) => "Галерея",
                _ => "",
            }
            .into();
            spec.auto_fire = false;
            plan.zones.push(Zone {
                id: new_id(),
                spec,
                poly: vec![
                    rotate(x + 9., y + 11.),
                    rotate(x + 86., y + 11.),
                    rotate(x + 86., y + 111.),
                    rotate(x + 9., y + 111.),
                ],
            });
        }
    }
    for i in [-3, -1, 1, 3] {
        let p = rotate(i as f32 * 95. + 36., 0.);
        if let Some((p, _)) = stop_location(p, 0, streets) {
            plan.stops.push(Stop {
                id: new_id(),
                mode: 0,
                p,
                shelter: true,
            });
        }
    }
    plan.dirty = true;
}

// Scan diagonal lines through the polygon in screen space. Pair crossings
// using the even-odd rule so concave parks keep their exact footprint.
fn hatch(paint: &egui::Painter, points: &[Pos2]) {
    if points.len() < 3 {
        return;
    }
    let clip = paint.clip_rect();
    let d = |p: Pos2| p.x + p.y;
    let lo = points
        .iter()
        .map(|&p| d(p))
        .fold(f32::INFINITY, f32::min)
        .max(d(clip.min));
    let hi = points
        .iter()
        .map(|&p| d(p))
        .fold(f32::NEG_INFINITY, f32::max)
        .min(d(clip.max));
    let mut hits = Vec::new();
    for i in (lo / 9.).ceil() as i32..=(hi / 9.).floor() as i32 {
        hits.clear();
        let k = i as f32 * 9.;
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            if (d(a) < k) != (d(b) < k) {
                hits.push(a.lerp(b, (k - d(a)) / (d(b) - d(a))));
            }
        }
        hits.sort_by(|a, b| a.x.total_cmp(&b.x));
        for w in hits.chunks_exact(2) {
            paint.line_segment(
                [w[0], w[1]],
                Stroke::new(1_f32, Ink::from_rgb(112, 181, 137)),
            );
        }
    }
}

fn pictogram(paint: &egui::Painter, p: Pos2, kind: LandUse) {
    let at = |x, y| p + egui::vec2(x, y);
    let white = Stroke::new(1.6_f32, Ink::WHITE);
    let park = kind == LandUse::Park;
    paint.circle_filled(p, 12., Ink::WHITE);
    paint.circle_filled(
        p,
        10.,
        if park {
            Ink::from_rgb(49, 145, 103)
        } else {
            ACCENT
        },
    );
    if park {
        paint.line_segment([at(0., 2.), at(0., 6.)], white);
        paint.add(egui::Shape::convex_polygon(
            vec![at(0., -7.), at(-5., 3.), at(5., 3.)],
            Ink::WHITE,
            Stroke::NONE,
        ));
    } else {
        paint.add(egui::Shape::convex_polygon(
            vec![at(0., -6.), at(-6., -2.), at(6., -2.)],
            Ink::WHITE,
            Stroke::NONE,
        ));
        for x in [-4., 0., 4.] {
            paint.line_segment([at(x, 0.), at(x, 4.)], white);
        }
        paint.line_segment([at(-6., 5.), at(6., 5.)], white);
    }
}

#[test]
fn same_editable_site_survives_all_three_representations() {
    let mut plan = Planning::default();
    let mut streets = StreetEditor::default();
    seed_atlas(&mut plan, &mut streets);
    let mut app = App::new();
    app.insert_resource(plan)
        .insert_resource(streets)
        .insert_resource(Orbit {
            yaw: 0.,
            pitch: 0.8,
            distance: 250.,
            target: Vec3::ZERO,
            top: false,
        })
        .init_resource::<Environment>()
        .init_resource::<VisualLibrary>()
        .init_resource::<Atlas>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update, (rebuild_planning, apply_layers).chain());
    app.world_mut()
        .spawn((Camera3d::default(), Transform::default()));
    let mut baseline = None;
    for scale in [Scale::Street, Scale::District, Scale::Plan, Scale::Street] {
        app.world_mut().resource_mut::<Atlas>().scale = scale;
        app.update();
        let world = app.world_mut();
        let model = world.resource::<Planning>();
        assert_eq!(model.metrics.zones.len(), 30);
        assert!(!model.buildings.is_empty());
        let ids = model.snapshot().object_ids();
        assert_eq!(baseline.get_or_insert(ids.clone()), &ids);
        let atlas = world.resource::<Atlas>();
        assert!(atlas.cache.len() >= 30);
        assert_eq!(atlas.anchors.len(), 30);
        let mut visible = world
            .query_filtered::<(&Visibility, Has<Massing>, Has<FacadeSurface>), With<PlanMesh>>();
        let mut flags = [false; 3];
        for (v, mass, facade) in visible.iter(world) {
            if *v == Visibility::Hidden {
                continue;
            }
            flags[0] = true;
            flags[1] |= mass;
            flags[2] |= facade;
        }
        assert_eq!(
            flags,
            [
                scale != Scale::Plan,
                scale == Scale::District,
                scale == Scale::Street
            ]
        );
    }
}

#[cfg(test)]
#[test]
fn atlas_road_map_bbox_order_and_revisions(){let mut roads=StreetEditor::default();for (i,x) in [0.,3000.,30.,-4000.].into_iter().enumerate(){roads.streets.push(Street{id:(i+1) as u64,source:None,points:vec![Vec2::new(x,0.),Vec2::new(x+20.,0.)],profile:Profile::default(),name:format!("{i}"),layer:0});}let mut cache=RoadMapCache::default();cache.ensure(&roads,1,false);assert_eq!(cache.visible(Vec2::splat(-10.),Vec2::splat(100.),1.),vec![0,2]);roads.dirty=false;roads.streets[1].points=vec![Vec2::new(40.,10.),Vec2::new(70.,10.)];cache.ensure(&roads,1,true);assert_eq!(cache.visible(Vec2::splat(-10.),Vec2::splat(100.),1.),vec![0,1,2]);assert_eq!(cache.lengths[1],30.);roads.streets[0].points=vec![Vec2::splat(5000.),Vec2::splat(5020.)];roads.revision+=1;cache.ensure(&roads,1,false);assert_eq!(cache.visible(Vec2::splat(-10.),Vec2::splat(100.),1.),vec![1,2]);}
