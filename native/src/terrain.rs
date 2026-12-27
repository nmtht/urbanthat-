use super::*;
use bevy_egui::egui;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs::File, io::BufReader, sync::{mpsc, Mutex}};
use tiff::{decoder::{Decoder, DecodingResult}, tags::Tag, ColorType};

#[path="relief.rs"]
pub mod relief;
const MAX_SIDE: usize = 257;
const EARTH: f64 = 6_378_137.0;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Coordinates { Local, Geographic, Mercator }

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct HeightGrid {
    label: String,
    size: [usize;2],
    corner: [f64;2],
    step: [f64;2],
    coordinates: Coordinates,
    datum: f32,
    samples: Vec<Option<f32>>,
}

impl HeightGrid {
    fn valid(&self) -> bool {
        self.size.iter().all(|n|(2..=MAX_SIDE).contains(n))
            && self.samples.len()==self.size[0]*self.size[1]
            && self.corner.iter().all(|v|v.is_finite())
            && self.step.iter().all(|v|v.is_finite()&&*v>0.)
            && self.datum.is_finite()&&self.samples.iter().flatten().all(|v|v.is_finite())
    }

    fn raster_xy(&self,col:f64,row:f64)->[f64;2] {
        [self.corner[0]+self.step[0]*col,self.corner[1]-self.step[1]*row]
    }

    fn geographic(&self,xy:[f64;2])->[f64;2] {
        if self.coordinates==Coordinates::Mercator {
            [(xy[1]/EARTH).sinh().atan().to_degrees(),(xy[0]/EARTH).to_degrees()]
        } else {[xy[1],xy[0]]}
    }

    fn anchor(&self)->Option<[f64;2]>{
        (self.coordinates!=Coordinates::Local).then(||self.geographic(self.raster_xy((self.size[0]-1) as f64/2.,(self.size[1]-1) as f64/2.)))
    }

    fn world(&self,col:usize,row:usize,origin:Option<[f64;2]>)->Vec2{
        let xy=self.raster_xy(col as f64,row as f64);
        if self.coordinates==Coordinates::Local {return Vec2::new(xy[0] as f32,-xy[1] as f32);}
        let [lat,lon]=origin.or_else(||self.anchor()).unwrap_or_default();
        let [y,x]=self.geographic(xy);
        Vec2::new(((x-lon)*111320.*lat.to_radians().cos()) as f32,((lat-y)*111132.) as f32)
    }

    fn sample(&self,p:Vec2,origin:Option<[f64;2]>)->Option<f32>{
        // Raster rows remain monotonic after projection. Use the same triangle interpolation as the mesh.
        let [columns,rows]=self.size;
        let lo=self.world(0,0,origin);
        let hi=self.world(columns-1,rows-1,origin);
        if p.x<lo.x||p.y<lo.y||p.x>hi.x||p.y>hi.y{return None;}
        let x=(p.x-lo.x)/(hi.x-lo.x)*(columns-1) as f32;
        let col=(x.floor() as usize).min(columns-2);
        let mut a=0;
        let mut b=rows-1;
        while b-a>1 {let i=(a+b)/2;if self.world(0,i,origin).y<=p.y {a=i;}else{b=i;}}
        let row=a;
        let ya=self.world(0,row,origin).y;
        let yb=self.world(0,row+1,origin).y;
        self.interpolate(col,row,x-col as f32,(p.y-ya)/(yb-ya))
    }

    fn interpolate(&self,col:usize,row:usize,u:f32,v:f32)->Option<f32>{
        let u=u.clamp(0.,1.);
        let v=v.clamp(0.,1.);
        let i=row*self.size[0]+col;
        let columns=self.size[0];
        let [a,b,c,d]=[self.samples[i]?,self.samples[i+1]?,self.samples[i+columns]?,self.samples[i+columns+1]?];
        Some(if u+v<=1. {a+(b-a)*u+(c-a)*v} else {d+(c-d)*(1.-u)+(b-d)*(1.-v)})
    }

    fn demo()->Self {
        let size=[129,129];
        let samples=(0..size[1]).flat_map(|j|(0..size[0]).map(move |i|{
            let x=(i as f32-64.)*8.;
            let y=(j as f32-64.)*8.;
            let hill=27.*(-((x-100.).powi(2)+(y+90.).powi(2))/42_000.).exp();
            let hollow=9.*(-((x+120.).powi(2)+(y-60.).powi(2))/22_000.).exp();
            Some(hill-hollow+x*0.012+3.*(y/110.).sin())
        })).collect();
        Self{label:"Starter terrain".into(),size,corner:[-512.,512.],step:[8.,8.],coordinates:Coordinates::Local,datum:0.,samples}
    }

