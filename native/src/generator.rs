//! Zone allocation, procedural layouts and feasibility checks.
use super::*;

#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(default)]
pub struct Rules {
    pub priority:i16,
    pub divide:bool,
    pub frontage:f32,
    pub depth:f32,
    pub rotation:f32,
}
impl Default for Rules {
    fn default()->Self {Self{priority:0,divide:false,frontage:36.,depth:44.,rotation:0.}}
}

pub(super) fn order(zones:&[Zone])->Vec<usize>{
    let mut ids:Vec<_>=(0..zones.len()).collect();
    ids.sort_by_key(|&i|(std::cmp::Reverse(zones[i].spec.rules.priority),zones[i].id));
    ids
}

pub(super) fn controls(ui:&mut egui::Ui,s:&mut ZoneSpec)->bool{
    let mut changed=false;
    ui.group(|ui|{
        ui.strong("Urban Generator 2.0");
        changed|=ui.add(egui::Slider::new(&mut s.rules.rotation,-90.0..=90.).text("Axis offset °")).changed();
        if s.morphology!=Morphology::Perimeter{
            changed|=ui.checkbox(&mut s.rules.divide,"Subdivide buildable blocks").changed();
            if s.rules.divide {
                changed|=ui.add(egui::Slider::new(&mut s.rules.frontage,10.0..=120.).text("Frontage m")).changed();
                changed|=ui.add(egui::Slider::new(&mut s.rules.depth,15.0..=150.).text("Depth m")).changed();
            }
        }
        changed|=ui.add(egui::DragValue::new(&mut s.rules.priority).range(-100..=100).prefix("Priority ")).changed();
        ui.small("Higher priority claims overlaps first. Ties use the lower zone ID.");
    });
    changed
}

pub(super) fn capacity(m:&ZoneMetrics,s:&ZoneSpec)->(f64,f64,f64,f64){
    let green=f64::from(s.green).clamp(0.,1.);
    let cover=f64::from(s.coverage).clamp(0.,1.-green);
    let floors=((s.height as f64/s.floor.max(0.1) as f64)+1e-6).floor().clamp(0.,512.);
    ((m.gross*f64::from(s.far)-m.floor).max(0.),
     (m.net*cover-m.footprint).max(0.),m.net*green,floors)
}

#[test]
fn pin_charged_once(){
    let m=ZoneMetrics{gross:10000.,net:10000.,footprint:2000.,floor:8000.,..default()};
    let s=ZoneSpec{far:2.,coverage:0.5,green:0.25,height:16.,floor:3.2,..default()};
    assert_eq!(capacity(&m,&s),(12000.,3000.,2500.,5.));
}

fn grid_parts(block:&Polygon<f64>,axis:Vec2,step:Vec2)->Vec<Polygon<f64>>{
    let n=axis.perp();
    let local=map_poly(block,|p|Vec2::new(p.dot(axis),p.dot(n)));
    let Some((lo,hi))=bounds(&local) else{return vec![]};
    let size=hi-lo;
    let cells=(size/step.max(Vec2::splat(1.))).round().clamp(Vec2::ONE,Vec2::splat(64.));
    if cells==Vec2::ONE{return vec![block.clone()]}
    let mut result=Vec::new();
    for y in 0..cells.y as usize{
        for x in 0..cells.x as usize{
            let i=Vec2::new(x as f32,y as f32);
            let cell=rect(lo+size*i/cells,lo+size*(i+Vec2::ONE)/cells);
            for part in local.intersection(&cell).0{
                if part.unsigned_area()>0.01{result.push(map_poly(&part,|v|axis*v.x+n*v.y));}
            }
        }
    }
    result
}

pub(super) fn parcels(block:&Polygon<f64>,axis:Vec2,s:&ZoneSpec)->Vec<Polygon<f64>>{
    if !s.rules.divide{return vec![block.clone()]}
    grid_parts(block,axis,Vec2::new(s.rules.frontage,s.rules.depth))
}

#[test]
fn parcel_balance(){
    let p=rect(Vec2::ZERO,Vec2::new(120.,80.));
    let plots=grid_parts(&p,Vec2::X,Vec2::new(30.,40.));
    assert_eq!(plots.len(),8);
    assert!((plots.iter().map(Area::unsigned_area).sum::<f64>()-p.unsigned_area()).abs()<0.01);
}
