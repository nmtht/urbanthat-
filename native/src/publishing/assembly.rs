use super::*;
use crate::{Desk, PlanMetrics};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Facts {
    zones: usize,
    buildings: usize,
    floor: f64,
    footprint: f64,
    stalls: usize,
    stops: usize,
}
impl Facts {
    pub(super) fn read(m: &PlanMetrics) -> Option<Self> {
        (!m.zones.is_empty()).then(|| Self {
            zones: m.zones.len(),
            buildings: m.zones.iter().map(|z| z.buildings).sum(),
            floor: m.zones.iter().map(|z| z.floor).sum(),
            footprint: m.zones.iter().map(|z| z.footprint).sum(),
            stalls: m.stalls,
            stops: m.stops,
        })
    }
    pub(super) fn draw(&self, ink: &egui::Painter, r: Rect) {
        let size = r.width().min(r.height());
        for (i, (label, value)) in [
            ("Zones", self.zones.to_string()),
            ("Buildings in zones", self.buildings.to_string()),
            ("Floor area in zones", format!("{:.0} m²", self.floor)),
            ("Footprint in zones", format!("{:.0} m²", self.footprint)),
            ("Parking spaces", self.stalls.to_string()),
            ("Transit stops", self.stops.to_string()),
        ]
        .into_iter()
        .enumerate()
        {
            let y = r.top() + r.height() * (0.30 + i as f32 * 0.12);
            ink.line_segment(
                [egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
                Stroke::new(1_f32, Ink::LIGHT_GRAY),
            );
            ink.text(
                egui::pos2(r.left(), y + 0.02 * size),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(size * 0.038),
                GRAPHITE,
            );
            ink.text(
                egui::pos2(r.right(), y + 0.012 * size),
                Align2::RIGHT_TOP,
                value,
                FontId::proportional(size * 0.055),
                ACCENT,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Sheet {
    Cover,
    Context,
    Site,
    Master,
    Zones,
    Roads,
    Green,
    Transit,
    Concept,
    Massing,
    Facades,
    Courtyard,
    Phases,
    Metrics,
    Perspective,
}
use Sheet::*;
const ALL: &[Sheet] = &[
    Cover,
    Context,
    Site,
    Master,
    Zones,
    Roads,
    Green,
    Transit,
    Concept,
    Massing,
    Facades,
    Courtyard,
    Phases,
    Metrics,
    Perspective,
];
const PRESETS: &[(&str, &[Sheet])] = &[
    ("Project atlas", &[Cover, Context, Master, Zones, Roads, Transit, Massing, Perspective, Metrics]),
    ("Territorial strategy", &[Cover, Context, Zones, Green, Roads, Transit, Master, Perspective, Metrics]),
    ("Express", &[Cover, Master, Perspective, Metrics]),
    (
        "Architecture",
        &[Cover, Site, Concept, Massing, Facades, Perspective, Metrics],
    ),
    (
        "Residential",
        &[Cover, Site, Master, Massing, Courtyard, Facades, Metrics],
    ),
    (
        "Urban Concept",
        &[
            Cover, Context, Concept, Master, Zones, Roads, Green, Metrics,
        ],
    ),
    (
        "Competition",
        &[
            Cover,
            Concept,
            Master,
            Perspective,
            Massing,
            Green,
            Facades,
            Metrics,
        ],
    ),
    (
        "Master Plan",
        &[
            Cover, Context, Site, Master, Zones, Roads, Transit, Green, Phases, Metrics,
        ],
    ),
    (
        "Municipal Strategy",
        &[
            Cover, Context, Zones, Roads, Transit, Green, Master, Phases, Metrics,
        ],
    ),
    (
        "Investment",
        &[Cover, Context, Perspective, Master, Metrics, Phases],
    ),
];
impl Sheet {
    fn info(self) -> (&'static str, Option<Desk>, &'static [&'static str]) {
        match self {
            Cover => ("Cover", None, &[]),
            Context => (
                "Territorial context",
                Some(Desk::Territory),
                &["context", "territory", "контекст", "район"],
            ),
            Site => ("Site plan", Some(Desk::Site), &["site", "участок"]),
            Master => (
                "Master plan",
                Some(Desk::Map),
                &["master plan", "masterplan", "генплан", "мастер-план"],
            ),
            Zones => (
                "Land use",
                Some(Desk::Zones),
                &["land use", "zoning", "зонир"],
            ),
            Roads => (
                "Street network",
                Some(Desk::Streets),
                &["street", "road", "удс", "улиц"],
            ),
            Green => (
                "Landscape",
                None,
                &["green", "landscape", "ландшафт", "озелен"],
            ),
            Transit => (
                "Public transport",
                None,
                &["transit", "transport", "транспорт"],
            ),
            Concept => ("Design concept", None, &["concept", "концеп"]),
            Massing => (
                "Axonometric",
                Some(Desk::Architecture),
                &["massing", "объём", "объем"],
            ),
            Facades => ("Facades", None, &["facade", "façade", "фасад"]),
            Courtyard => ("Courtyard", None, &["courtyard", "двор"]),
            Phases => (
                "Development phases",
                None,
                &["phasing", "phases", "этап", "очеред"],
            ),
            Metrics => ("Project metrics", None, &[]),
            Perspective => (
                "Perspective",
                None,
                &["perspective", "render", "перспектив", "визуал"],
            ),
        }
    }
}
type Source<'a> = (u64, &'a str, Desk, &'a str);
#[derive(Default, PartialEq, Copy, Clone)]
enum Path {
    #[default]
    Preset,
    Library,
    Blank,
}
#[derive(Default)]
pub(super) struct Draft {
    path: Path,
    preset: usize,
    name: String,
    scenario: String,
    selected: Vec<Sheet>,
    picks: HashMap<Sheet, Option<u64>>,
    skip: bool,
    manual_only:bool,
    omit_analysis:bool,
    scene:Option<auto::Scene>,
    paper: Option<usize>,
    portrait: bool,
}
pub(super) enum Result {
    Stay,
    Cancel,
    Create(Album),
}
impl Draft {
    fn list(&self) -> &[Sheet] {
        match self.path {
            Path::Preset => PRESETS[self.preset].1,
            Path::Library => &self.selected,
            Path::Blank => &[Cover],
        }
    }
    fn title(&self) -> &str {
        if !self.name.trim().is_empty() {
            return self.name.trim();
        }
        match self.path {
            Path::Preset => PRESETS[self.preset].0,
            _ => "Project album",
        }
    }
    fn assign(&self, frames: &[Source]) -> HashMap<Sheet, u64> {
        let mut found = HashMap::new();
        let mut used = HashSet::new();
        for &s in self.list() {
            if let Some(Some(id)) = self.picks.get(&s) {
                if frames.iter().any(|f| f.0 == *id) {
                    found.insert(s, *id);
                    used.insert(*id);
                }
            }
        }
        // Reserve explicitly named frames before considering workspace fallbacks.
        for exact in [true, false] {
            for &s in self.list() {
                if matches!(s, Cover | Metrics)
                    || self.picks.contains_key(&s)
                    || found.contains_key(&s)
                {
                    continue;
                }
                let (_, desk, words) = s.info();
                if let Some(f) = frames.iter().rev().find(|f| {
                    if f.3=="Album renders" || used.contains(&f.0) {
                        return false;
                    }
                    let name = f.1.to_lowercase();
                    if exact {
                        words.iter().any(|w| name.contains(w))
                    } else {
                        desk == Some(f.2)
                            && !ALL
                                .iter()
                                .any(|x| x.info().2.iter().any(|w| name.contains(w)))
                    }
                }) {
                    found.insert(s, f.0);
                    used.insert(f.0);
                }
            }
        }
        found
    }
    fn generated(&self,s:Sheet)->Option<auto::Kind>{
        if self.manual_only||self.path==Path::Blank||self.picks.contains_key(&s)||!self.scenario.is_empty(){return None}
        let scene=self.scene.as_ref().filter(|x|x.available())?;
        use auto::Kind as K;
        Some(match s{
            Context=>K::Context,Site=>K::Site,Master=>K::Master,
            Zones if !scene.zones.is_empty()||!scene.districts.is_empty()=>K::Zones,
            Roads if !scene.roads.is_empty()=>K::Roads,
            Transit if !scene.stops.is_empty()=>K::Transit,
            Green if scene.districts.iter().any(|d|matches!(d.kind,crate::planning::districts::Kind::Greenway|crate::planning::districts::Kind::Water|crate::planning::districts::Kind::Stream|crate::planning::districts::Kind::Park))||scene.zones.iter().any(|z|z.1=="Park / green")=>K::Green,
            Massing if !scene.blocks.is_empty()||!scene.roads.is_empty()||!scene.zones.is_empty()=>K::Massing,
            Perspective if !scene.blocks.is_empty()||!scene.roads.is_empty()||!scene.zones.is_empty()=>K::Perspective,
            Metrics=>K::Metrics,
            _=>return None,
        })
    }
    fn build(&self, frames: &[Source], m: &PlanMetrics) -> Option<Album> {
        let links = self.assign(frames);
        let mut album = Album::new();
        album.name = self.title().into();
        album.pages = self
            .list()
            .iter()
            .filter_map(|&s| {
                let mut p = Page::new();
                let (_, w, h) = ISO[self.paper.unwrap_or(3)];
                (p.w, p.h) = if self.portrait { (w, h) } else { (h, w) };
                p.cover = s == Cover && self.path != Path::Blank;
                p.title = if self.path == Path::Blank {
                    String::new()
                } else if s == Cover {
                    album.name.clone()
                } else {
                    s.info().0.into()
                };
                p.frame = links.get(&s).copied();
                if let Some(kind)=self.generated(s).filter(|_|p.frame.is_none()){
                    p.drawing=Some(self.scene.as_ref().unwrap().drawing(kind));
                }else if s == Metrics {
                    p.facts = Facts::read(m)
                }
                if s != Cover && self.skip && p.frame.is_none() && p.facts.is_none() && p.drawing.is_none() {
                    return None;
                }
                Some(p)
            })
            .collect();
        if self.path!=Path::Blank&&!self.manual_only&&!self.omit_analysis&&self.scenario.is_empty(){
            if let Some(scene)=self.scene.as_ref().filter(|s|!s.overlay.is_empty()){
                let mut p=Page::new();
                let (_,w,h)=ISO[self.paper.unwrap_or(3)];
                (p.w,p.h)=if self.portrait{(w,h)}else{(h,w)};
                p.title=scene.analysis.clone();
                p.drawing=Some(scene.drawing(auto::Kind::Analysis));
                album.pages.push(p);
            }
        }
        (!album.pages.is_empty()).then_some(album)
    }
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        book: &crate::views::Book,
        m: &PlanMetrics,plan:&crate::Planning,streets:&crate::StreetEditor,link:&crate::territory::Link,
    ) -> Result {
        if self.scene.is_none(){
            let scene=plan.sheet_scene(streets,link);
            self.skip=scene.available();
            self.scene=Some(scene);
        }
        if let Some(album)=self.build(&[],m){return Result::Create(album)} let mut result = Result::Stay;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Result::Cancel;
        }
        egui::TopBottomPanel::top("assembly_header").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(40.);
                if ui.button("← Cancel").clicked() {
                    result = Result::Cancel
                }
                ui.heading("New album");
                ui.separator();
                for (path, label) in [
                    (Path::Preset, "Presets"),
                    (Path::Library, "Sheet library"),
                    (Path::Blank, "Blank"),
                ] {
                    if ui.selectable_value(&mut self.path, path, label).changed() {
                        self.picks.clear();
                    }
                }
            });
        });
        egui::SidePanel::left("assembly_options").default_width(264.).show(ctx,|ui|{
            egui::ScrollArea::vertical().show(ui,|ui|{
                ui.add_space(12.);
                ui.strong("Album name");
                let hint=match self.path{Path::Preset=>PRESETS[self.preset].0,_=>"Project album"};
                ui.add(egui::TextEdit::singleline(&mut self.name).hint_text(hint));
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui|{
                    egui::ComboBox::from_id_salt("paper").width(66.).selected_text(ISO[self.paper.unwrap_or(3)].0).show_ui(ui,|ui|{
                        for (i,item) in ISO.iter().enumerate(){ui.selectable_value(&mut self.paper,Some(i),item.0);}
                    });
                    ui.checkbox(&mut self.portrait,"Portrait");
                });
                ui.separator();
                match self.path{
                    Path::Preset=>{
                        ui.strong("Choose a preset");
                        for (i,(name,sheets)) in PRESETS.iter().enumerate(){
                            if ui.selectable_value(&mut self.preset,i,format!("{name}   ·   {}",sheets.len())).changed(){self.picks.clear();}
                        }
                    }
                    Path::Library=>{
                        ui.strong("Select in reading order");
                        for &s in ALL{let mut checked=self.selected.contains(&s);
                            if ui.checkbox(&mut checked,s.info().0).changed(){
                                if checked{self.selected.push(s)}else{self.selected.retain(|x|*x!=s);self.picks.remove(&s);}
                            }
                        }
                    }
                    Path::Blank=>{ui.label("One empty sheet with the standard header. Set custom dimensions in Pages.");}
                }
            });
        });
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.add_space(12.);
            ui.heading(self.title());
            if self.path==Path::Blank{
                ui.label("Blank sheet");if ui.button("Create album").clicked(){result=Result::Create(self.build(&[],m).unwrap());}return
            }
            let scenarios:BTreeSet<_>=book.assembly_frames().map(|f|f.3).filter(|s|!s.is_empty()).collect();
            ui.horizontal_wrapped(|ui|{
                ui.label("Scenario");
                let previous=self.scenario.clone();
                egui::ComboBox::from_id_salt("scenario").selected_text(if self.scenario.is_empty(){"All scenarios"}else{&self.scenario}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.scenario,String::new(),"All scenarios");
                    for s in scenarios{ui.selectable_value(&mut self.scenario,s.to_owned(),s);}
                });
                if previous!=self.scenario{self.picks.clear();}
                if ui.button("Reset matches").clicked(){self.picks.clear();}
            });
            let frames:Vec<_>=book.assembly_frames().filter(|f|self.scenario.is_empty()||f.3==self.scenario).collect();
            let links=self.assign(&frames);
            let list=self.list().to_vec();
            ui.checkbox(&mut self.manual_only,"Use saved views only");
            let analysis=!self.manual_only&&self.scenario.is_empty()&&self.scene.as_ref().is_some_and(|s|!s.overlay.is_empty());
            if analysis{ui.checkbox(&mut self.omit_analysis,"Omit last transport calculation");}
            let extra=usize::from(analysis&&!self.omit_analysis);
            let missing=list.iter().filter(|s|self.generated(**s).is_none()&&match s{Cover=>false,Metrics=>m.zones.is_empty(),_=>!links.contains_key(s)}).count();
            ui.small("Unmatched sheets use current project geometry when available. Named scenarios use saved views.");
            ui.small("Generated plans use the project boundary or all geometry. 3D views capture the detailed editor scene.");
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.strong(format!("{} ready   ·   {} missing",list.len()+extra-missing,missing));
                ui.checkbox(&mut self.skip,"Skip missing sheets");
                let n=list.len()+extra-if self.skip{missing}else{0};
                if ui.add_enabled(n>0,egui::Button::new(format!("Create album  ·  {n}"))).clicked(){
                    if let Some(a)=self.build(&frames,m){result=Result::Create(a);}
                }
            });
            if missing>0&&!self.skip{ui.small("Missing sheets will contain titles only.");}
            ui.separator();
            egui::ScrollArea::vertical().show(ui,|ui|{
                if list.is_empty(){ui.label("Select sheets from the library.");}
                for (i,&s) in list.iter().enumerate(){
                    ui.horizontal_wrapped(|ui|{
                        ui.set_min_height(34.);
                        ui.monospace(format!("{:02}",i+1));
                        ui.add_sized([196.,24.],egui::Label::new(s.info().0).halign(egui::Align::Min));
                        match s{
                            Cover=>{ui.label("Album title");}
                            Metrics=>{if self.generated(s).is_some(){ui.label("Project map + indicators");}else if m.zones.is_empty(){ui.colored_label(Ink::from_rgb(195,95,38),"Missing · add project zones");}else{ui.label(format!("{} project zones",m.zones.len()));}}
                            _=>{
                                let current=links.get(&s).copied();
                                let generated=self.generated(s).is_some();
                                let label=frames.iter().find(|x|Some(x.0)==current).map_or(if generated{"Generated view"}else{"No frame"},|f|f.1);
                                egui::ComboBox::from_id_salt(("source",i)).width(185.).selected_text(label).show_ui(ui,|ui|{
                                    if ui.selectable_label(false,"Automatic").clicked(){self.picks.remove(&s);}
                                    if ui.selectable_label(current.is_none()&&!generated,"Title only").clicked(){self.picks.insert(s,None);}
                                    for &(id,name,desk,scenario) in &frames{
                                        if ui.push_id(id,|ui|ui.selectable_label(current==Some(id),format!("{name} · {desk:?}  {scenario}"))).inner.clicked(){self.picks.insert(s,Some(id));}
                                    }
                                });
                                if current.is_none()&&generated{ui.small("Auto");}else if current.is_none(){ui.colored_label(Ink::from_rgb(195,95,38),"Missing");}
                                else{ui.small(if self.picks.contains_key(&s){"Selected"}else{"Suggested"});}
                            }
                        }
                    });
                    ui.separator();
                }
            });
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_keep_order_and_create_unique_pages() {
        let mut ids = HashSet::new();
        for (i, (name, sheets)) in PRESETS.iter().enumerate() {
            let a = Draft {
                preset: i,
                ..Default::default()
            }
            .build(&[], &PlanMetrics::default())
            .unwrap();
            assert_eq!(a.name, *name);
            assert!(a.pages[0].cover);
            assert_eq!(a.pages.len(), sheets.len());
            for (p, s) in a.pages.iter().zip(*sheets) {
                assert!(ids.insert(p.id));
                if *s != Cover {
                    assert_eq!(p.title, s.info().0);
                }
            }
        }
    }
    #[test]
    fn matches_names_before_workspaces_and_respects_overrides() {
        let mut draft = Draft {
            path: Path::Library,
            selected: vec![Massing, Facades, Green],
            ..Default::default()
        };
        let frames = [
            (1, "A", Desk::Architecture, ""),
            (2, "Фасады", Desk::Architecture, ""),
        ];
        let links = draft.assign(&frames);
        assert_eq!(links[&Facades], 2);
        assert_eq!(links[&Massing], 1);
        assert!(!links.contains_key(&Green));
        draft.picks.insert(Facades, None);
        draft.picks.insert(Green, Some(1));
        draft.skip = true;
        let a = draft.build(&frames, &PlanMetrics::default()).unwrap();
        assert_eq!(a.pages.len(), 1);
        assert_eq!(a.pages[0].title, "Landscape");
        assert!(draft.build(&[], &PlanMetrics::default()).is_none());
    }
    #[test]
    fn metrics_roundtrip_and_blank() {
        let mut m = PlanMetrics::default();
        m.zones.push(crate::ZoneMetrics {
            floor: 511.,
            buildings: 4,
            ..Default::default()
        });
        let mut d = Draft {
            path: Path::Library,
            selected: vec![Metrics, Site],
            skip: true,
            ..Default::default()
        };
        let album = d.build(&[], &m).unwrap();
        let data = serde_json::to_vec(&album).unwrap();
        let copy: Album = serde_json::from_slice(&data).unwrap();
        assert_eq!(copy.pages.len(), 1);
        assert_eq!(copy.pages[0].facts.as_ref().unwrap().floor, 511.);
        d.path = Path::Blank;
        d.portrait = true;
        d.paper = Some(4);
        let a = d.build(&[], &m).unwrap();
        assert_eq!(a.pages.len(), 1);
        let p = &a.pages[0];
        assert!(!p.cover && p.title.is_empty() && p.facts.is_none());
        assert_eq!((p.w, p.h), (210., 297.));
    }
}

#[test]
fn atlas_without_saved_views(){
    let mut scene=auto::Scene::default();
    scene.boundary=vec![crate::Vec2::ZERO,crate::Vec2::X,crate::Vec2::Y];
    scene.blocks.push((scene.boundary.clone(),12.));
    scene.overlay.push((scene.boundary.clone(),[0,120,80]));
    scene.analysis="Accessibility".into();
    let draft=Draft{scene:Some(scene),skip:true,..Default::default()};
    let album=draft.build(&[],&PlanMetrics::default()).unwrap();
    assert!(album.pages.iter().skip(1).all(|p|p.drawing.is_some()));
    assert_eq!(album.pages.last().unwrap().title,"Accessibility");
    assert!(album.pages.iter().any(|p|p.title=="Perspective"));
}