    fn mesh(&self,origin:Option<[f64;2]>)->Mesh {
        let [columns,rows]=self.size;
        let mut pos=Vec::with_capacity(self.samples.len());
        let mut uv=Vec::with_capacity(self.samples.len());
        for y in 0..rows {for x in 0..columns {
            let p=self.world(x,y,origin);
            pos.push(Vec3::new(p.x,self.samples[y*columns+x].unwrap_or(0.),p.y));
            uv.push([p.x/4.,p.y/4.]);
        }}
        let mut indices=Vec::new();
        let mut normals=vec![Vec3::ZERO;pos.len()];
        for y in 0..rows-1 {for x in 0..columns-1 {
            let a=y*columns+x;
            let [b,c,d]=[a+1,a+columns,a+columns+1];
            if [a,b,c,d].iter().any(|&i|self.samples[i].is_none()){continue;}
            for [i,j,k] in [[a,c,b],[b,c,d]] {
                indices.extend([i as u32,j as u32,k as u32]);
                let n=(pos[j]-pos[i]).cross(pos[k]-pos[i]);
                for index in [i,j,k] {normals[index]+=n;}
            }
        }}
        let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,pos.into_iter().map(|p|p.to_array()).collect::<Vec<_>>())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,normals.into_iter().map(|n|n.normalize_or(Vec3::Y).to_array()).collect::<Vec<_>>())
            .with_inserted_indices(Indices::U32(indices));
        let _=mesh.generate_tangents();mesh
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct GradePoint { fraction:f32, height:f32 }

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TerrainProject {
    #[serde(default)] reference:Option<f32>,
    grid: Option<HeightGrid>,
    grades: BTreeMap<u64,Vec<GradePoint>>,
}

// Cache projected row boundaries for bulk mesh sampling. Mercator rows
// have unequal spacing, so keep the same triangle rule as HeightGrid::sample.
#[derive(Default)]
pub(crate) struct SurfaceRows {
    rows: Vec<f32>,
    left: f32,
    right: f32,
    pub edge: f32,
}
impl SurfaceRows {
    pub fn prepare(&mut self, terrain: &TerrainProject, origin: Option<[f64;2]>) {
        self.rows.clear();
        let Some(grid)=&terrain.grid else {return};
        let [cols,rows]=grid.size;
        self.left=grid.world(0,0,origin).x;
        self.right=grid.world(cols-1,0,origin).x;
        self.rows.extend((0..rows).map(|i|grid.world(0,i,origin).y));
        let spacing=self.rows.windows(2).map(|w|w[1]-w[0])
            .fold((self.right-self.left)/(cols-1) as f32,f32::min);
        self.edge=(spacing*0.5).clamp(4.,12.);
    }
    pub fn height(&self, terrain:&TerrainProject,p:Vec2)->f32 {
        let Some(grid)=&terrain.grid else {return 0.};
        let [cols,rows]=grid.size;
        if p.x<self.left || p.x>self.right || p.y<self.rows[0] || p.y>self.rows[rows-1] {return 0.}
        let x=(p.x-self.left)/(self.right-self.left)*(cols-1) as f32;
        let col=(x.floor() as usize).min(cols-2);
        let row=self.rows.partition_point(|&y|y<=p.y).saturating_sub(1).min(rows-2);
        let v=(p.y-self.rows[row])/(self.rows[row+1]-self.rows[row]);
        grid.interpolate(col,row,x-col as f32,v).unwrap_or_default()
    }
}
impl TerrainProject {
    pub fn has_grid(&self)->bool{ self.grid.is_some() }
    pub fn demo()->Self {Self{reference:None,grid:Some(HeightGrid::demo()),grades:Default::default()}}
    pub fn height(&self,p:Vec2,origin:Option<[f64;2]>)->Option<f32>{
        self.grid.as_ref().map_or(Some(0.),|grid|grid.sample(p,origin))
    }
    pub fn valid(&self)->bool {
        self.reference.is_none_or(f32::is_finite)&&self.grid.as_ref().is_none_or(HeightGrid::valid)&&self.grades.values().all(|grade|
            (2..=24).contains(&grade.len())&&grade.first().is_some_and(|p|p.fraction==0.)
                &&grade.last().is_some_and(|p|p.fraction==1.)&&grade.iter().all(|p|p.height.is_finite())
                &&grade.windows(2).all(|p|p[0].fraction<p[1].fraction))
    }
}

