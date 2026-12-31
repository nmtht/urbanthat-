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
            ("Зоны", self.zones.to_string()),
            ("Здания в зонах", self.buildings.to_string()),
            ("Площадь этажей в зонах", format!("{:.0} м²", self.floor)),
            ("Площадь застройки в зонах", format!("{:.0} м²", self.footprint)),
            ("Машино-места", self.stalls.to_string()),
            ("Остановки", self.stops.to_string()),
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
    ("Атлас проекта", &[Cover, Context, Master, Zones, Roads, Transit, Massing, Perspective, Metrics]),
    ("Территориальная стратегия", &[Cover, Context, Zones, Green, Roads, Transit, Master, Perspective, Metrics]),
    ("Экспресс", &[Cover, Master, Perspective, Metrics]),
    (
        "Архитектура",
        &[Cover, Site, Concept, Massing, Facades, Perspective, Metrics],
    ),
    (
        "Жильё",
        &[Cover, Site, Master, Massing, Courtyard, Facades, Metrics],
    ),
    (
        "Градостроительная концепция",
        &[
            Cover, Context, Concept, Master, Zones, Roads, Green, Metrics,
        ],
    ),
    (
        "Конкурс",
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
        "Мастер-план",
        &[
            Cover, Context, Site, Master, Zones, Roads, Transit, Green, Phases, Metrics,
        ],
    ),
    (
        "Муниципальная стратегия",
        &[
            Cover, Context, Zones, Roads, Transit, Green, Master, Phases, Metrics,
        ],
    ),
    (
        "Инвестиции",
        &[Cover, Context, Perspective, Master, Metrics, Phases],
    ),
];
impl Sheet {
    fn info(self) -> (&'static str, Option<Desk>, &'static [&'static str]) {
        match self {
            Cover => ("Обложка", None, &[]),
            Context => (
                "Ситуационная схема",
                Some(Desk::Territory),
                &["context", "territory", "контекст", "район"],
            ),
            Site => ("План участка", Some(Desk::Site), &["site", "участок"]),
            Master => (
                "Мастер-план",
                Some(Desk::Map),
                &["master plan", "masterplan", "генплан", "мастер-план"],
            ),
            Zones => (
                "Функциональное зонирование",
                Some(Desk::Zones),
                &["land use", "zoning", "зонир"],
            ),
            Roads => (
                "Улично-дорожная сеть",
                Some(Desk::Streets),
                &["street", "road", "удс", "улиц"],
            ),
            Green => (
                "Ландшафт",
                None,
                &["green", "landscape", "ландшафт", "озелен"],
            ),
            Transit => (
                "Общественный транспорт",
                None,
                &["transit", "transport", "транспорт"],
            ),
            Concept => ("Проектная концепция", None, &["concept", "концеп"]),
            Massing => (
                "Аксонометрия",
                Some(Desk::Architecture),
                &["massing", "объём", "объем", "аксонометр"],
            ),
            Facades => ("Фасады", None, &["facade", "façade", "фасад"]),
            Courtyard => ("Двор", None, &["courtyard", "двор"]),
            Phases => (
                "Этапы реализации",
                None,
                &["phasing", "phases", "этап", "очеред"],
            ),
            Metrics => ("Показатели проекта", None, &[]),
            Perspective => (
                "Перспектива",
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
    master:bool,checks:Vec<String>,omit_checks:bool,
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
    pub(super) fn plan(scene:auto::Scene,kind:usize,paper:usize,report:Option<Vec<String>>)->Self{
        let (title,mut selected)=match kind{
            1=>("Мастер-план · краткий альбом",vec![Cover,Master,Perspective,Metrics]),
            2=>("Стратегия территории",vec![Cover,Context,Zones,Green,Roads,Transit,Master,Metrics]),
            _=>("Мастер-план территории",vec![Cover,Context,Site,Master,Zones,Roads,Transit,Green,Massing,Perspective,Metrics])
        };
        let mut d=Self{master:true,path:Path::Library,name:title.into(),scene:Some(scene),skip:true,paper:Some(paper.min(4)),checks:report.unwrap_or_default(),..Default::default()};
        selected.retain(|&s|s==Cover||d.generated(s).is_some());
        d.selected=selected;d
    }
    fn check_pages(&self)->usize{
        if self.omit_checks||self.path==Path::Blank||self.manual_only||!self.scenario.is_empty(){0}else{self.checks.len().div_ceil(14)}
    }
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
            _ => "Альбом проекта",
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
        if self.master&&self.scenario.is_empty()&&!self.manual_only{return found}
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
                    if matches!(f.3,"Виды альбома"|"Album renders") || used.contains(&f.0) {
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
            Green if scene.districts.iter().any(|d|matches!(d.kind,crate::planning::districts::Kind::Greenway|crate::planning::districts::Kind::Water|crate::planning::districts::Kind::Stream|crate::planning::districts::Kind::Park|crate::planning::districts::Kind::Forest))||scene.zones.iter().any(|z|z.1=="Парки и зелень")=>K::Green,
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
                    let scene=self.scene.as_ref().unwrap();
                    p.drawing=Some(scene.drawing(kind));
                    if self.master{p.fixed_scope=Some(scene.boundary.clone());}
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
                p.title=scene.analysis.clone();if self.master{p.fixed_scope=Some(scene.boundary.clone());}
                p.drawing=Some(scene.drawing(auto::Kind::Analysis));
                album.pages.push(p);
            }
        }
        for (i,chunk) in self.checks.chunks(14).take(self.check_pages()).enumerate(){
            let mut page=Page::new();let (_,w,h)=ISO[self.paper.unwrap_or(3)];
            (page.w,page.h)=if self.portrait{(w,h)}else{(h,w)};
            page.title=format!("Предварительная проверка · {} / {}",i+1,self.check_pages());
            page.review=chunk.to_vec();album.pages.push(page);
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
        let mut result = Result::Stay;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Result::Cancel;
        }
        egui::TopBottomPanel::top("assembly_header").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(40.);
                if ui.button("← Отмена").clicked() {
                    result = Result::Cancel
                }
                ui.heading("Новый альбом");
                ui.separator();
                for (path, label) in [
                    (Path::Preset, "Шаблоны"),
                    (Path::Library, "Библиотека листов"),
                    (Path::Blank, "Пустой"),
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
                ui.strong("Название альбома");
                let hint=match self.path{Path::Preset=>PRESETS[self.preset].0,_=>"Альбом проекта"};
                ui.add(egui::TextEdit::singleline(&mut self.name).hint_text(hint));
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui|{
                    egui::ComboBox::from_id_salt("paper").width(66.).selected_text(ISO[self.paper.unwrap_or(3)].0).show_ui(ui,|ui|{
                        for (i,item) in ISO.iter().enumerate(){ui.selectable_value(&mut self.paper,Some(i),item.0);}
                    });
                    ui.checkbox(&mut self.portrait,"Книжная");
                });
                ui.separator();
                match self.path{
                    Path::Preset=>{
                        ui.strong("Выберите шаблон");
                        for (i,(name,sheets)) in PRESETS.iter().enumerate(){
                            if ui.selectable_value(&mut self.preset,i,format!("{name}   ·   {}",sheets.len())).changed(){self.picks.clear();}
                        }
                    }
                    Path::Library=>{
                        ui.strong("Выберите по порядку");
                        for &s in ALL{let mut checked=self.selected.contains(&s);
                            if ui.checkbox(&mut checked,s.info().0).changed(){
                                if checked{self.selected.push(s)}else{self.selected.retain(|x|*x!=s);self.picks.remove(&s);}
                            }
                        }
                    }
                    Path::Blank=>{ui.label("Один пустой лист с заголовком. Размеры задаются в разделе «Листы».");}
                }
            });
        });
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.add_space(12.);
            ui.heading(self.title());
            if self.path==Path::Blank{
                ui.label("Пустой лист");if ui.button("Создать альбом").clicked(){result=Result::Create(self.build(&[],m).unwrap());}return
            }
            let scenarios:BTreeSet<_>=book.assembly_frames().map(|f|f.3).filter(|s|!s.is_empty()).collect();
            ui.horizontal_wrapped(|ui|{
                ui.label("Сценарий");
                let previous=self.scenario.clone();
                egui::ComboBox::from_id_salt("scenario").selected_text(if self.scenario.is_empty(){"Все сценарии"}else{&self.scenario}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.scenario,String::new(),"Все сценарии");
                    for s in scenarios{ui.selectable_value(&mut self.scenario,s.to_owned(),s);}
                });
                if previous!=self.scenario{self.picks.clear();}
                if ui.button("Сбросить подбор").clicked(){self.picks.clear();}
            });
            let frames:Vec<_>=book.assembly_frames().filter(|f|self.scenario.is_empty()||f.3==self.scenario).collect();
            let links=self.assign(&frames);
            let list=self.list().to_vec();
            ui.checkbox(&mut self.manual_only,"Только сохранённые виды");
            let analysis=!self.manual_only&&self.scenario.is_empty()&&self.scene.as_ref().is_some_and(|s|!s.overlay.is_empty());
            if analysis{ui.checkbox(&mut self.omit_analysis,"Без последнего транспортного расчёта");}
            if self.master&&self.scenario.is_empty()&&!self.manual_only{
                if self.checks.is_empty(){ui.small("Для листов проверки нужен актуальный анализ той же территории.");}
                else{ui.checkbox(&mut self.omit_checks,"Без листов пространственной и нормативной проверки");}
            }
            let extra=usize::from(analysis&&!self.omit_analysis)+self.check_pages();
            let missing=list.iter().filter(|s|self.generated(**s).is_none()&&match s{Cover=>false,Metrics=>m.zones.is_empty(),_=>!links.contains_key(s)}).count();
            ui.small("При отсутствии вида используется геометрия проекта. Именованные сценарии используют сохранённые виды.");
            ui.small("Планы по границе или всей геометрии. Виды 3D из детализированной сцены.");
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                ui.strong(format!("Готово {} · отсутствует {}",list.len()+extra-missing,missing));
                ui.checkbox(&mut self.skip,"Пропустить пустые листы");
                let n=list.len()+extra-if self.skip{missing}else{0};
                if ctx.input(|i|i.key_pressed(egui::Key::F3))||ui.add_enabled(n>0,egui::Button::new(format!("Создать альбом · {n}"))).clicked(){
                    if let Some(a)=self.build(&frames,m){result=Result::Create(a);}
                }
            });
            if missing>0&&!self.skip{ui.small("На пустых листах останутся только заголовки.");}
            ui.separator();
            egui::ScrollArea::vertical().show(ui,|ui|{
                if self.check_pages()>0{ui.strong(format!("В конце альбома · предварительная проверка · листов {}",self.check_pages()));}
                if list.is_empty(){ui.label("Выберите листы из библиотеки.");}
                for (i,&s) in list.iter().enumerate(){
                    ui.horizontal_wrapped(|ui|{
                        ui.set_min_height(34.);
                        ui.monospace(format!("{:02}",i+1));
                        ui.add_sized([196.,24.],egui::Label::new(s.info().0).halign(egui::Align::Min));
                        match s{
                            Cover=>{ui.label("Название альбома");}
                            Metrics=>{if self.generated(s).is_some(){ui.label("Карта и показатели");}else if m.zones.is_empty(){ui.colored_label(Ink::from_rgb(195,95,38),"Нет данных · добавьте зоны");}else{ui.label(format!("Зон в проекте {}",m.zones.len()));}}
                            _=>{
                                let current=links.get(&s).copied();
                                let generated=self.generated(s).is_some();
                                let label=frames.iter().find(|x|Some(x.0)==current).map_or(if generated{"Автовид"}else{"Без кадра"},|f|f.1);
                                egui::ComboBox::from_id_salt(("source",i)).width(185.).selected_text(label).show_ui(ui,|ui|{
                                    if ui.selectable_label(false,"Автоматически").clicked(){self.picks.remove(&s);}
                                    if ui.selectable_label(current.is_none()&&!generated,"Только заголовок").clicked(){self.picks.insert(s,None);}
                                    for &(id,name,desk,scenario) in &frames{
                                        if ui.push_id(id,|ui|ui.selectable_label(current==Some(id),format!("{name} · {}  {scenario}",desk.title()))).inner.clicked(){self.picks.insert(s,Some(id));}
                                    }
                                });
                                if current.is_none()&&generated{ui.small("Авто");}else if current.is_none(){ui.colored_label(Ink::from_rgb(195,95,38),"Нет данных");}
                                else{ui.small(if self.picks.contains_key(&s){"Выбрано"}else{"Предложено"});}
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
        assert_eq!(a.pages[0].title, "Ландшафт");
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
    scene.analysis="Доступность".into();
    let draft=Draft{scene:Some(scene),skip:true,..Default::default()};
    let album=draft.build(&[],&PlanMetrics::default()).unwrap();
    assert!(album.pages.iter().skip(1).all(|p|p.drawing.is_some()));
    assert_eq!(album.pages.last().unwrap().title,"Доступность");
    assert!(album.pages.iter().any(|p|p.title=="Перспектива"));
}

#[test]
fn scoped_master_draft_uses_available_layers_and_paginates(){
    let mut scene=auto::Scene::default();
    scene.boundary=vec![crate::Vec2::ZERO,crate::Vec2::X*200.,crate::Vec2::Y*200.];
    let d=Draft::plan(scene,0,2,Some(vec!["Проверка".into();17]));
    let a=d.build(&[],&PlanMetrics::default()).unwrap();
    assert_eq!(a.pages.iter().filter(|p|!p.review.is_empty()).count(),2);
    assert_eq!(a.pages.last().unwrap().review.len(),3);
    assert!(a.pages.iter().any(|p|p.title=="Мастер-план"&&p.fixed_scope.is_some()));
    assert!(a.pages.iter().all(|p|p.title!="Общественный транспорт"&&p.format()=="A2"));
    assert!(Library(vec![a]).validate().is_ok());
}
