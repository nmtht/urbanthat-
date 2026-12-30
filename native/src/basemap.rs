//! North-up Web Mercator tiles projected into the same local metres as GeoJSON.
use bevy::prelude::Vec2;
use bevy_egui::egui;
use std::{collections::HashMap,io::Read,time::{Duration,Instant},sync::{Mutex,mpsc},path::PathBuf};
pub const SITE:[f64;2]=[53.1291666666667,47.2080555555556];
const CREDIT:&str="© OpenStreetMap contributors";
const AGENT:&str="UrbanThatNative/0.3 (https://github.com/nmtht/urbanthat-)";
#[derive(Clone,Copy,Debug,Hash,PartialEq,Eq)]
struct Tile(u8,i32,i32,i32);
fn grid(lat:f64,lon:f64,z:i32)->[f64;2]{
    let n=2_f64.powi(z);
    [(lon+180.)/360.*n,(1.-lat.clamp(-85.05112878,85.05112878).to_radians().tan().asinh()/std::f64::consts::PI)*0.5*n]
}
fn local(origin:[f64;2],x:i32,y:i32,z:i32)->Vec2{
    let n=2_f64.powi(z);
    let lat=(std::f64::consts::PI*(1.-2.*y as f64/n)).sinh().atan().to_degrees();
    let lon=x as f64/n*360.-180.;
    Vec2::new(((lon-origin[1])*111320.*origin[0].to_radians().cos()) as f32,((origin[0]-lat)*111132.) as f32)
}
fn cache_path(t:Tile)->Option<PathBuf>{
    if t.0!=1{return None}
    let path=std::env::var_os("LOCALAPPDATA").or_else(||std::env::var_os("HOME")).map(PathBuf::from)?;
    Some(path.join(".urbanthat/osm-v1").join(format!("{}-{}-{}.png",t.1,t.2,t.3)))
}
fn decode(bytes:&[u8])->Option<egui::ColorImage>{
    let img=image::load_from_memory(bytes).ok()?.into_rgba8();
    if img.width()!=img.height()||![256,512].contains(&img.width()){return None}
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],img.as_raw()))
}
fn fetch(t:Tile,key:&str)->Result<egui::ColorImage,String>{
    let Tile(provider,x,y,z)=t;
    let path=cache_path(t);
    if let Some(path)=&path{
        if path.metadata().ok().and_then(|m|m.modified().ok()).and_then(|m|m.elapsed().ok()).is_some_and(|age|age.as_secs()<604800){
            if let Some(img)=std::fs::read(path).ok().and_then(|b|decode(&b)){return Ok(img)}
        }
    }
    let url=match provider{
        1=>format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png"),
        2=>format!("https://tiles.api-maps.yandex.ru/v1/tiles/?x={x}&y={y}&z={z}&lang=ru_RU&l=map&projection=web_mercator&apikey={key}"),
        3=>format!("https://api.maptiler.com/tiles/satellite-v2/{z}/{x}/{y}.jpg?key={key}"),
        _=>return Err("Нет подложки".into())
    };
    let response=ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(10)).build()
        .get(&url).set("User-Agent",AGENT).call().map_err(|e|match e{
            ureq::Error::Status(code,_)=>format!("Карта · HTTP {code}. Проверьте доступ и лимиты"),
            _=>"Нет соединения с картографическим сервисом".into()
        })?;
    let mut b=vec![];
    response.into_reader().take(2_000_000).read_to_end(&mut b).map_err(|_|"Ошибка чтения карты")?;
    let img=decode(&b).ok_or("Сервис не вернул изображение")?;
    if let Some(p)=path{
        let _=std::fs::create_dir_all(p.parent().unwrap());
        let _=std::fs::write(p,b);
    }
    Ok(img)
}
type Reply=(Tile,u64,Result<egui::ColorImage,String>);
#[path="map_scene.rs"] pub mod scene;
pub struct Base{
    pub context:bool, pixels:HashMap<Tile,egui::ColorImage>,active:Vec<Tile>,
    source:u8,keys:[String;4],edit:[String;4], address:String, message:String,
    generation:u64,last:Instant, jobs:usize, tx:mpsc::Sender<Reply>, rx:Mutex<mpsc::Receiver<Reply>>,
    loading:Vec<Tile>, failed:HashMap<Tile,Instant>, cache:HashMap<Tile,(egui::TextureHandle,Instant)>,
    logo:Option<egui::TextureHandle>,visible:bool,ready:usize,total:usize,
}
impl Default for Base{
    fn default()->Self{
        let (tx,rx)=mpsc::channel();
        let keys=[String::new(),String::new(),std::env::var("URBANTHAT_YANDEX_KEY").unwrap_or_default(),std::env::var("URBANTHAT_MAPTILER_KEY").unwrap_or_default()];
        Self{source:0,edit:keys.clone(),keys,address:format!("{:.7}, {:.7}",SITE[0],SITE[1]),message:String::new(),
            generation:0,last:Instant::now(),jobs:0,tx,rx:Mutex::new(rx),loading:vec![],failed:HashMap::new(),
            context:true,pixels:HashMap::new(),active:Vec::new(),cache:HashMap::new(),logo:None,visible:false,ready:0,total:0}
    }
}
impl Base{
    pub fn start(&mut self){
        self.source=if self.keys[2].is_empty(){1}else{2};
    }
    pub fn controls(&mut self,ui:&mut egui::Ui,state:&mut crate::ImportState,orbit:&mut crate::Orbit){
        let providers=["Без подложки","OpenStreetMap","Яндекс · схема","Спутник · MapTiler"];
        let mut next=self.source;
        ui.strong("Подложка");
        egui::ComboBox::from_id_salt("basemap").selected_text(providers[next as usize]).width(ui.available_width()).show_ui(ui,|ui|{
            for (i,p) in providers.into_iter().enumerate(){ui.selectable_value(&mut next,i as u8,p);}
        });
        if next!=self.source{
            self.source=next;self.message.clear();self.ready=0;self.total=0;self.failed.clear();
        }
        let i=self.source as usize;
        if i>=2{
            ui.small(if i==2{"Ключ Яндекс Tiles API"}else{"Ключ MapTiler"});
            ui.add(egui::TextEdit::singleline(&mut self.edit[i]).password(true));
            if ui.button("Применить ключ").clicked(){
                self.keys[i]=self.edit[i].trim().to_owned();self.generation+=1;
                self.cache.retain(|t,_|t.0!=self.source);self.failed.clear();self.message.clear();
            }
            ui.small("Ключ действует до закрытия.");
        }
        if i!=0{
            if self.total>0{ui.small(format!("Фрагменты · {} из {}",self.ready,self.total));}
            if !self.message.is_empty(){ui.small(&self.message);}
            if self.ready<self.total && ui.small_button("Повторить").clicked(){self.failed.clear();self.message.clear();}
        }
        ui.collapsing("Перейти к координатам",|ui|{
            ui.add(egui::TextEdit::singleline(&mut self.address).hint_text("Широта, долгота"));
            if ui.button("Николаевка").clicked(){self.address=format!("{:.7}, {:.7}",SITE[0],SITE[1]);}
            if ui.button("Показать").clicked(){
                if let Some((lat,lon))=crate::editor::coords(&self.address){
                    let origin=*state.origin.get_or_insert([lat,lon]);
                    orbit.target.x=((lon-origin[1])*111320.*origin[0].to_radians().cos()) as f32;
                    orbit.target.z=((origin[0]-lat)*111132.) as f32;
                    orbit.distance=5300.;self.message.clear();
                }else{self.message="Проверьте широту и долготу".into();}
            }
        });
        ui.separator();
    }
    pub fn draw(&mut self,p:&egui::Painter,o:Option<[f64;2]>,px:f32,project:impl Fn(Vec2)->egui::Pos2){
        self.render(p,o,px,project,false);
    }
    fn render(&mut self,p:&egui::Painter,o:Option<[f64;2]>,px:f32,project:impl Fn(Vec2)->egui::Pos2,scene:bool){
        self.active.clear();
        let now=Instant::now();
        self.visible=false;
        while let Ok((tile,gen,result))=self.rx.lock().unwrap().try_recv(){
            self.jobs=self.jobs.saturating_sub(1);self.loading.retain(|t|*t!=tile);
            if gen!=self.generation{continue}
            match result{
                Ok(img)=>{self.pixels.insert(tile,img.clone());self.cache.insert(tile,(p.ctx().load_texture(format!("map-{tile:?}"),img,egui::TextureOptions::LINEAR),now));}
                Err(e)=>{self.failed.insert(tile,now);if tile.0==self.source{self.message=e;}}
            }
        }
        let Some(origin)=o else{if self.source!=0{self.message="Выберите координаты начала проекта".into();}return};
        if self.source==0{return}
        let key=&self.keys[self.source as usize];
        if self.source>1&&(key.is_empty()||!key.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.".contains(&c))){
            self.message="Введите действующий ключ или выберите OpenStreetMap".into();return
        }
        let rect=p.clip_rect();let zero=project(Vec2::ZERO);
        let xscale=111320.*origin[0].to_radians().cos();
        if xscale<1.||!rect.is_positive(){return}
        let geo=|q:egui::Pos2|[origin[0]-(q.y-zero.y) as f64/px as f64/111132.,origin[1]+(q.x-zero.x) as f64/px as f64/xscale];
        let (nw,se)=(geo(rect.min),geo(rect.max));
        let z=(360.*xscale*px as f64/256.).log2().round().clamp(2.,18.) as i32;
        let (a,b)=(grid(nw[0],nw[1],z),grid(se[0],se[1],z));
        let mut tiles=vec![];
        for x in (a[0].floor() as i32).max(0)..=(b[0].floor() as i32).min((1<<z)-1){
            for y in (a[1].floor() as i32).max(0)..=(b[1].floor() as i32).min((1<<z)-1){
                tiles.push(Tile(self.source,x,y,z));
            }
        }
        let dist=|t:&Tile|(t.1 as f64+0.5-(a[0]+b[0])*0.5).powi(2)+(t.2 as f64+0.5-(a[1]+b[1])*0.5).powi(2);
        tiles.sort_by(|a,b|dist(a).total_cmp(&dist(b)));
        self.total=tiles.len();self.ready=0;
        let mut request=None;
        self.failed.retain(|_,time|time.elapsed().as_secs()<120);
        for tile in tiles{
            let Tile(_,x,y,_)=tile;
            if let Some((texture,time))=self.cache.get_mut(&tile){
                *time=now;
                let dst=egui::Rect::from_two_pos(project(local(origin,x,y,z)),project(local(origin,x+1,y+1,z)));
                if scene{self.active.push(tile);}else{p.image(texture.id(),dst.expand(0.35),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),egui::Color32::WHITE);}
                self.ready+=1;
            }else if request.is_none()&&!self.loading.contains(&tile)&&!self.failed.contains_key(&tile){request=Some(tile);}
        }
        self.visible=self.ready>0;
        if self.ready==self.total&&self.ready>0{self.message.clear();}
        if !scene&&self.ready==0&&origin==SITE{
            let center=project(Vec2::ZERO);
            p.circle_filled(center,4.,egui::Color32::from_rgb(73,78,211));
            p.text(center+egui::vec2(0.,10.),egui::Align2::CENTER_TOP,"Николаевка · Ульяновская область",egui::FontId::proportional(14.),egui::Color32::DARK_GRAY);
        }
        if let Some(tile)=request.filter(|_|self.jobs<3&&self.last.elapsed().as_millis()>70){
            self.last=now;self.jobs+=1;self.loading.push(tile);
            let tx=self.tx.clone();let gen=self.generation;let key=key.clone();
            std::thread::spawn(move||{let _=tx.send((tile,gen,fetch(tile,&key)));});
        }
        if request.is_some()||self.jobs>0{p.ctx().request_repaint_after(Duration::from_millis(70));}
        if self.cache.len()>128.max(self.total){self.cache.retain(|_,(_,t)|*t==now);}
        self.pixels.retain(|t,_|self.cache.contains_key(t));
    }
    pub fn credit(&mut self,ctx:&egui::Context,rect:egui::Rect){
        if !self.visible{return}
        if self.source==2{
            let logo=self.logo.get_or_insert_with(||{
                use base64::Engine;
                let b=base64::engine::general_purpose::STANDARD.decode(include_str!("yndex.b64").trim()).unwrap();
                let img=image::load_from_memory(&b).unwrap().to_rgba8();
                ctx.load_texture("Yandex",egui::ColorImage::from_rgba_unmultiplied([176,96],img.as_raw()),egui::TextureOptions::LINEAR)
            });
            egui::Area::new(egui::Id::new("yndx-credit")).movable(false).fixed_pos(rect.right_bottom()-egui::vec2(88.,48.)).show(ctx,|ui|{
                if ui.add(egui::Image::new((logo.id(),egui::vec2(88.,48.))).sense(egui::Sense::click())).clicked(){
                    let url="https://yandex.ru/maps/";
                    #[cfg(target_os="macos")]let _=std::process::Command::new("/usr/bin/open").arg(url).spawn();
                    #[cfg(target_os="windows")]let _=std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler",url]).spawn();
                    #[cfg(target_os="linux")]let _=std::process::Command::new("xdg-open").arg(url).spawn();
                }
            });
        }else{
            let p=ctx.layer_painter(egui::LayerId::background());
            let s=if self.source==3{"© MapTiler · Satellite"}else{CREDIT};
            let text=p.layout_no_wrap(s.into(),egui::FontId::proportional(12.),egui::Color32::BLACK);
            let at=rect.right_bottom()-text.size()-egui::vec2(8.,6.);
            p.rect_filled(egui::Rect::from_min_size(at,text.size()).expand(4.),1.,egui::Color32::WHITE);
            p.galley(at,text,egui::Color32::BLACK);
        }
    }
}
#[test]
fn web_mercator_site_and_zoom(){
    for z in [8,12,16,18]{
        let [x,y]=grid(SITE[0],SITE[1],z);
        let a=local(SITE,x as i32,y as i32,z);let b=local(SITE,x as i32+1,y as i32+1,z);
        assert!(a.x<=0.&&a.y<=0.&&b.x>=0.&&b.y>=0.);
        let mid=local(SITE,x as i32*2,y as i32*2,z+1);
        assert_eq!(a,mid);
    }
}