fn read_geotiff(path:&str,local_spacing:Option<f64>)->Result<HeightGrid,String>{
    let file=BufReader::new(File::open(path).map_err(|e|e.to_string())?);
    let mut decoder=Decoder::new(file).map_err(|e|e.to_string())?;
    let (width,height)=decoder.dimensions().map_err(|e|e.to_string())?;
    let (width,height)=(width as usize,height as usize);
    if width<2||height<2||width.checked_mul(height).is_none_or(|n|n>8_000_000){
        return Err("Use a DEM tile between 2 × 2 and 8 million pixels.".into());
    }
    if !matches!(decoder.colortype().map_err(|e|e.to_string())?,ColorType::Gray(_)){
        return Err("Choose a single-band elevation raster, such as a DEM GeoTIFF.".into());
    }
    let nodata=decoder.get_tag_ascii_string(Tag::GdalNodata).ok()
        .and_then(|v|v.trim().trim_end_matches('\0').parse::<f64>().ok());
    let (coordinates,corner,pixel)=if let Some(pixel)=local_spacing {
        (Coordinates::Local,[-pixel*(width-1) as f64/2.,pixel*(height-1) as f64/2.],[pixel,pixel])
    } else {
        if decoder.find_tag(Tag::ModelTransformationTag).map_err(|e|e.to_string())?.is_some(){
            return Err("Rotated GeoTIFF grids require a north-up export.".into());
        }
        let keys=decoder.get_tag_u16_vec(Tag::GeoKeyDirectoryTag).map_err(|_|"GeoTIFF CRS missing. Use local placement or export with a supported CRS.".to_owned())?;
        let key=|id|keys.get(4..).unwrap_or_default().chunks_exact(4)
            .find(|row|row[0]==id&&row[1]==0&&row[2]==1).map(|row|row[3]);
        let coordinates=match (key(3072),key(2048),key(1024)){
            (Some(3857),_,_)=>Coordinates::Mercator,
            (None,Some(4326),Some(2)|None)=>Coordinates::Geographic,
            _=>return Err("Automatic alignment supports EPSG:4326 and EPSG:3857. Use local placement for other rasters.".into()),
        };
        let scale=decoder.get_tag_f64_vec(Tag::ModelPixelScaleTag).map_err(|_|"Missing GeoTIFF pixel scale".to_owned())?;
        let tie=decoder.get_tag_f64_vec(Tag::ModelTiepointTag).map_err(|_|"Missing GeoTIFF tie point".to_owned())?;
        if scale.len()<2||tie.len()!=6{return Err("Unsupported GeoTIFF transform".into());}
        let shift=if key(1025)==Some(2){0.}else{0.5};
        (coordinates,[tie[3]+(shift-tie[0])*scale[0],tie[4]-(shift-tie[1])*scale[1]],[scale[0],scale[1]])
    };
    let decoded=decoder.read_image().map_err(|e|e.to_string())?;
    macro_rules! values { ($data:expr)=>{{$data.into_iter().map(|v|v as f64).collect::<Vec<_>>()}}; }
    let values=match decoded{
        DecodingResult::U8(v)=>values!(v),DecodingResult::U16(v)=>values!(v),
        DecodingResult::U32(v)=>values!(v),DecodingResult::I8(v)=>values!(v),
        DecodingResult::I16(v)=>values!(v),DecodingResult::I32(v)=>values!(v),
        DecodingResult::F32(v)=>values!(v),DecodingResult::F64(v)=>v,
        _=>return Err("Unsupported elevation pixel type".into()),
    };
    if values.len()!=width*height{return Err("Expected one elevation per pixel".into());}
    let present=|v:f64|v.is_finite()&&v.abs()<1_000_000.&&nodata!=Some(v);
    let mut samples=Vec::new();
    let size=[width.min(MAX_SIDE),height.min(MAX_SIDE)];
    let ratio=[(width-1) as f64/(size[0]-1) as f64,(height-1) as f64/(size[1]-1) as f64];
    for y in 0..size[1] {for x in 0..size[0] {
        let i=(x as f64*ratio[0]).round() as usize;
        let j=(y as f64*ratio[1]).round() as usize;
        let value=values[j*width+i];
        let dx=(ratio[0]*0.5).floor() as usize;
        let dy=(ratio[1]*0.5).floor() as usize;
        let complete=(j.saturating_sub(dy)..=(j+dy).min(height-1)).all(|row|
            (i.saturating_sub(dx)..=(i+dx).min(width-1)).all(|col|present(values[row*width+col])));
        samples.push((complete&&present(value)).then_some(value as f32));
    }}
    let Some(datum)=samples[size[0]*(size[1]/2)+size[0]/2].or_else(||samples.iter().find_map(|s|*s)) else {return Err("No valid elevations in this raster".into());};
    samples.iter_mut().flatten().for_each(|height|*height-=datum);
    let grid=HeightGrid{label:std::path::Path::new(path).file_name().map_or_else(||"GeoTIFF".into(),|n|n.to_string_lossy().into_owned()),size,corner,step:[pixel[0]*ratio[0],pixel[1]*ratio[1]],coordinates,datum,samples};
    if !grid.valid()||grid.anchor().is_some_and(|[lat,lon]|lat.abs()>85.||lon.abs()>180.){
        return Err("Invalid raster coordinates or pixel spacing".into());
    }
    Ok(grid)
}

#[path="sculpt.rs"]
mod sculpt;
pub use sculpt::Mode as GradeMode;
use sculpt::{Brush,Mode};

#[derive(Default)]
pub struct TerrainEditor {
    pub open:bool,
    file:String,
    local:bool,
    spacing:f64,
    receiver:Option<Mutex<mpsc::Receiver<Result<HeightGrid,String>>>>,
    status:String,
    brush:Brush,
    picking:bool,
    consumed:bool,
    section:Vec<Vec2>,
}

impl TerrainEditor {
    pub fn select_brush(&mut self,mode:GradeMode){self.brush.mode=mode;self.picking=false;self.open=true;}
    pub fn cancel_pending(&mut self){
        self.brush=Brush::default();self.receiver=None;self.picking=false;self.section.clear();
    }
    pub fn owns_click(&self)->bool { self.picking||self.consumed||self.brush.mode!=Mode::Off }
}

pub fn ground_hit(terrain:&TerrainProject,origin:Option<[f64;2]>,ray:Vec3,direction:Vec3)->Option<Vec2>{
    let Some(grid)=&terrain.grid else {
        if direction.y.abs()<0.00001{return None;}
        let t=-ray.y/direction.y;
        let p=ray+direction*t;
        return (t>=0.).then_some(Vec2::new(p.x,p.z));
    };
    let p0=grid.world(0,0,origin);
    let p1=grid.world(grid.size[0]-1,grid.size[1]-1,origin);
    let (lo_y,hi_y)=grid.samples.iter().flatten().fold((f32::INFINITY,f32::NEG_INFINITY),|(lo,hi),&h|(lo.min(h),hi.max(h)));
    let mut enter=0_f32; let mut exit=f32::INFINITY;
    for (p,d,lo,hi) in [(ray.x,direction.x,p0.x,p1.x),(ray.y,direction.y,lo_y-0.1,hi_y+0.1),(ray.z,direction.z,p0.y,p1.y)]{
        if d.abs()<0.000001{if p<lo||p>hi{return None;}continue;}
        let (a,b)=((lo-p)/d,(hi-p)/d);
        enter=enter.max(a.min(b));exit=exit.min(a.max(b));
    }
    if enter>exit||!exit.is_finite(){return None;}
    let difference=|t:f32|{let p=ray+direction*t;grid.sample(Vec2::new(p.x,p.z),origin).map(|height|p.y-height)};
    let mut previous=None;
    for i in 0..=512{
        let t=enter+(exit-enter)*i as f32/512.;
        let Some(y)=difference(t) else{previous=None;continue;};
        if let Some((mut a,old))=previous{
            if old>=0.&&y<=0.{
                let mut b=t;
                for _ in 0..16{
                    let mid=(a+b)*0.5;
                    if difference(mid)?>0. {a=mid;}else{b=mid;}
                }
                let p=ray+direction*((a+b)*0.5);
                return Some(Vec2::new(p.x,p.z));
            }
        }
        previous=Some((t,y));
    }
    None
}

pub fn terrain_section_input(
    mut import:ResMut<ImportState>,streets:Res<StreetEditor>,mouse:Res<ButtonInput<MouseButton>>,
    keys:Res<ButtonInput<KeyCode>>,windows:Query<&Window,With<bevy::window::PrimaryWindow>>,
    camera:Query<(&Camera,&GlobalTransform),With<Camera3d>>,
    mut gizmos:Gizmos,
){
    import.terrain_editor.consumed=false;
    if import.publishing{return}
    if !import.terrain_editor.open{import.terrain_editor.picking=false;}
    if !import.terrain_editor.open||!import.terrain.has_grid(){import.terrain_editor.brush.mode=Mode::Off;}
    if !import.terrain_editor.owns_click(){return;}
    if keys.just_pressed(KeyCode::Escape) {
        import.terrain_editor.brush.mode=Mode::Off;
        import.terrain_editor.picking=false;
        import.terrain_editor.consumed=true;
        return;
    }
    if import.map_open||streets.ui_blocked||mouse.pressed(MouseButton::Right){return;}
    import.terrain_editor.consumed=true;
    let hit=windows.get_single().ok().and_then(|w|w.cursor_position()).and_then(|cursor|{
        let (camera,transform)=camera.get_single().ok()?;
        let ray=camera.viewport_to_world(transform,cursor).ok()?;
        ground_hit(&import.terrain,import.origin,ray.origin,*ray.direction)
    });
    let brush=import.terrain_editor.brush;
    if brush.mode!=Mode::Off{
        if let Some(center)=hit{
            let at=|i:usize|center+Vec2::from_angle(std::f32::consts::TAU*i as f32/64.)*brush.radius;
            for i in 0..64{
                let p=at(i);let q=at(i+1);
                projection::line(&mut gizmos,&import,Vec3::new(p.x,0.35,p.y),Vec3::new(q.x,0.35,q.y),Color::srgb(1.,0.6,0.12));
            }
            if mouse.just_pressed(MouseButton::Left){
                let origin=import.origin;
                let count=brush.apply(import.terrain.grid.as_mut().unwrap(),origin,center);
                if count>0{import.terrain_revision=import.terrain_revision.wrapping_add(1);}
                import.terrain_editor.status=if count==0{"No change · check radius and target".into()}else{format!("{count} elevations adjusted")};
            }
        }
        return;
    }
    if !mouse.just_pressed(MouseButton::Left){return;}
    let editor=&mut import.terrain_editor;
    if let Some(point)=hit{
        if editor.section.first().is_none_or(|p|point.distance(*p)>0.5){editor.section.push(point);}
        editor.picking=editor.section.len()<2;
        editor.status=if editor.picking{"Click the second section point.".into()}else{"Terrain section ready.".into()};
    }else{
        editor.status="Click a visible point within the terrain coverage.".into();
    }
}

fn station(points:&[Vec2],f:f32)->Vec2{
    let total:f32=points.windows(2).map(|w|w[0].distance(w[1])).sum();
    let mut remaining=total*f.clamp(0.,1.);
    for w in points.windows(2){
        let len=w[0].distance(w[1]);
        if len>0.0001&&remaining<=len{return w[0].lerp(w[1],remaining/len);}
        remaining-=len;
    }
    points.last().copied().unwrap_or_default()
}

fn design(grade:&[GradePoint],f:f32)->f32{
    grade.windows(2).find(|w|f<=w[1].fraction).map_or_else(
        ||grade.last().map_or(0.,|p|p.height),
        |w|w[0].height+(w[1].height-w[0].height)*((f-w[0].fraction)/(w[1].fraction-w[0].fraction)).clamp(0.,1.),
    )
}

fn profile_plot(ui:&mut egui::Ui,ground:&[Option<f32>],profile:Option<&[GradePoint]>,datum:f32,length:f32){
    let (rect,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),172.),egui::Sense::hover());
    let rect=rect.shrink(8.);
    let mut lo=f32::INFINITY; let mut hi=f32::NEG_INFINITY;
    for y in ground.iter().flatten().copied().chain(profile.into_iter().flatten().map(|p|p.height)){
        lo=lo.min(y);hi=hi.max(y);
    }
    if !lo.is_finite(){ui.label("No terrain coverage along this street.");return;}
    let pad=((hi-lo)*0.1).max(0.5);
    lo-=pad;hi+=pad;
    let at=|f:f32,y:f32|egui::pos2(rect.left()+rect.width()*f,rect.bottom()-(y-lo)/(hi-lo)*rect.height());
    let paint=ui.painter();
    for i in 0..=4 {
        let y=lo+(hi-lo)*i as f32/4.;
        paint.line_segment([at(0.,y),at(1.,y)],ui.visuals().widgets.noninteractive.bg_stroke);
    }
    let land=egui::Color32::from_rgb(90,160,91);
    let design_color=egui::Color32::from_rgb(245,132,48);
    for (i,pair) in ground.windows(2).enumerate(){
        if let [Some(a),Some(b)]=pair{
            let d=(ground.len()-1) as f32;
            paint.line_segment([at(i as f32/d,*a),at((i+1) as f32/d,*b)],egui::Stroke::new(1.7_f32,land));
        }
    }
    if let Some(grade)=profile{
        for w in grade.windows(2){paint.line_segment([at(w[0].fraction,w[0].height),at(w[1].fraction,w[1].height)],egui::Stroke::new(1.9_f32,design_color));}
        for p in grade{paint.circle_filled(at(p.fraction,p.height),3.,design_color);}
    }
    ui.small(format!("0–{length:.0} m along the axis · elevations {:.1} to {:.1} m",lo+datum,hi+datum));
    ui.horizontal_wrapped(|ui|{ui.colored_label(land,"Existing ground");ui.colored_label(design_color,"Design grade");});
}

pub fn poll_terrain(import:&mut ImportState,orbit:&mut Orbit){
    let completed=import.terrain_editor.receiver.as_ref().and_then(|r|match r.lock().ok()?.try_recv(){
        Ok(result)=>Some(result),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Terrain import stopped".into())),Err(mpsc::TryRecvError::Empty)=>None
    });
    if let Some(result)=completed{
        import.terrain_editor.receiver=None;
        match result {
            Ok(mut grid)=>{
                let reference=*import.terrain.reference.get_or_insert(grid.datum);
                let delta=grid.datum-reference;
                grid.samples.iter_mut().flatten().for_each(|height|*height+=delta);
                grid.datum=reference;
                // Georeferenced data align to the current map. With no map origin yet, use the tile center.
                if import.origin.is_none(){import.origin=grid.anchor();}
                let lo=grid.world(0,0,import.origin);
                let hi=grid.world(grid.size[0]-1,grid.size[1]-1,import.origin);
                let mid=(lo+hi)*0.5;
                orbit.target=Vec3::new(mid.x,0.,mid.y);
                orbit.distance=(hi-lo).length().clamp(50.,9000.)*0.68;
                import.terrain.grid=Some(grid);
                import.terrain_editor.section.clear();
                import.terrain_editor.picking=false;
                import.terrain_revision=import.terrain_revision.wrapping_add(1);
                import.terrain_editor.status="Elevation model loaded".into();
            }
            Err(error)=>import.terrain_editor.status=error,
        }
    }
}

pub fn terrain_ui(ui:&mut egui::Ui,import:&mut ImportState,streets:&mut StreetEditor,orbit:&mut Orbit){
    let editor=&mut import.terrain_editor;
    let terrain=&mut import.terrain;
    let origin=import.origin;
    ui.push_id("terrain_editor",|ui|{
        ui.heading("Elevation model");
        if let Some(grid)=&terrain.grid {
            ui.label(format!("{} · {} × {} elevation samples",grid.label,grid.size[0],grid.size[1]));
            ui.small(format!("Scene zero corresponds to {:.2} m in the raster. The vertical datum is supplied by the source.",grid.datum));
        }else{ui.label("Flat ground · 0 m");}
        let idle=editor.receiver.is_none();
        ui.add_enabled_ui(idle,|ui|{
            ui.horizontal_wrapped(|ui|{
                if ui.button("Load starter terrain").clicked(){
                    let mut demo=HeightGrid::demo();
                    demo.datum=terrain.reference.unwrap_or(0.);
                    terrain.grid=Some(demo);editor.section.clear();editor.picking=false;
                    import.terrain_revision=import.terrain_revision.wrapping_add(1);
                    orbit.target=Vec3::ZERO;orbit.distance=740.;
                }
                if ui.button("Use flat ground").clicked(){
                    terrain.grid=None;editor.section.clear();editor.picking=false;import.terrain_revision=import.terrain_revision.wrapping_add(1);
                }
            });
            ui.text_edit_singleline(&mut editor.file).on_hover_text("Path to a local DEM GeoTIFF");
            ui.checkbox(&mut editor.local,"Place in local coordinates");
            if editor.local{
                if editor.spacing<=0.{editor.spacing=5.;}
                ui.add(egui::DragValue::new(&mut editor.spacing).range(0.1..=1000.).suffix(" m/pixel"));
            }
            if ui.add_enabled(!editor.file.trim().is_empty(),egui::Button::new("Import DEM GeoTIFF…")).clicked(){
                let path=editor.file.trim().to_owned();
                let spacing=editor.local.then_some(editor.spacing);
                let (tx,rx)=mpsc::channel();
                std::thread::spawn(move||{let _=tx.send(read_geotiff(&path,spacing));});
                editor.receiver=Some(Mutex::new(rx));editor.status="Reading elevations…".into();
            }
        });
        if let Some(grid)=&terrain.grid{
            ui.separator();
            editor.brush.ui(ui,grid.datum);
            if editor.brush.mode!=Mode::Off{editor.picking=false;}
        }
        if !editor.status.is_empty(){ui.small(&editor.status);}
        ui.separator();
        if ui.button("Draw terrain section…").clicked(){
            editor.brush.mode=Mode::Off;editor.section.clear();editor.picking=true;editor.status="Click two points on the terrain. Esc cancels.".into();
        }
        if editor.section.len()==2{
            let (a,b)=(editor.section[0],editor.section[1]);
            let datum=terrain.reference.unwrap_or(0.);
            let samples:Vec<_>=(0..=96).map(|i|terrain.height(a.lerp(b,i as f32/96.),origin)).collect();
            egui::CollapsingHeader::new("Terrain section").default_open(true).show(ui,|ui|profile_plot(ui,&samples,None,datum,a.distance(b)));
            if ui.small_button("Clear section").clicked(){editor.section.clear();}
        }
        ui.separator();
        if streets.streets.is_empty()&&ui.button("Add sample street").clicked(){
            let grid=terrain.grid.as_ref();
            let axis=grid.map_or([Vec2::new(-220.,0.),Vec2::new(220.,0.)],|grid|{
                let a=grid.world(0,0,origin);
                let b=grid.world(grid.size[0]-1,grid.size[1]-1,origin);
                [a.lerp(b,0.2),a.lerp(b,0.8)]
            });
            streets.streets.push(Street{id:new_id(),name:"Terrain sample".into(),points:axis.to_vec(),profile:Profile::default(),layer:0});
            streets.selected=Some(0);
            streets.dirty=true;
        }
        let Some(street)=streets.selected.and_then(|i|streets.streets.get(i)) else {
            ui.label("Select a street to inspect the elevations along its axis.");return;
        };
        let id=street.id;
        let length=street.points.windows(2).map(|w|w[0].distance(w[1])).sum();
        let samples:Vec<_>=(0..=96).map(|i|terrain.height(station(&street.points,i as f32/96.),origin)).collect();
        let datum=terrain.reference.unwrap_or(0.);
        ui.heading(&street.name);
        profile_plot(ui,&samples,terrain.grades.get(&id).map(Vec::as_slice),datum,length);
        if samples.iter().any(Option::is_none){ui.small("Gaps in the green line indicate missing elevation data.");}
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(samples.iter().all(Option::is_some),egui::Button::new("Start grade from terrain")).clicked(){
                terrain.grades.insert(id,(0..=4).map(|i|GradePoint{fraction:i as f32/4.,height:samples[i*24].unwrap_or(0.)}).collect());
            }
            if ui.button("Start level grade").clicked(){
                let height=samples.iter().flatten().next().copied().unwrap_or(0.);
                terrain.grades.insert(id,vec![GradePoint{fraction:0.,height},GradePoint{fraction:1.,height}]);
            }
            if ui.add_enabled(terrain.grades.contains_key(&id),egui::Button::new("Clear grade")).clicked(){terrain.grades.remove(&id);}
        });
        if let Some(grade)=terrain.grades.get_mut(&id){
            ui.small("Orange previews the design. Applying it reshapes the ground under the street and adjacent slopes.");
            if let Some(grid)=terrain.grid.as_mut(){
                if ui.button("Apply grade to terrain").clicked(){
                    let count=sculpt::corridor(grid,origin,street,grade);
                    if count>0{import.terrain_revision=import.terrain_revision.wrapping_add(1);}
                    editor.status=format!("{count} elevations adjusted along the street");
                }
            }
            let mut remove=None;
            let count=grade.len();
            for i in 0..count {
                let (lower,upper)=(if i>0{grade[i-1].fraction+0.001}else{0.},if i+1<count{grade[i+1].fraction-0.001}else{1.});
                ui.push_id(i,|ui|ui.horizontal_wrapped(|ui|{
                    let p=&mut grade[i];
                    let interior=i>0&&i+1<count;
                    if interior&&lower<upper{
                        let mut percent=100.*p.fraction;
                        if ui.add(egui::DragValue::new(&mut percent).range(100.*lower..=100.*upper).suffix(" %")).changed(){p.fraction=percent/100.;}
                    }else{ui.label(format!("{:.0} m",p.fraction*length));}
                    let mut elevation=p.height+datum;
                    if ui.add(egui::DragValue::new(&mut elevation).speed(0.1).fixed_decimals(2).suffix(" m")).changed(){p.height=elevation-datum;}
                    if interior&&ui.small_button("Remove").clicked(){remove=Some(i);}

                }));
            }
            if let Some(i)=remove{grade.remove(i);}
            if length>0.01{
                let steepest=grade.windows(2).map(|w|100.*(w[1].height-w[0].height).abs()/((w[1].fraction-w[0].fraction)*length)).fold(0.,f32::max);
                ui.small(format!("Steepest design segment: {steepest:.1}%"));
            }
            if grade.len()<24&&ui.button("Add grade point").clicked(){
                if let Some((i,w))=grade.windows(2).enumerate().max_by(|(_,a),(_,b)|(a[1].fraction-a[0].fraction).total_cmp(&(b[1].fraction-b[0].fraction))){
                    let point=GradePoint{fraction:(w[0].fraction+w[1].fraction)*0.5,height:(w[0].height+w[1].height)*0.5};
                    grade.insert(i+1,point);
                }
            }
        }
    });
}

#[path="terrain_lod.rs"]
mod terrain_lod;
pub use terrain_lod::update_terrain_surface;

pub fn preview_grade(import:Res<ImportState>,streets:Res<StreetEditor>,mut gizmos:Gizmos){
    if !import.terrain_editor.open{return;}
    if let [a,b]=import.terrain_editor.section.as_slice(){
        let sample=|i:f32|{
            let p=a.lerp(*b,i/96.);
            import.terrain.height(p,import.origin).map(|y|Vec3::new(p.x,y+0.45,p.y))
        };
        for i in 0..96 {
            if let (Some(a),Some(b))=(sample(i as f32),sample((i+1) as f32)){gizmos.line(a,b,Color::srgb(0.12,0.72,0.95));}
        }
    }
    let Some(street)=streets.selected.and_then(|i|streets.streets.get(i))else{return;};
    let ground=|f|{let p=station(&street.points,f);import.terrain.height(p,import.origin).map(|y|Vec3::new(p.x,y+0.20,p.y))};
    let grade=import.terrain.grades.get(&street.id);
    for i in 0..96{
        let (s,t)=(i as f32/96.,(i+1) as f32/96.);
        if let (Some(a),Some(b))=(ground(s),ground(t)){gizmos.line(a,b,Color::srgb(0.31,0.82,0.35));}
        if let Some(grade)=grade{
            let p=|f|{let q=station(&street.points,f);Vec3::new(q.x,design(grade,f)+0.4,q.y)};
            gizmos.line(p(s),p(t),Color::srgb(1.,0.46,0.07));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiff::encoder::{colortype::Gray32Float,TiffEncoder};

    #[test]
    fn imports_tagged_raster_and_preserves_no_data() {
        let path=std::env::temp_dir().join(format!("urbanthat-dem-{}.tif",new_id()));
        let mut encoder=TiffEncoder::new(File::create(&path).unwrap()).unwrap();
        let mut image=encoder.new_image::<Gray32Float>(3,3).unwrap();
        image.encoder().write_tag(Tag::ModelPixelScaleTag,&[0.0001_f64,0.0001,0.][..]).unwrap();
        image.encoder().write_tag(Tag::ModelTiepointTag,&[0.0_f64,0.,0.,37.,55.,0.][..]).unwrap();
        image.encoder().write_tag(Tag::GeoKeyDirectoryTag,&[1_u16,1,0,3,1024,0,1,2,1025,0,1,1,2048,0,1,4326][..]).unwrap();
        image.encoder().write_tag(Tag::GdalNodata,"-9999").unwrap();
        image.write_data(&[100.,102.,-9999.,102.,104.,106.,104.,106.,108.]).unwrap();
        drop(encoder);
        let imported=read_geotiff(path.to_str().unwrap(),None);
        std::fs::remove_file(path).unwrap();
        let grid=imported.unwrap();
        assert_eq!(grid.datum,104.);
        let origin=grid.anchor();
        assert!(grid.sample(grid.world(0,0,origin).lerp(grid.world(1,1,origin),0.5),origin).is_some());
        assert!(grid.sample(grid.world(1,0,origin).lerp(grid.world(2,1,origin),0.5),origin).is_none());
        assert!(grid.sample(Vec2::splat(500.),origin).is_none());
    }

    #[test]
    fn grade_and_topography_roundtrip_independently() {
        let mut project=TerrainProject::demo();
        project.grades.insert(42,vec![GradePoint{fraction:0.,height:2.},GradePoint{fraction:1.,height:8.}]);
        let decoded:TerrainProject=serde_json::from_slice(&serde_json::to_vec(&project).unwrap()).unwrap();
        assert!(decoded.valid());
        assert_eq!(design(&decoded.grades[&42],0.5),5.);
        assert_ne!(decoded.height(Vec2::ZERO,None),decoded.height(Vec2::splat(100.),None));
        let p=ground_hit(&decoded,None,Vec3::new(73.,80.,-32.),Vec3::NEG_Y).unwrap();
        assert_eq!(p,Vec2::new(73.,-32.));
        assert!(ground_hit(&decoded,None,Vec3::new(730.,80.,-32.),Vec3::NEG_Y).is_none());
    }
}

impl TerrainProject {
    // Match the exact diagonal and missing-cell rule of HeightGrid::mesh.
    #[cfg(test)]
    pub fn contours(&self,origin:Option<[f64;2]>)->Vec<[Vec2;2]>{self.contours_at(origin,0)}
    pub fn contours_at(&self,origin:Option<[f64;2]>,interval:u16)->Vec<[Vec2;2]>{
        let mut lines=Vec::new();
        let Some(grid)=&self.grid else{return lines};
        let [w,h]=grid.size;
        let (lo,hi)=grid.samples.iter().flatten().fold((f32::INFINITY,f32::NEG_INFINITY),|(a,b),&v|(a.min(v),b.max(v)));
        let step=if interval==u16::MAX{return lines;}else if interval==0{5.*((hi-lo)/120.).ceil().max(1.)}else{(interval as f32).max(((hi-lo)/350.).ceil())};
        for y in 0..h-1{for x in 0..w-1{
            let i=y*w+x;
            let [Some(a),Some(b),Some(c),Some(d)]=[grid.samples[i],grid.samples[i+1],grid.samples[i+w],grid.samples[i+w+1]] else{continue};
            let heights=[a,b,c,d].map(|z|z+grid.datum);
            let xy=[grid.world(x,y,origin),grid.world(x+1,y,origin),grid.world(x,y+1,origin),grid.world(x+1,y+1,origin)];
            for tri in [[0,2,1],[1,2,3]]{
                let [a,b,c]=tri.map(|k|heights[k]);
                let start=(a.min(b).min(c)/step).floor();
                let end=(a.max(b).max(c)/step).floor();
                for n in 1..=((end-start) as usize).min(26){
                    let level=(start+n as f32)*step;
                    let mut first=None;
                    for k in 0..3{
                        let (u,v)=(tri[k],tri[(k+1)%3]);
                        if (heights[u]<level)==(heights[v]<level){continue}
                        let p=xy[u].lerp(xy[v],(level-heights[u])/(heights[v]-heights[u]));
                        if let Some(q)=first{if p!=q{lines.push([q,p]);}}else{first=Some(p);}
                    }
                }
            }
        }}
        lines
    }
}
#[test]
fn contours_follow_grid(){
    let terrain=TerrainProject::demo();
    let lines=terrain.contours(None);
    assert!(!lines.is_empty());
    for [a,b] in lines{
        let p=a.lerp(b,0.5);
        let z=terrain.height(p,None).unwrap()/5.;
        assert!((z-z.round()).abs()<0.001);
    }
}

fn blended_grade(samples:&[f32],amount:f32)->Vec<GradePoint>{
    let end=samples.len()-1;
    (0..=16).map(|i|{
        let fraction=i as f32/16.;
        let target=samples[0]+(samples[end]-samples[0])*fraction;
        let z=samples[i*end/16];
        GradePoint{fraction,height:z+(target-z)*amount}
    }).collect()
}

// The preview only lives in UI memory. A single explicit commit edits the DEM.
pub fn grade_assistant(ui:&mut egui::Ui,import:&mut ImportState,street:&Street)->bool{
    if !import.terrain.has_grid() || street.layer!=0 || street.points.len()<2{return false}
    let mut tunnel=false;
    ui.push_id(("grading",street.id),|ui|ui.collapsing("Terrain · straighten grade",|ui|{
        let origin=import.origin;
        let Some(samples)=(0..=96).map(|i|import.terrain.height(station(&street.points,i as f32/96.),origin))
            .collect::<Option<Vec<f32>>>() else {ui.label("Missing elevations along the street.");return};
        let len:f32=street.points.windows(2).map(|w|w[0].distance(w[1])).sum();
        if len<1.{return}
        let key=ui.id().with(import.terrain_revision);
        let mut amount=ui.data(|d|d.get_temp::<f32>(key)).unwrap_or(0.);
        if ui.add(egui::Slider::new(&mut amount,0.0..=100.).text("Straighten").suffix("%")).changed(){
            ui.data_mut(|d|d.insert_temp(key,amount));
        }
        let grade=blended_grade(&samples,amount/100.);
        let ground:Vec<_>=samples.iter().copied().map(Some).collect();
        profile_plot(ui,&ground,Some(&grade),import.terrain.reference.unwrap_or_default(),len);
        let mut cut=0_f32;let mut fill=0_f32;
        for (i,&z) in samples.iter().enumerate(){
            let dz=z-design(&grade,i as f32/96.);
            cut=cut.max(dz);fill=fill.max(-dz);
        }
        let peak=grade.windows(2).map(|w|(w[1].height-w[0].height).abs()*1600./len).fold(0.,f32::max);
        let original=samples.windows(2).map(|w|(w[1]-w[0]).abs()*9600./len).fold(0.,f32::max);
        ui.label(format!("Peak {original:.1}% → {peak:.1}% · max cut {cut:.1} m · fill {fill:.1} m"));
        ui.small("Ends fixed. 100% gives constant slope. Applying reshapes nearby ground including crossings. Check the result on your DEM.");
        if ui.add_enabled(amount>0.,egui::Button::new("Apply cut and fill")).clicked(){
            if let Some(grid)=import.terrain.grid.as_mut(){
                let count=sculpt::corridor(grid,origin,street,&grade);
                if count>0{
                    import.terrain.grades.insert(street.id,grade);
                    import.terrain_revision=import.terrain_revision.wrapping_add(1);
                }
                ui.data_mut(|d|d.insert_temp(key.with("result"),count));
                import.terrain_editor.status=format!("{count} terrain samples changed");
            }
        }
        if ui.data(|d|d.get_temp::<usize>(key.with("result")))==Some(0){
            ui.label("No cells changed. Check DEM resolution.");
        }
        if cut>3. {ui.small("Deep cut. Compare a tunnel before removing terrain.");}
        if len>=10. {
            ui.small("Tunnel replaces the straight street, keeps the surface intact and connects only at the two portals.");
            tunnel=ui.button("Convert straight street to tunnel").clicked();
        }
    }));
    tunnel
}

#[test]
fn straightening_preserves_ends_and_reduces_peak(){
    let mut s=vec![0.;97];s[48]=20.;s[96]=8.;
    let g=blended_grade(&s,1.);
    assert_eq!(g.first().unwrap().height,0.);
    assert_eq!(g.last().unwrap().height,8.);
    assert_eq!(g[8].height,4.);
    assert_eq!(blended_grade(&s,0.5)[8].height,12.);
}
impl TerrainProject {pub fn remove_grade(&mut self,id:u64){self.grades.remove(&id);}}
